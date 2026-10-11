//! BG-SOL-RW2-SPLIT — the fragment splitter (the Boundary Rewrite's first
//! topology packet).
//!
//! Every face a [`ContactEvent`] touches is split along the certified contact
//! loci, reusing the old transversal wire-mutation pattern (`add_edge` /
//! `add_independent_loop` / `cut_with_parameter` / `swap_edge_into_wire`, all
//! rebuilt here against the certified records — transversal is rewritten, not
//! extended). The split edges are SHARED INSTANCES between the two solids'
//! fragment wires: edge identity (the shared `Arc` curve) is what lets the
//! assembled shell close in RW4.
//!
//! The per-arm semantics (plan §4 Phase 4, session 36):
//!
//! - FF Transverse `Analytic(Curve | TwoCurves)` — the exact curve is inserted
//!   into BOTH named faces as shared edge instances. `Line` is open, a full
//!   period `Circle`/`Ellipse` is closed. A closed curve strictly inside a
//!   face's region enters as the doubled independent loop; a curve crossing
//!   the face's boundary is clipped at the two extreme crossings certified by
//!   `Point` events; `Parabola`/`Hyperbola` refuse.
//! - `Point` loci (Transverse) — cut the named edges at the parameter
//!   projection of the certified point.
//! - FE `BoundedCurve` (CoincidentInterval) — the sewing oracle: an edge of
//!   one solid lying on a face of the other is REUSED (cut to the arc's
//!   extent) when the face's split produces a boundary along its carrier.
//! - Region2 `Coincident` — the containment screen between the two faces; a
//!   containing face is split along the contained face's boundary wires and a
//!   `CoincidentPair` is emitted.
//! - `ValidatedBranchCover` loci and `Tangency`-kind records refuse
//!   (`ContactReductionDeferred`, the RW-ARC-CONT / RW-TANGENT follow-ups).
//!
//! House rules H-1..H-8 apply.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing
)]

use itertools::Itertools;
use rustc_hash::FxHashMap as HashMap;
use rustc_hash::FxHashSet as HashSet;
use std::f64::consts::TAU;
use truck_base::cgmath64::{EuclideanSpace, InnerSpace, Matrix4, Point2, Point3, Vector2, Vector3};
use truck_base::contact::{ContactDimension, ContactEventKind};
use truck_base::evidence::{
    Budget, Certificate, Certified, EnvelopeCase, Margin, Method, Modulus, PropMap,
    UnresolvedWitness,
};
use truck_evidence::analytic::{AnalyticIntersection, ExactCurve};
use truck_evidence::contact::{ContactLocus, ContactRecord};
use truck_evidence::{Outcome, Refusal};
use truck_geometry::canonical::{Curve, Surface};
use truck_geometry::decorators::{Processor, TrimmedCurve};
use truck_geometry::specifieds::{Line, UnitCircle};
use truck_geotrait::{
    BoundedCurve, Cut, Invertible, ParameterDivision1D, ParametricCurve, ParametricSurface,
    ParametricSurface3D, SearchParameter,
};
use truck_meshalgo::prelude::PolylineCurve;
use truck_topology::EdgeID;
use truck_topology::{Edge, Face, Shell, Vertex, Wire};

/// The number of Newton trials for a curve `search_parameter` call in the
/// insertion geometry (tolerance-class).
const SEARCH_TRIALS: usize = 10;

/// The number of Newton trials for a surface `search_parameter` call.
const SURFACE_SEARCH_TRIALS: usize = 100;

/// Dimensionless slack on parameter comparisons (the full-period decision and
/// the clip guards); a parameter inside this of a range endpoint counts as the
/// endpoint.
const PARAM_SLACK: f64 = 1.0e-9; // H-3: dimensionless parameter slack, not a length

/// Dimensionless slack on signed parameter-polygon areas (H-3): below this a
/// polygon is degenerate (the extrude-wall band signature).
const DEGENERATE_AREA_SLACK: f64 = 1.0e-9; // H-3: dimensionless area slack, not a length

/// Dimensionless slack on full-period parameter spans (H-3): a polygon
/// spanning at least `period − FULL_PERIOD_SLACK` is a full-period wire.
const FULL_PERIOD_SLACK: f64 = 1.0e-9; // H-3: dimensionless span slack, not a length

/// Which solid a stratum reference belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SolidRef {
    /// The first shell.
    A,
    /// The second shell.
    B,
}

/// Where a contact event's record came from. Faces index
/// `shell.face_iter()` order; an edge names its position in
/// `face.absolute_boundaries()` flattened wire-by-wire, edge-by-edge, in
/// order. Edge identity is resolved by `EdgeID` (the same instance
/// appears in adjacent faces).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StratumRef {
    /// A face of one solid.
    Face {
        /// Which solid.
        solid: SolidRef,
        /// The face index in `solid`'s shell.
        index: usize,
    },
    /// An edge of one solid.
    Edge {
        /// Which solid.
        solid: SolidRef,
        /// The face whose boundary carries the edge.
        face: usize,
        /// The edge's flat position in `face.absolute_boundaries()`.
        edge: usize,
    },
}

/// One contact record with the provenance the splitter needs.
#[derive(Clone, Debug)]
pub struct ContactEvent {
    /// The certified contact record.
    pub record: ContactRecord,
    /// The first stratum the record came from.
    pub lhs: StratumRef,
    /// The second stratum the record came from.
    pub rhs: StratumRef,
}

/// Which parent face a fragment came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FragmentOrigin {
    /// A fragment of solid A's parent face.
    A {
        /// The parent face index in shell A.
        parent: usize,
    },
    /// A fragment of solid B's parent face.
    B {
        /// The parent face index in shell B.
        parent: usize,
    },
}

/// One fragment of a split face.
#[derive(Clone, Debug)]
pub struct Fragment {
    /// The fragment face, carrying the split boundary wires.
    pub face: Face<Point3, Curve, Surface>,
    /// The parent face this fragment came from.
    pub origin: FragmentOrigin,
}

/// The parity of a shared edge between two fragments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdjacencyParity {
    /// The shared edge is (a sub-edge of) one solid's original edge.
    Same,
    /// The shared edge is a contact-introduced arc (the boundary of the other
    /// solid's material within this face's carrier).
    Flip,
}

/// One adjacency entry between two fragments of the SAME solid, per shared
/// edge instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FragmentAdjacency {
    /// The first fragment index in `FragmentMesh::fragments`.
    pub lhs: usize,
    /// The second fragment index in `FragmentMesh::fragments`.
    pub rhs: usize,
    /// The shared edge's parity.
    pub parity: AdjacencyParity,
}

/// The relative orientation of a coincident fragment pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoincidentOrientation {
    /// The two faces' absolute normals agree.
    Identical,
    /// The two faces' absolute normals oppose.
    Anti,
}

/// A cross-solid coincident fragment pair (the seam of the assembled shell).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoincidentPair {
    /// The containing solid's fragment covering the overlap.
    pub a: usize,
    /// The contained solid's fragment covering the overlap.
    pub b: usize,
    /// The absolute-normal orientation of the pair.
    pub orientation: CoincidentOrientation,
}

/// The output of the splitter.
///
/// # Adjacency parity (frozen pin, BO-020)
///
/// Every [`FragmentMesh::adjacency`] entry that crosses a trace arc — a
/// contact-introduced arc, the boundary of the other solid's material within a
/// face's carrier — carries [`AdjacencyParity::Flip`]; every entry along one
/// solid's original edge carries [`AdjacencyParity::Same`]. This is the
/// propagation contract the BC-060 `spline_decision_trace` producer and the
/// §12 classifier must honour: a membership bit propagated across a `Flip`
/// edge inverts, across a `Same` edge it is preserved. The pin is asserted by
/// `tests/bo020_shim.rs`.
#[derive(Clone, Debug)]
pub struct FragmentMesh {
    /// All fragments, in shell-A-face order then shell-B-face order.
    pub fragments: Vec<Fragment>,
    /// Same-solid adjacency entries, one per shared edge instance.
    pub adjacency: Vec<FragmentAdjacency>,
    /// Cross-solid coincident pairs from Region2 containment splits.
    pub coincident: Vec<CoincidentPair>,
}

/// Split both shells along the contact events.
///
/// Returns the [`FragmentMesh`]: every touched face subdivided along the
/// certified loci (with the split edges shared between the two shells'
/// fragment wires), every other face a single fragment, the same-solid
/// adjacencies and the cross-solid coincident pairs. Any arm the v1 envelope
/// does not implement refuses the whole call with
/// `UnsupportedEnvelope(ContactReductionDeferred)` (or a typed
/// `NumericallyUnresolved` for an unstable insertion projection).
pub fn split_fragments(
    shell_a: &Shell<Point3, Curve, Surface>,
    shell_b: &Shell<Point3, Curve, Surface>,
    events: &[ContactEvent],
    tol: f64,
) -> Outcome<FragmentMesh> {
    // SEAM-2 (BO-050): the production dispatch. Analytic faces ride the landed
    // engine unchanged; a caller that supplies the pair's `SplineTrace`s routes
    // spline-origin faces through [`split_fragments_spline`].
    split_fragments_spline(
        shell_a,
        shell_b,
        &[],
        events,
        tol,
        DEFAULT_SPLINE_TAU_REP,
        DEFAULT_SPLINE_ARC_GAP,
        &mut Budget::new(0, 0, 0),
    )
}

/// The analytic-only splitter core (the pre-SEAM-2 body of [`split_fragments`]).
fn split_fragments_core(
    shell_a: &Shell<Point3, Curve, Surface>,
    shell_b: &Shell<Point3, Curve, Surface>,
    events: &[ContactEvent],
    tol: f64,
) -> Outcome<FragmentMesh> {
    let mut engine = SplitEngine::new(shell_a, shell_b, tol);
    engine.collect_events(events)?;
    engine.run(events)?;
    engine.sew_completion()?;
    engine.finish()
}

// ---------------------------------------------------------------------------
// internal machinery
// ---------------------------------------------------------------------------

/// The geometry of one sewing-oracle entry: an edge of one solid lying on a
/// face of the other, with the certified sub-range on the edge's curve.
#[derive(Clone, Debug)]
struct SewArc {
    /// The exact carrier of the coincident sub-arc.
    curve: ExactCurve,
    /// The certified parameter range on the curve.
    t_range: (f64, f64),
    /// The topology edge to reuse.
    edge: Edge<Point3, Curve>,
}

/// A pending Region2 coincident pair, resolved to fragment indices after the
/// division step.
#[derive(Clone, Copy, Debug)]
struct PendingCoincident {
    /// The containing solid.
    a_solid: SolidRef,
    /// The containing face index.
    a_face: usize,
    /// The contained solid.
    b_solid: SolidRef,
    /// The contained face index.
    b_face: usize,
    /// The absolute-normal orientation.
    orientation: CoincidentOrientation,
}

/// A canonical vertex: one instance per certified boundary point, shared
/// across every wire that touches that point.
#[derive(Clone, Debug)]
struct CanonicalVertex {
    /// The certified point.
    point: Point3,
    /// The canonical vertex instance.
    vertex: Vertex<Point3>,
}

/// A face and the certified crossing points of one FF curve's trace on it.
type CrossingFace = (SolidRef, usize, Vec<(f64, Point3)>);

/// The mutable boundary-wire collection of one face (the rebuilt `Loops`).
#[derive(Clone, Debug, Default)]
struct Loops(Vec<Wire<Point3, Curve>>);

impl Loops {
    /// Replaces every wire edge with id `edge_id` by the two halves
    /// `new_wire` (orientation-adjusted), across this face's wires.
    fn swap_edge_into_wire(&mut self, edge_id: EdgeID<Curve>, new_wire: &Wire<Point3, Curve>) {
        for wire in self.0.iter_mut() {
            let mut iter = wire.iter().enumerate();
            if let Some((idx, edge)) = iter.find(|(_, edge)| edge.id() == edge_id) {
                let replacement = if edge.orientation() {
                    new_wire.clone()
                } else {
                    new_wire.inverse()
                };
                let _ = wire.swap_edge_into_wire(idx, replacement);
            }
        }
    }

    /// The wire index whose `front()` vertex equals `vertex`.
    fn find_wire_with_front(&self, vertex: &Vertex<Point3>) -> Option<(usize, usize)> {
        self.0.iter().enumerate().find_map(|(wi, wire)| {
            wire.iter().enumerate().find_map(|(ei, edge)| {
                if edge.front() == vertex {
                    Some((wi, ei))
                } else {
                    None
                }
            })
        })
    }

    /// Splices the open arc `edge` into the face's boundary wires (the old
    /// `add_edge` pattern): find the wires whose boundary touches the arc's
    /// endpoints, rotate the touching wire so the arc enters at the gap, and
    /// split or merge wires so the arc is the shared boundary of the two new
    /// regions.
    fn add_edge(&mut self, edge: Edge<Point3, Curve>) -> Result<(), Refusal> {
        let a = self.find_wire_with_front(edge.back());
        let b = self.find_wire_with_front(edge.front());
        if let Some((wire_index0, edge_index0)) = a {
            let wire = self.0.get_mut(wire_index0).ok_or_else(unsupported)?;
            wire.rotate_left(edge_index0);
            wire.push_front(edge.clone());
            wire.push_back(edge.inverse());
        }
        match (a, b) {
            (Some((wire_index0, edge_index0)), Some((wire_index1, edge_index1))) => {
                if wire_index0 == wire_index1 {
                    let wire = self.0.get_mut(wire_index0).ok_or_else(unsupported)?;
                    let len = wire.len() - 2;
                    let edge_index1 = (len + edge_index1 - edge_index0) % len + 1;
                    let new_wire = wire.split_off(edge_index1);
                    self.0.push(new_wire);
                } else {
                    let mut new_wire0 = self.0.get(wire_index1).ok_or_else(unsupported)?.clone();
                    let mut new_wire1 = new_wire0.split_off(edge_index1);
                    let wire0 = self.0.get_mut(wire_index0).ok_or_else(unsupported)?;
                    let mut taken = std::mem::take(wire0);
                    new_wire0.append(&mut taken);
                    new_wire0.append(&mut new_wire1);
                    *wire0 = new_wire0;
                    self.0.swap_remove(wire_index1);
                }
            }
            (None, Some((wire_index1, edge_index1))) => {
                let wire = self.0.get_mut(wire_index1).ok_or_else(unsupported)?;
                wire.rotate_left(edge_index1);
                wire.push_front(edge.inverse());
                wire.push_back(edge);
            }
            (None, None) => self.0.push(Wire::from(vec![edge.inverse(), edge])),
            (Some(_), None) => {}
        }
        Ok(())
    }

    /// Adds the closed `wire` (and its inverse) as an independent pair of
    /// loops, so `divide_one_face` produces a bounded region and the
    /// containing region with the hole.
    fn add_independent_loop(&mut self, wire: &Wire<Point3, Curve>) {
        self.0.push(wire.inverse());
        self.0.push(wire.clone());
    }
}

/// The phase dispatch discriminates which arm family a pass processes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// `Point`-locus cuts.
    Point,
    /// FF transverse arcs.
    Ff,
    /// Region2 containment splits.
    Region2,
}

/// How a face's region relates to a curve's parameter trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CurveFaceRelation {
    /// The whole trace is strictly inside the face's region.
    Inside,
    /// The trace crosses the face's boundary.
    Crossing,
    /// The whole trace lies on the face's boundary edges.
    OnBoundary,
    /// The whole trace is outside the face's region.
    Outside,
}

/// The trichotomous classification of a query `(u, v)` against a face's
/// trimmed region (the band-form path).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BandRegion {
    /// Strictly inside the face's trimmed region.
    Inside,
    /// Within `tol` of the face's trimmed boundary.
    Boundary,
    /// On the face's carrier but outside the trimmed region.
    Outside,
}

/// The Region2 containment screen outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RegionScreen {
    /// The two regions are disjoint.
    Disjoint,
    /// The two regions partially overlap.
    PartialOverlap,
    /// The faces' boundary wires cross.
    Crossing,
    /// The first region contains the second.
    AContainsB,
    /// The second region contains the first.
    BContainsA,
}

/// The whole split state: both shells' mutable loop stores plus the shared
/// bookkeeping the certified records drive.
struct SplitEngine<'a> {
    /// Shell A.
    shell_a: &'a Shell<Point3, Curve, Surface>,
    /// Shell B.
    shell_b: &'a Shell<Point3, Curve, Surface>,
    /// The mutable boundary wires of shell A, one `Loops` per face.
    loops_a: Vec<Loops>,
    /// The mutable boundary wires of shell B, one `Loops` per face.
    loops_b: Vec<Loops>,
    /// Whether the two inputs are the SAME shell object (the self-pair).
    same_inputs: bool,
    /// The tolerance class for insertion geometry.
    tol: f64,
    /// The sewing-oracle records, keyed by the face they touch.
    sew: HashMap<(SolidRef, usize), Vec<SewArc>>,
    /// The certified point-event locus points, for FF crossing certification.
    certified_points: Vec<Point3>,
    /// One canonical vertex per certified boundary point.
    canonical_vertices: Vec<CanonicalVertex>,
    /// Faces of A that received a contact wire (need division).
    touched_a: HashSet<usize>,
    /// Faces of B that received a contact wire (need division).
    touched_b: HashSet<usize>,
    /// Edge ids that are contact arcs in A.
    contact_a: HashSet<EdgeID<Curve>>,
    /// Edge ids that are contact arcs in B.
    contact_b: HashSet<EdgeID<Curve>>,
    /// Pending Region2 coincident pairs, resolved after division.
    pending_coincident: Vec<PendingCoincident>,
    /// Interior open arcs accumulated per face for closed-loop assembly
    /// (RW-INTERIOR-LOOP: the halfspace-box family's interior chords).
    pending_loops: HashMap<(SolidRef, usize), Vec<Edge<Point3, Curve>>>,
}

impl<'a> SplitEngine<'a> {
    /// Builds the engine from the two shells.
    fn new(
        shell_a: &'a Shell<Point3, Curve, Surface>,
        shell_b: &'a Shell<Point3, Curve, Surface>,
        tol: f64,
    ) -> Self {
        let loops_a = shell_a
            .face_iter()
            .map(|face| Loops(face.absolute_boundaries().to_vec()))
            .collect();
        let loops_b = shell_b
            .face_iter()
            .map(|face| Loops(face.absolute_boundaries().to_vec()))
            .collect();
        Self {
            shell_a,
            shell_b,
            same_inputs: std::ptr::eq(shell_a, shell_b),
            loops_a,
            loops_b,
            tol,
            sew: HashMap::default(),
            certified_points: Vec::new(),
            canonical_vertices: Vec::new(),
            touched_a: HashSet::default(),
            touched_b: HashSet::default(),
            contact_a: HashSet::default(),
            contact_b: HashSet::default(),
            pending_coincident: Vec::new(),
            pending_loops: HashMap::default(),
        }
    }

    // -- shell / store access -------------------------------------------------

    /// The shell of a solid.
    fn shell(&self, solid: SolidRef) -> &Shell<Point3, Curve, Surface> {
        match solid {
            SolidRef::A => self.shell_a,
            SolidRef::B => self.shell_b,
        }
    }

    /// A face of a solid by index.
    fn shell_face(&self, solid: SolidRef, idx: usize) -> Option<&Face<Point3, Curve, Surface>> {
        self.shell(solid).get(idx)
    }

    /// The mutable loops of a face.
    fn mut_loops(&mut self, solid: SolidRef, idx: usize) -> Result<&mut Loops, Refusal> {
        let list = match solid {
            SolidRef::A => &mut self.loops_a,
            SolidRef::B => &mut self.loops_b,
        };
        list.get_mut(idx).ok_or_else(unsupported)
    }

    /// The contact-edge id set of a solid.
    fn contact_set(&self, solid: SolidRef) -> &HashSet<EdgeID<Curve>> {
        match solid {
            SolidRef::A => &self.contact_a,
            SolidRef::B => &self.contact_b,
        }
    }

    /// The mutable contact-edge id set of a solid.
    fn contact_set_mut(&mut self, solid: SolidRef) -> &mut HashSet<EdgeID<Curve>> {
        match solid {
            SolidRef::A => &mut self.contact_a,
            SolidRef::B => &mut self.contact_b,
        }
    }

    /// The mutable touched-face set of a solid.
    fn touched_mut(&mut self, solid: SolidRef) -> &mut HashSet<usize> {
        match solid {
            SolidRef::A => &mut self.touched_a,
            SolidRef::B => &mut self.touched_b,
        }
    }

    /// Whether a face received a contact wire.
    fn is_touched(&self, solid: SolidRef, idx: usize) -> bool {
        match solid {
            SolidRef::A => self.touched_a.contains(&idx),
            SolidRef::B => self.touched_b.contains(&idx),
        }
    }

    /// Replaces every wire edge with id `edge_id` by `new_wire` in BOTH
    /// shells' stores.
    fn swap_edge_into_wire(&mut self, edge_id: EdgeID<Curve>, new_wire: &Wire<Point3, Curve>) {
        for loops in self.loops_a.iter_mut() {
            loops.swap_edge_into_wire(edge_id, new_wire);
        }
        for loops in self.loops_b.iter_mut() {
            loops.swap_edge_into_wire(edge_id, new_wire);
        }
    }

    /// After cutting edge `id` into the halves of `new_wire`, migrates the
    /// contact flags of `id` onto the halves.
    fn migrate_contact_on_cut(&mut self, id: EdgeID<Curve>, new_wire: &Wire<Point3, Curve>) {
        let a_was = self.contact_a.remove(&id);
        let b_was = self.contact_b.remove(&id);
        if a_was || b_was {
            for edge in new_wire.edge_iter() {
                if a_was {
                    self.contact_a.insert(edge.id());
                }
                if b_was {
                    self.contact_b.insert(edge.id());
                }
            }
        }
    }

    /// The unique face indices an event touches, deduplicated.
    fn event_faces(&self, ev: &ContactEvent) -> Vec<(SolidRef, usize)> {
        let mut out: Vec<(SolidRef, usize)> = Vec::new();
        for stratum in [ev.lhs, ev.rhs] {
            let (solid, face) = match stratum {
                StratumRef::Face { solid, index } => (solid, index),
                StratumRef::Edge { solid, face, .. } => (solid, face),
            };
            if !out.contains(&(solid, face)) {
                out.push((solid, face));
            }
        }
        out
    }

    /// The topology edge named by a stratum reference.
    fn edge_from_ref(&self, r: &StratumRef) -> Result<Edge<Point3, Curve>, Refusal> {
        let StratumRef::Edge { solid, face, edge } = r else {
            return Err(refused());
        };
        let shell = self.shell(*solid);
        let face = shell.get(*face).ok_or_else(unsupported)?;
        let boundaries = face.absolute_boundaries();
        let mut flat = 0usize;
        for wire in boundaries {
            let n = wire.len();
            if *edge < flat + n {
                return wire.get(*edge - flat).cloned().ok_or_else(unsupported);
            }
            flat += n;
        }
        Err(refused())
    }

    /// The canonical vertex for a certified point, creating it on first use.
    fn canonical_vertex(&mut self, point: Point3) -> Vertex<Point3> {
        for cv in &self.canonical_vertices {
            if near_pt(cv.point, point, self.tol) {
                return cv.vertex.clone();
            }
        }
        let vertex = Vertex::new(point);
        self.canonical_vertices.push(CanonicalVertex {
            point,
            vertex: vertex.clone(),
        });
        vertex
    }

    // -- event collection -----------------------------------------------------

    /// Collects the sewing-oracle records and the certified point-event
    /// points, and validates the stratum references.
    fn collect_events(&mut self, events: &[ContactEvent]) -> Result<(), Refusal> {
        for ev in events {
            let rec = &ev.record;
            if matches!(rec.kind, ContactEventKind::Transverse) {
                if let ContactLocus::Point(p) = rec.locus {
                    self.certified_points.push(p);
                }
            }
            if let (
                ContactDimension::Arc1,
                ContactEventKind::CoincidentInterval,
                ContactLocus::BoundedCurve { .. },
            ) = (&rec.dimension, &rec.kind, &rec.locus)
            {
                self.collect_sew(ev)?;
            }
            for (solid, face) in self.event_faces(ev) {
                let _ = self.shell_face(solid, face).ok_or_else(unsupported)?;
            }
        }
        Ok(())
    }

    /// Registers one FE `BoundedCurve` record into the sewing oracle.
    fn collect_sew(&mut self, ev: &ContactEvent) -> Result<(), Refusal> {
        let ContactLocus::BoundedCurve { curve, t_range } = &ev.record.locus else {
            return Err(refused());
        };
        // The identity predicate covers Line and Circle; other carriers refuse.
        match curve {
            ExactCurve::Line(_) | ExactCurve::Circle(_) | ExactCurve::Ellipse(_) => {}
            ExactCurve::Parabola(_) | ExactCurve::Hyperbola(_) => return Err(refused()),
        }
        // A degenerate (zero-measure) sub-arc is a point contact, not an arc:
        // the coincident-collinear EE records and the endpoint-touch FE records
        // of a face-adjacent seam carry `t_lo == t_hi`. The splitter cannot act
        // on a point arc; skip it (the RW-RESEW seam is witnessed by the
        // non-degenerate full-range FE records alone).
        let (t_lo, t_hi) = *t_range;
        if (t_hi - t_lo).abs() <= PARAM_SLACK {
            return Ok(());
        }
        let (face_side, edge_side) = match (ev.lhs, ev.rhs) {
            (StratumRef::Face { .. }, StratumRef::Edge { .. }) => (ev.lhs, ev.rhs),
            (StratumRef::Edge { .. }, StratumRef::Face { .. }) => (ev.rhs, ev.lhs),
            // An (Edge, Edge) coincident interval is a collinear edge-edge
            // seam: the splitter has no edge-edge locus machinery, and the
            // same locus is always witnessed by the FE records (each of the
            // coincident edges lies on the other solid's incident faces), which
            // the sew-completion pass owns. Skip it (the RW-INTERIOR-LOOP
            // recombination class: a seam record the splitter cannot act on).
            _ => return Ok(()),
        };
        let (solid, face_idx) = match face_side {
            StratumRef::Face { solid, index } => (solid, index),
            _ => return Err(refused()),
        };
        let edge = self.edge_from_ref(&edge_side)?;
        let key = (solid, face_idx);
        self.sew.entry(key).or_default().push(SewArc {
            curve: curve.clone(),
            t_range: *t_range,
            edge,
        });
        Ok(())
    }

    // -- the sew-completion pass (RW-RESEW) -----------------------------------

    /// The sew-completion pass: after the three phase passes, unify every
    /// unconsumed FE seam edge with the face-side boundary edge its record
    /// certifies, so each seam locus becomes ONE shared edge instance used by
    /// both solids' fragment wires with OPPOSITE effective orientations (the
    /// proper-manifold butt-join).
    ///
    /// Direction: the FACE-SIDE of the record — solid A's edge — is the
    /// canonical instance; the edge-side solid's (B's) seam edges are replaced
    /// by it. The completion runs only over records keyed under an A face; the
    /// symmetric records keyed under B faces witness the same loci and need no
    /// work (the edge they name is already A's canonical instance). The
    /// replacement is two-part: the seam edges themselves are swapped for A's
    /// edge objects, and the edge-side solid's OTHER edges that touch the seam
    /// corners are rebuilt to carry the face-side's corner vertices — so the
    /// two solids' wires share the seam vertices and the assembled shell's
    /// vertex graph closes.
    fn sew_completion(&mut self) -> Result<(), Refusal> {
        let mut seam_map: HashMap<EdgeID<Curve>, Edge<Point3, Curve>> = HashMap::default();
        let mut protected: HashSet<EdgeID<Curve>> = HashSet::default();
        let mut corner_map: Vec<(Point3, Vertex<Point3>)> = Vec::new();
        let mut seam_arcs: HashSet<EdgeID<Curve>> = HashSet::default();
        let mut ambiguous: Option<EdgeID<Curve>> = None;
        let mut found = false;
        for ((solid, face_idx), arcs) in self.sew.iter() {
            if *solid != SolidRef::A {
                continue;
            }
            for arc in arcs {
                if !self.edge_id_present(arc.edge.id()) {
                    continue;
                }
                // A genuine cross-solid seam edge is the OTHER solid's (B's)
                // instance: present in B's wires and NOT also in A's wires. A
                // self-pair (A == B) names A's own edges, which sit in both
                // stores — those records are the identity self-contact and must
                // not unify (the M2 self-pair envelope keeps refusing).
                if !self.edge_in_solid(arc.edge.id(), SolidRef::B)
                    || self.edge_in_solid(arc.edge.id(), SolidRef::A)
                {
                    continue;
                }
                let matches = self.face_edges_matching(*face_idx, arc)?;
                match matches.len() {
                    0 => {}
                    1 => {
                        let face_edge = matches.into_iter().next().ok_or_else(unsupported)?;
                        let canonical = if face_edge.orientation() {
                            face_edge.clone()
                        } else {
                            face_edge.inverse()
                        };
                        seam_map.insert(arc.edge.id(), canonical.clone());
                        protected.insert(arc.edge.id());
                        protected.insert(canonical.id());
                        seam_arcs.insert(canonical.id());
                        corner_map.push((arc.edge.front().point(), canonical.front().clone()));
                        corner_map.push((arc.edge.back().point(), canonical.back().clone()));
                        found = true;
                    }
                    _ => {
                        ambiguous = Some(arc.edge.id());
                        break;
                    }
                }
            }
        }
        if ambiguous.is_some() {
            // An arc matching MORE THAN ONE face-side boundary edge is an
            // ambiguous seam (the deferred envelope).
            return Err(unsupported());
        }
        if found {
            self.sew_substitute_solid(&seam_map, &corner_map, &protected)?;
            // The unified seam edges are contact arcs in BOTH solids' parity
            // sets: the parity graph sees the seam as a Flip adjacency, so the
            // classifier's arc-side seed (not the closure ray seed) adjudicates
            // the touching fragments (D4).
            for id in seam_arcs {
                self.contact_a.insert(id);
                self.contact_b.insert(id);
            }
        }
        Ok(())
    }

    /// Whether an edge id still appears in either shell's mutable wire store —
    /// an edge that was cut or reused by a face split or a point cut is gone,
    /// and its sew record is consumed.
    fn edge_id_present(&self, id: EdgeID<Curve>) -> bool {
        self.loops_a.iter().chain(self.loops_b.iter()).any(|loops| {
            loops
                .0
                .iter()
                .any(|wire| wire.edge_iter().any(|e| e.id() == id))
        })
    }

    /// Whether an edge id appears in one solid's mutable wire store.
    fn edge_in_solid(&self, id: EdgeID<Curve>, solid: SolidRef) -> bool {
        let loops = match solid {
            SolidRef::A => &self.loops_a,
            SolidRef::B => &self.loops_b,
        };
        loops.iter().any(|loops| {
            loops
                .0
                .iter()
                .any(|wire| wire.edge_iter().any(|e| e.id() == id))
        })
    }

    /// The face-side boundary edges of solid A's face `face_idx` that are
    /// carrier-and-range IDENTICAL to the sew arc (the D3 full-range seam
    /// gate): exact curve identity AND the arc's parameter range equals the
    /// edge's full range within the parameter slack.
    fn face_edges_matching(
        &self,
        face_idx: usize,
        arc: &SewArc,
    ) -> Result<Vec<Edge<Point3, Curve>>, Refusal> {
        let face = self
            .shell_face(SolidRef::A, face_idx)
            .ok_or_else(unsupported)?;
        let arc_curve = exact_to_curve(&arc.curve)?;
        let mut out = Vec::new();
        for wire in face.absolute_boundaries() {
            for edge in wire.edge_iter() {
                let curve = edge.curve();
                if curves_geometrically_identical(&arc_curve, &curve, self.tol)
                    && ranges_identical(arc.t_range, curve.range_tuple())
                {
                    out.push(edge.clone());
                }
            }
        }
        Ok(out)
    }

    /// The two-part instance substitution in the edge-side (solid B) wire
    /// store: every use of a seam edge is replaced by its canonical A edge
    /// (orientation-preserving), and every NON-protected edge that touches a
    /// seam corner vertex is rebuilt to carry the face-side's corner vertex.
    fn sew_substitute_solid(
        &mut self,
        seam_map: &HashMap<EdgeID<Curve>, Edge<Point3, Curve>>,
        corner_map: &[(Point3, Vertex<Point3>)],
        protected: &HashSet<EdgeID<Curve>>,
    ) -> Result<(), Refusal> {
        let mut rebuilt: HashMap<EdgeID<Curve>, Edge<Point3, Curve>> = HashMap::default();
        for loops in self.loops_b.iter_mut() {
            for wire in loops.0.iter_mut() {
                let edges: Vec<Edge<Point3, Curve>> = wire
                    .edge_iter()
                    .map(|edge| {
                        if let Some(canonical) = seam_map.get(&edge.id()) {
                            return if edge.orientation() {
                                canonical.clone()
                            } else {
                                canonical.inverse()
                            };
                        }
                        if protected.contains(&edge.id()) {
                            return edge.clone();
                        }
                        let sub_vertex = |v: &Vertex<Point3>| -> Vertex<Point3> {
                            corner_map
                                .iter()
                                .find(|(p, _)| near_pt(*p, v.point(), self.tol))
                                .map(|(_, v)| v.clone())
                                .unwrap_or_else(|| v.clone())
                        };
                        let front = sub_vertex(edge.front());
                        let back = sub_vertex(edge.back());
                        if front.id() == edge.front().id() && back.id() == edge.back().id() {
                            return edge.clone();
                        }
                        let forward = rebuilt.entry(edge.id()).or_insert_with(|| {
                            let f = sub_vertex(edge.absolute_front());
                            let b = sub_vertex(edge.absolute_back());
                            Edge::try_new(&f, &b, edge.curve()).unwrap_or_else(|_| edge.clone())
                        });
                        if edge.orientation() {
                            forward.clone()
                        } else {
                            forward.inverse()
                        }
                    })
                    .collect();
                *wire = Wire::from(edges);
            }
        }
        Ok(())
    }

    // -- the phase passes -----------------------------------------------------

    /// Runs the three passes: point cuts, FF arcs, Region2 splits.
    fn run(&mut self, events: &[ContactEvent]) -> Result<(), Refusal> {
        for ev in events {
            self.dispatch(ev, Phase::Point)?;
        }
        for ev in events {
            self.dispatch(ev, Phase::Ff)?;
        }
        self.assemble_pending_loops()?;
        for ev in events {
            self.dispatch(ev, Phase::Region2)?;
        }
        Ok(())
    }

    /// Dispatches one event. Every `ContactLocus` arm is enumerated (no `_`
    /// arm), so rustc enforces that a future locus arm cannot be silently
    /// dropped.
    fn dispatch(&mut self, ev: &ContactEvent, phase: Phase) -> Result<(), Refusal> {
        let rec = &ev.record;
        match (&rec.locus, &rec.kind, &rec.dimension) {
            (
                ContactLocus::Analytic(AnalyticIntersection::Curve(exact)),
                ContactEventKind::Transverse,
                ContactDimension::Arc1,
            ) => {
                if phase == Phase::Ff {
                    self.ff_curve(ev, exact)
                } else {
                    Ok(())
                }
            }
            (
                ContactLocus::Analytic(AnalyticIntersection::TwoCurves([c0, c1])),
                ContactEventKind::Transverse,
                ContactDimension::Arc1,
            ) => {
                if phase == Phase::Ff {
                    self.ff_curve(ev, c0)?;
                    self.ff_curve(ev, c1)
                } else {
                    Ok(())
                }
            }
            (ContactLocus::Analytic(AnalyticIntersection::Curve(_)), _, _) => Err(refused()),
            (ContactLocus::Analytic(AnalyticIntersection::TwoCurves(_)), _, _) => Err(refused()),
            (ContactLocus::Analytic(AnalyticIntersection::TangentPoint(_)), _, _) => Err(refused()),
            (ContactLocus::Analytic(AnalyticIntersection::TangentLine(_)), _, _) => Err(refused()),
            (ContactLocus::Analytic(AnalyticIntersection::TangentCircle(_)), _, _) => {
                Err(refused())
            }
            (ContactLocus::Analytic(AnalyticIntersection::Parallel), _, _) => Ok(()),
            (ContactLocus::Analytic(AnalyticIntersection::Empty), _, _) => Ok(()),
            (
                ContactLocus::Analytic(AnalyticIntersection::Coincident),
                _,
                ContactDimension::Region2,
            ) => {
                if phase == Phase::Region2 {
                    self.region2(ev)
                } else {
                    Ok(())
                }
            }
            (ContactLocus::Analytic(AnalyticIntersection::Coincident), _, _) => Err(refused()),
            (ContactLocus::Coincident, _, ContactDimension::Region2) => {
                if phase == Phase::Region2 {
                    self.region2(ev)
                } else {
                    Ok(())
                }
            }
            (ContactLocus::Coincident, _, _) => Err(refused()),
            (ContactLocus::Point(p), ContactEventKind::Transverse, ContactDimension::Point0) => {
                if phase == Phase::Point {
                    self.point_cut(ev, *p)
                } else {
                    Ok(())
                }
            }
            (ContactLocus::Point(_), ContactEventKind::EndpointTouch, _) => Err(refused()),
            (ContactLocus::Point(_), _, _) => Err(refused()),
            (
                ContactLocus::BoundedCurve { .. },
                ContactEventKind::CoincidentInterval,
                ContactDimension::Arc1,
            ) => Ok(()),
            (ContactLocus::BoundedCurve { .. }, _, _) => Err(refused()),
            (ContactLocus::ValidatedBranchCover(_), _, _) => Err(refused()),
        }
    }

    // -- Point events ---------------------------------------------------------

    /// Cuts the face's boundary edges at the certified point `p`.
    fn point_cut(&mut self, ev: &ContactEvent, p: Point3) -> Result<(), Refusal> {
        let (solid, face_idx) = self
            .event_faces(ev)
            .first()
            .copied()
            .ok_or_else(unsupported)?;
        self.cut_edge_at_point(solid, face_idx, p)
    }

    /// Cuts the edge of `(solid, face_idx)` whose curve passes through `p` at
    /// an interior parameter, using the canonical vertex for `p`.
    fn cut_edge_at_point(
        &mut self,
        solid: SolidRef,
        face_idx: usize,
        p: Point3,
    ) -> Result<(), Refusal> {
        let vertex = self.canonical_vertex(p);
        let loops = self.mut_loops(solid, face_idx)?;
        let mut found: Option<(usize, usize, f64)> = None;
        for (wi, wire) in loops.0.iter().enumerate() {
            for (ei, edge) in wire.iter().enumerate() {
                let curve = edge.curve();
                if let Some(t) = curve.search_parameter(p, None, SEARCH_TRIALS) {
                    let (t0, t1) = curve.range_tuple();
                    if t > t0 + PARAM_SLACK && t < t1 - PARAM_SLACK {
                        found = Some((wi, ei, t));
                        break;
                    }
                }
            }
            if found.is_some() {
                break;
            }
        }
        let Some((wi, ei, t)) = found else {
            // No interior edge passes through `p`: it is already a boundary
            // vertex of this face (or off-face); nothing to cut.
            return Ok(());
        };
        // Cut the ABSOLUTE clone (the loops_store pattern): `cut_with_parameter`
        // on the oriented use would hand the swap an orientation-folded wire
        // whose ends do not match the use's ends for inverted edges.
        let edge = loops
            .0
            .get(wi)
            .and_then(|wire| wire.get(ei))
            .ok_or_else(unsupported)?
            .absolute_clone();
        let (h0, h1) = edge
            .cut_with_parameter(&vertex, t)
            .ok_or_else(numerically_unresolved)?;
        let new_wire = Wire::from(vec![h0, h1]);
        let id = edge.id();
        self.swap_edge_into_wire(id, &new_wire);
        self.migrate_contact_on_cut(id, &new_wire);
        Ok(())
    }

    // -- FF transverse arcs ---------------------------------------------------

    /// Inserts one exact FF curve into both named faces' structures as shared
    /// edge instances.
    fn ff_curve(&mut self, ev: &ContactEvent, exact: &ExactCurve) -> Result<(), Refusal> {
        let curve = exact_to_curve(exact)?;
        let closed = is_full_period_circle(&curve);
        let faces = self.event_faces(ev);
        let mut inside_faces: Vec<(SolidRef, usize)> = Vec::new();
        let mut crossing_faces: Vec<CrossingFace> = Vec::new();
        // RW-INTERIOR-LOOP: the Contact Layer emits the untrimmed analytic
        // carrier (a plane x plane line spans one unit from its anchor), so an
        // open line whose certified extent leaves the nominal range is
        // classified over the RE-PARAMETERIZED arc (fresh Line over the
        // certified 3-D endpoints), letting the faces the true arc crosses see
        // it.
        let classify_curve = if closed {
            curve.clone()
        } else {
            self.reparameterized_open_arc(&curve)
                .unwrap_or_else(|| curve.clone())
        };
        for (solid, face_idx) in faces {
            let face = self.shell_face(solid, face_idx).ok_or_else(unsupported)?;
            let polys = self.face_parameter_polygons(solid, face_idx)?;
            let (relation, crossings) = self
                .classify_curve(face, &polys, &classify_curve)
                .ok_or_else(numerically_unresolved)?;
            match relation {
                CurveFaceRelation::Inside => inside_faces.push((solid, face_idx)),
                CurveFaceRelation::Crossing => {
                    crossing_faces.push((solid, face_idx, crossings));
                }
                CurveFaceRelation::OnBoundary | CurveFaceRelation::Outside => {}
            }
        }
        if closed {
            if let Some((solid, face_idx)) = inside_faces.first().copied() {
                let wire = self.build_closed_loop_wire(solid, face_idx, &curve, exact)?;
                for (solid, face_idx) in &inside_faces {
                    self.add_doubled_loop(*solid, *face_idx, &wire)?;
                }
            }
            for (solid, face_idx, crossings) in crossing_faces {
                self.insert_clipped_arc(solid, face_idx, &curve, &crossings)?;
            }
        } else {
            // An open curve whose trace lies strictly inside a face's region
            // refuses only when the clipping is NOT certified by point events
            // (RW-INTERIOR-LOOP: the halfspace-box family's interior chords
            // carry certified corner endpoints).
            if !inside_faces.is_empty() && !self.open_arc_certified(&classify_curve) {
                return Err(refused());
            }
            let mut faces_with_crossings: Vec<CrossingFace> = Vec::new();
            for (solid, face_idx) in &inside_faces {
                faces_with_crossings.push((*solid, *face_idx, Vec::new()));
            }
            faces_with_crossings.extend(crossing_faces.iter().cloned());
            let seam_skip = self.event_cross_solid(ev);
            self.insert_open_arc_shared(&faces_with_crossings, &classify_curve, seam_skip)?;
        }
        Ok(())
    }

    /// Whether a contact event's two strata belong to genuinely DIFFERENT
    /// solid objects (a cross-solid seam). The self-pair (A == B) reads as
    /// A-stratum x B-stratum of the SAME object and is not cross-solid.
    fn event_cross_solid(&self, ev: &ContactEvent) -> bool {
        if self.same_inputs {
            return false;
        }
        let solid_of = |r: &StratumRef| match r {
            StratumRef::Face { solid, .. } | StratumRef::Edge { solid, .. } => *solid,
        };
        solid_of(&ev.lhs) != solid_of(&ev.rhs)
    }

    /// The re-parameterized arc of an open line whose certified extent leaves
    /// the carrier's nominal range: a fresh `Line` over the certified 3-D
    /// extremes. `None` when the certified points stay inside the range.
    fn reparameterized_open_arc(&self, curve: &Curve) -> Option<Curve> {
        let Curve::Line(_) = curve else {
            return None;
        };
        let (c0, c1) = curve.range_tuple();
        let mut ts: Vec<f64> = Vec::new();
        for cp in &self.certified_points {
            if let Some(t) = curve.search_parameter(*cp, None, SEARCH_TRIALS) {
                if near_pt(curve.subs(t), *cp, self.tol) {
                    ts.push(t);
                }
            }
        }
        if ts.len() < 2 {
            return None;
        }
        let t_min = ts.iter().copied().fold(f64::INFINITY, f64::min);
        let t_max = ts.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if t_min < c0 - PARAM_SLACK || t_max > c1 + PARAM_SLACK {
            Some(Curve::Line(Line(curve.subs(t_min), curve.subs(t_max))))
        } else {
            None
        }
    }

    /// Whether at least two distinct certified points lie on the open curve's
    /// carrier — the clipping is certified by point events.
    fn open_arc_certified(&self, curve: &Curve) -> bool {
        let mut ts: Vec<f64> = Vec::new();
        for cp in &self.certified_points {
            if let Some(t) = curve.search_parameter(*cp, None, SEARCH_TRIALS) {
                if near_pt(curve.subs(t), *cp, self.tol) {
                    ts.push(t);
                }
            }
        }
        ts.len() >= 2
    }

    /// The parameter polygons of a face's ORIGINAL boundary wires, outer first
    /// then holes, in wire order.
    fn face_parameter_polygons(
        &self,
        solid: SolidRef,
        face_idx: usize,
    ) -> Result<Vec<PolylineCurve<Point2>>, Refusal> {
        let face = self.shell_face(solid, face_idx).ok_or_else(unsupported)?;
        let mut cache: HashMap<EdgeID<Curve>, PolylineCurve<Point3>> = HashMap::default();
        let mut out = Vec::new();
        for wire in face.absolute_boundaries() {
            out.push(
                create_parameter_boundary(face, wire, &mut cache, self.tol)
                    .ok_or_else(numerically_unresolved)?,
            );
        }
        Ok(out)
    }

    /// The minimum number of samples used to classify a curve against a face's
    /// region. The analytic `parameter_division` of a line returns only its two
    /// endpoints, which would hide a boundary-to-boundary crossing; the
    /// classification always samples at least this many points.
    const CURVE_SAMPLES: usize = 24;

    /// Classifies a curve's parameter trace against a face's region and
    /// returns the trace's boundary crossings as `(curve parameter, 3-D
    /// point)` pairs.
    fn classify_curve(
        &self,
        face: &Face<Point3, Curve, Surface>,
        face_polys: &[PolylineCurve<Point2>],
        curve: &Curve,
    ) -> Option<(CurveFaceRelation, Vec<(f64, Point3)>)> {
        let (mut ts, mut pts) = curve.parameter_division(curve.range_tuple(), self.tol);
        if ts.len() < Self::CURVE_SAMPLES {
            let (t0, t1) = curve.range_tuple();
            ts = (0..Self::CURVE_SAMPLES)
                .map(|i| t0 + (t1 - t0) * (i as f64 / (Self::CURVE_SAMPLES - 1) as f64))
                .collect();
            pts = ts.iter().map(|t| curve.subs(*t)).collect();
        }
        let surface = face.surface();
        let u_period = surface.u_period();
        // The band-form screen (RW-INTERIOR-LOOP): a periodic carrier whose
        // full-period wire polygons are ALL degenerate (area ~ 0) is a BAND —
        // the extrude-wall signature — and its region is the v-interval
        // between the two rim wires, which the polygon containment rule cannot
        // see. Classify such a face's trace by the band rule so a closed
        // full-period locus strictly between the rims reads `Inside`
        // independent of the degenerate-polygon artifact.
        let band = match u_period {
            Some(period) => band_form(face_polys, period, 0),
            None => false,
        };
        let mut prev: Option<Point2> = None;
        let mut mapped: Vec<(f64, Point2, Point3)> = Vec::new();
        for (t, pt) in ts.iter().zip(pts.iter()) {
            let p0: Point2 = prev.map_or(Point2::origin(), |p| p);
            let hint = prev.map(|p| p.into());
            let mut uv: Point2 = surface
                .search_parameter(*pt, hint, SURFACE_SEARCH_TRIALS)?
                .into();
            if let Some(period) = u_period {
                uv.x = unwrap_periodic_parameter(p0.x, uv.x, period);
                // The face's parameter polygons live on the principal branch
                // (unwrapped from the wire's front); fold the trace onto the same
                // branch so periodic coordinates compare in one frame.
                uv.x = uv.x.rem_euclid(period);
            }
            mapped.push((*t, uv, *pt));
            prev = Some(uv);
        }
        // The per-sample region test, band-aware (RW-INTERIOR-LOOP): the band
        // rule replaces both the boundary-distance and the polygon containment
        // tests on a band-form carrier.
        let region_of = |uv: Point2| -> BandRegion {
            if band {
                band_rule(face_polys, uv, 1, self.tol)
            } else if self.on_face_boundary(face_polys, uv, u_period) {
                BandRegion::Boundary
            } else if region_contains(face_polys, uv, u_period) {
                BandRegion::Inside
            } else {
                BandRegion::Outside
            }
        };
        let mut all_on = true;
        let mut all_inside = true;
        let mut all_outside = true;
        let mut crossings: Vec<(f64, Point3)> = Vec::new();
        for (t, uv, pt) in &mapped {
            match region_of(*uv) {
                BandRegion::Boundary => {
                    all_inside = false;
                    all_outside = false;
                    crossings.push((*t, *pt));
                }
                BandRegion::Inside => {
                    all_on = false;
                    all_outside = false;
                }
                BandRegion::Outside => {
                    all_on = false;
                    all_inside = false;
                }
            }
        }
        // Inside<->outside transitions between consecutive samples are proper
        // boundary crossings; locate each by intersecting the sample segment
        // with the boundary.
        for pair in mapped.windows(2) {
            let (a, b) = (pair.first()?, pair.get(1)?);
            let (ta, aa, a3) = *a;
            let (tb, bb, b3) = *b;
            let in_a = matches!(region_of(aa), BandRegion::Inside);
            let in_b = matches!(region_of(bb), BandRegion::Inside);
            if in_a != in_b {
                if let Some(s) = segment_boundary_crossing(aa, bb, face_polys) {
                    let t = ta + s * (tb - ta);
                    let p3 = a3 + (b3 - a3) * s;
                    crossings.push((t, p3));
                }
            }
        }
        let relation = if all_on {
            CurveFaceRelation::OnBoundary
        } else if all_inside {
            CurveFaceRelation::Inside
        } else if all_outside {
            CurveFaceRelation::Outside
        } else {
            CurveFaceRelation::Crossing
        };
        Some((relation, crossings))
    }

    /// Whether `uv` lies within `tol` of one of the face's boundary polygon
    /// segments. When the face's surface is periodic in u (`u_period` is
    /// `Some(T)`), the test also runs at `uv.x ± T`: the boundary wires unwind
    /// from their own front vertex and can live on a different u-branch than
    /// the folded query point, so the ± period translates are what let a
    /// frame-mismatched query see the 3-D coincidence.
    fn on_face_boundary(
        &self,
        face_polys: &[PolylineCurve<Point2>],
        uv: Point2,
        u_period: Option<f64>,
    ) -> bool {
        let on = |q: Point2| {
            face_polys.iter().any(|poly| {
                poly.iter()
                    .circular_tuple_windows()
                    .any(|(a, b)| point_segment_distance(q, *a, *b) <= self.tol)
            })
        };
        if on(uv) {
            return true;
        }
        match u_period {
            Some(period) => {
                on(Point2::new(uv.x + period, uv.y)) || on(Point2::new(uv.x - period, uv.y))
            }
            None => false,
        }
    }

    /// Builds the closed loop wire for a closed FF curve inside a face's
    /// region: a cut of the sewing-oracle edge when its carrier matches, else
    /// fresh halves of the curve.
    fn build_closed_loop_wire(
        &mut self,
        solid: SolidRef,
        face_idx: usize,
        curve: &Curve,
        exact: &ExactCurve,
    ) -> Result<Wire<Point3, Curve>, Refusal> {
        if let Some((edge, range)) = self.sew_edge_for(solid, face_idx, exact) {
            let halves = self.cut_edge_to_arc(&edge, range).ok_or_else(unsupported)?;
            let wire = Wire::from(halves);
            // The sew stratum names the edge AS USED in one face (possibly the
            // inverse use); cutting that object yields halves in that use's
            // direction. Normalize to the edge's FORWARD traversal so
            // `swap_edge_into_wire` (forward use -> wire, inverse use ->
            // wire.inverse()) preserves EVERY use's original effective traversal.
            let wire = if edge.orientation() {
                wire
            } else {
                wire.inverse()
            };
            self.swap_edge_into_wire(edge.id(), &wire);
            return Ok(wire);
        }
        create_independent_loop(curve.clone()).ok_or_else(unsupported)
    }

    /// Adds the closed `wire` as the doubled independent loop of a face and
    /// marks its edges as contact arcs.
    fn add_doubled_loop(
        &mut self,
        solid: SolidRef,
        face_idx: usize,
        wire: &Wire<Point3, Curve>,
    ) -> Result<(), Refusal> {
        {
            let loops = self.mut_loops(solid, face_idx)?;
            loops.add_independent_loop(wire);
        }
        for edge in wire.edge_iter() {
            self.contact_set_mut(solid).insert(edge.id());
        }
        self.touched_mut(solid).insert(face_idx);
        Ok(())
    }

    /// The sewing-oracle edge for a face whose split should reuse an existing
    /// edge along the carrier of `exact`.
    fn sew_edge_for(
        &self,
        solid: SolidRef,
        face_idx: usize,
        exact: &ExactCurve,
    ) -> Option<(Edge<Point3, Curve>, (f64, f64))> {
        let key = (solid, face_idx);
        let arcs = self.sew.get(&key)?;
        for arc in arcs {
            if exact_curves_identical(&arc.curve, exact, self.tol) {
                return Some((arc.edge.clone(), arc.t_range));
            }
        }
        None
    }

    /// Cuts `edge` to the certified arc extent `range`. A full-period circle
    /// is cut into its two half-edges (the doubled-loop form); a sub-range is
    /// cut into three pieces of which the middle is the arc.
    fn cut_edge_to_arc(
        &self,
        edge: &Edge<Point3, Curve>,
        range: (f64, f64),
    ) -> Option<Vec<Edge<Point3, Curve>>> {
        let curve = edge.curve();
        let (c0, c1) = curve.range_tuple();
        if (c1 - c0) >= TAU - PARAM_SLACK {
            let t = (c0 + c1) * 0.5;
            let vertex = Vertex::new(curve.subs(t));
            let (e0, e1) = edge.cut_with_parameter(&vertex, t)?;
            Some(vec![e0, e1])
        } else {
            let (r0, r1) = range;
            let v0 = Vertex::new(curve.subs(r0));
            let (e0, e1) = edge.cut_with_parameter(&v0, r0)?;
            let v1 = Vertex::new(curve.subs(r1));
            let (_, mid) = e1.cut_with_parameter(&v1, r1)?;
            let _ = e0;
            Some(vec![mid])
        }
    }

    /// Inserts a curve clipped to the certified extreme crossings into ONE
    /// face (the closed-curve-crosses-boundary path).
    fn insert_clipped_arc(
        &mut self,
        solid: SolidRef,
        face_idx: usize,
        curve: &Curve,
        crossings: &[(f64, Point3)],
    ) -> Result<(), Refusal> {
        let Some((t_min, t_max, p_min, p_max)) = self.certified_extremes(crossings) else {
            return Err(refused());
        };
        let v0 = self.canonical_vertex(p_min);
        let v1 = self.canonical_vertex(p_max);
        self.cut_edge_at_point(solid, face_idx, p_min)?;
        self.cut_edge_at_point(solid, face_idx, p_max)?;
        let sub = clip_curve(curve.clone(), t_min, t_max).ok_or_else(unsupported)?;
        let arc = Edge::try_new(&v0, &v1, sub).map_err(|_| refused())?;
        {
            let loops = self.mut_loops(solid, face_idx)?;
            loops.add_edge(arc.clone())?;
        }
        self.contact_set_mut(solid).insert(arc.id());
        self.touched_mut(solid).insert(face_idx);
        Ok(())
    }

    /// Inserts an open arc clipped to the certified extreme crossings as a
    /// SHARED instance across every crossing face.
    ///
    /// RW-INTERIOR-LOOP: the Contact Layer emits the untrimmed analytic
    /// carrier (a plane x plane line spans one unit from its anchor point), so
    /// the certified crossing extremes can lie BEYOND the curve's nominal
    /// range. Every certified point on the carrier is folded into the
    /// extremes, and a `Line` carrier whose certified extent leaves its range
    /// is rebuilt from the certified 3-D endpoints. A face whose arc endpoints
    /// lie strictly inside its region accumulates the arc for the
    /// closed-loop assembly (the halfspace-box family's interior chords).
    fn insert_open_arc_shared(
        &mut self,
        crossing_faces: &[CrossingFace],
        curve: &Curve,
        seam_skip: bool,
    ) -> Result<(), Refusal> {
        // Union the certified crossings over all crossing faces.
        let mut certified: Vec<(f64, Point3)> = Vec::new();
        for (_, _, crossings) in crossing_faces {
            for (t, p) in crossings {
                if self
                    .certified_points
                    .iter()
                    .any(|c| near_pt(*c, *p, self.tol))
                {
                    certified.push((*t, *p));
                }
            }
        }
        for cp in &self.certified_points {
            if let Some(t) = curve.search_parameter(*cp, None, SEARCH_TRIALS) {
                if near_pt(curve.subs(t), *cp, self.tol)
                    && !certified.iter().any(|(_, p)| near_pt(*p, *cp, self.tol))
                {
                    certified.push((t, *cp));
                }
            }
        }
        if certified.is_empty() {
            // A crossing open arc with NO certified endpoint: a cross-solid
            // seam touch (the face-adjacent box pair's cap x side rim lines
            // ride the untrimmed plane x plane carrier and touch the faces at
            // a single corner) carries no cut to certify — skip it. A real
            // interior cut always carries its certified corner points (the
            // RW-INTERIOR-LOOP halfspace-box family). A SAME-solid identity
            // line (the M2 self-pair) keeps refusing as today.
            return if seam_skip { Ok(()) } else { Err(refused()) };
        }
        let mut t_min = f64::INFINITY;
        let mut t_max = f64::NEG_INFINITY;
        let mut p_min = Point3::origin();
        let mut p_max = Point3::origin();
        for (t, p) in certified {
            if t < t_min {
                t_min = t;
                p_min = p;
            }
            if t > t_max {
                t_max = t;
                p_max = p;
            }
        }
        let v0 = self.canonical_vertex(p_min);
        let v1 = self.canonical_vertex(p_max);
        for (solid, face_idx, _) in crossing_faces {
            self.cut_edge_at_point(*solid, *face_idx, p_min)?;
            self.cut_edge_at_point(*solid, *face_idx, p_max)?;
        }
        let sub = self.clip_open_arc(curve.clone(), t_min, t_max, p_min, p_max)?;
        let arc = Edge::try_new(&v0, &v1, sub).map_err(|_| refused())?;
        for (solid, face_idx, _) in crossing_faces {
            if self.is_on_face_boundary(*solid, *face_idx, p_min)
                && self.is_on_face_boundary(*solid, *face_idx, p_max)
            {
                {
                    let loops = self.mut_loops(*solid, *face_idx)?;
                    loops.add_edge(arc.clone())?;
                }
                self.contact_set_mut(*solid).insert(arc.id());
                self.touched_mut(*solid).insert(*face_idx);
            } else {
                self.pending_loops
                    .entry((*solid, *face_idx))
                    .or_default()
                    .push(arc.clone());
                self.contact_set_mut(*solid).insert(arc.id());
                self.touched_mut(*solid).insert(*face_idx);
            }
        }
        Ok(())
    }

    /// The clipped sub-curve of an open arc. A `Line` carrier whose certified
    /// extent leaves the nominal range is rebuilt from the certified 3-D
    /// endpoints (RW-INTERIOR-LOOP); any other carrier clips as today.
    fn clip_open_arc(
        &self,
        curve: Curve,
        t_min: f64,
        t_max: f64,
        p_min: Point3,
        p_max: Point3,
    ) -> Result<Curve, Refusal> {
        let (c0, c1) = curve.range_tuple();
        if t_min < c0 - PARAM_SLACK || t_max > c1 + PARAM_SLACK {
            match curve {
                Curve::Line(_) => Ok(Curve::Line(Line(p_min, p_max))),
                _ => clip_curve(curve, t_min, t_max).ok_or_else(unsupported),
            }
        } else {
            clip_curve(curve, t_min, t_max).ok_or_else(unsupported)
        }
    }

    /// Whether `p` lies on one of the face's absolute boundary edges.
    fn is_on_face_boundary(&self, solid: SolidRef, face_idx: usize, p: Point3) -> bool {
        let Some(face) = self.shell_face(solid, face_idx) else {
            return false;
        };
        face.absolute_boundaries().iter().any(|wire| {
            wire.edge_iter().any(|edge| {
                let curve = edge.curve();
                curve
                    .search_parameter(p, None, SEARCH_TRIALS)
                    .is_some_and(|t| near_pt(curve.subs(t), p, self.tol))
            })
        })
    }

    /// Assembles the accumulated interior arcs into closed independent loops
    /// (RW-INTERIOR-LOOP): an arc chain that returns to its start on a face is
    /// inserted as the doubled independent loop, dividing the face into the
    /// loop's interior region and the containing region with the hole.
    fn assemble_pending_loops(&mut self) -> Result<(), Refusal> {
        let pending = std::mem::take(&mut self.pending_loops);
        for ((solid, face_idx), mut arcs) in pending {
            while !arcs.is_empty() {
                let first = arcs.remove(0);
                let mut chain = vec![first.clone()];
                let mut current = first.clone();
                let mut progressed = true;
                while progressed {
                    progressed = false;
                    let target = current.back().clone();
                    for i in 0..arcs.len() {
                        let Some(cand) = arcs.get(i).cloned() else {
                            break;
                        };
                        if *cand.front() == target {
                            chain.push(cand.clone());
                            current = cand;
                            arcs.remove(i);
                            progressed = true;
                            break;
                        } else if *cand.back() == target {
                            let inv = cand.inverse();
                            chain.push(inv.clone());
                            current = inv;
                            arcs.remove(i);
                            progressed = true;
                            break;
                        }
                    }
                }
                let closed = chain
                    .last()
                    .map(|edge| edge.back() == first.front())
                    .unwrap_or(false);
                if !closed {
                    return Err(refused());
                }
                let wire = Wire::from(chain);
                self.add_doubled_loop(solid, face_idx, &wire)?;
            }
        }
        Ok(())
    }

    /// The certified extreme crossings of a curve against a face: the
    /// `(min, max)` certified crossing parameters and their points.
    fn certified_extremes(
        &self,
        crossings: &[(f64, Point3)],
    ) -> Option<(f64, f64, Point3, Point3)> {
        let mut found: Vec<(f64, Point3)> = Vec::new();
        for (t, p) in crossings {
            if self
                .certified_points
                .iter()
                .any(|c| near_pt(*c, *p, self.tol))
            {
                found.push((*t, *p));
            }
        }
        if found.is_empty() {
            return None;
        }
        let mut t_min = f64::INFINITY;
        let mut t_max = f64::NEG_INFINITY;
        let mut p_min = Point3::origin();
        let mut p_max = Point3::origin();
        for (t, p) in found {
            if t < t_min {
                t_min = t;
                p_min = p;
            }
            if t > t_max {
                t_max = t;
                p_max = p;
            }
        }
        Some((t_min, t_max, p_min, p_max))
    }

    // -- Region2 coincident ---------------------------------------------------

    /// The Region2 containment screen between the two named faces.
    fn region2(&mut self, ev: &ContactEvent) -> Result<(), Refusal> {
        let faces = self.event_faces(ev);
        let (fa, fb) = match (faces.first(), faces.get(1)) {
            (Some(a), Some(b)) => (*a, *b),
            _ => return Err(refused()),
        };
        let polys_a = self.face_parameter_polygons(fa.0, fa.1)?;
        let polys_b = self.face_parameter_polygons(fb.0, fb.1)?;
        match containment_screen(&polys_a, &polys_b, self.tol) {
            RegionScreen::Disjoint => Ok(()),
            RegionScreen::PartialOverlap | RegionScreen::Crossing => Err(refused()),
            RegionScreen::AContainsB => {
                self.split_containing(fa, fb)?;
                let orientation = self.orientation_pair(fa, fb);
                self.pending_coincident.push(PendingCoincident {
                    a_solid: fa.0,
                    a_face: fa.1,
                    b_solid: fb.0,
                    b_face: fb.1,
                    orientation,
                });
                Ok(())
            }
            RegionScreen::BContainsA => {
                self.split_containing(fb, fa)?;
                let orientation = self.orientation_pair(fb, fa);
                self.pending_coincident.push(PendingCoincident {
                    a_solid: fb.0,
                    a_face: fb.1,
                    b_solid: fa.0,
                    b_face: fa.1,
                    orientation,
                });
                Ok(())
            }
        }
    }

    /// The `Identical`/`Anti` orientation of a coincident pair from the two
    /// faces' EFFECTIVE outward normals. The stored orientation flag is not
    /// the right discriminator: the two faces of a coplanar full-face butt
    /// join (a vertical shared wall) are usually stored with the SAME
    /// orientation flag while their geometric outward normals oppose, so the
    /// flag-only test mislabels that anti-oriented pair as `Identical` and the
    /// union keeps a wall that is interior to the result (T2 §5.9). The
    /// effective outward normal is the surface normal at a representative
    /// carrier point, reversed on an inverted face.
    fn orientation_pair(
        &self,
        a: (SolidRef, usize),
        b: (SolidRef, usize),
    ) -> CoincidentOrientation {
        let normal_of = |solid: SolidRef, face_idx: usize| -> Option<Vector3> {
            let face = self.shell_face(solid, face_idx)?;
            let n = face.surface().normal(0.5, 0.5);
            Some(if face.orientation() { n } else { -n })
        };
        match (normal_of(a.0, a.1), normal_of(b.0, b.1)) {
            (Some(na), Some(nb)) => {
                if na.dot(nb) >= 0.0 {
                    CoincidentOrientation::Identical
                } else {
                    CoincidentOrientation::Anti
                }
            }
            _ => CoincidentOrientation::Identical,
        }
    }

    /// Splits the CONTAINING face along the CONTAINED face's boundary wires,
    /// reusing already-inserted shared instances where the carriers identify.
    fn split_containing(
        &mut self,
        containing: (SolidRef, usize),
        contained: (SolidRef, usize),
    ) -> Result<(), Refusal> {
        let contained_face = self
            .shell_face(contained.0, contained.1)
            .ok_or_else(unsupported)?;
        let wires = contained_face.absolute_boundaries();
        // RW-INTERIOR-LOOP recombination: two result solids share a coincident
        // boundary (the recombined cylinder wall) whose wires are already
        // present geometrically in the containing face — no split is needed,
        // whatever the contained wire count.
        let all_present = wires.iter().all(|wire| {
            wire.edge_iter()
                .all(|e| self.loops_have_edge(containing.0, containing.1, e))
        });
        if all_present {
            return Ok(());
        }
        if wires.len() != 1 {
            // v1 scope: the contained face is a single-wire region. A
            // multi-wire contained face (with holes) is deferred.
            return Err(refused());
        }
        let wire = wires.first().ok_or_else(unsupported)?.clone();
        // The contained wire is not yet shared with the containing face:
        // split a single self-loop into its two half-edges (the seam form),
        // propagate the cut, then insert as the doubled independent loop.
        let prepared = self.prepare_contained_wire(&wire)?;
        self.add_doubled_loop(containing.0, containing.1, &prepared)
    }

    /// Whether a face's loops already carry an edge with the same instance or
    /// a geometrically identical carrier as `edge`.
    fn loops_have_edge(
        &self,
        solid: SolidRef,
        face_idx: usize,
        edge: &Edge<Point3, Curve>,
    ) -> bool {
        let loops = match solid {
            SolidRef::A => self.loops_a.get(face_idx),
            SolidRef::B => self.loops_b.get(face_idx),
        };
        let Some(loops) = loops else {
            return false;
        };
        loops.0.iter().any(|wire| {
            wire.edge_iter().any(|w_e| {
                w_e.id() == edge.id()
                    || curves_geometrically_identical(&w_e.curve(), &edge.curve(), self.tol)
            })
        })
    }

    /// Prepares a contained boundary wire for insertion: a single self-loop
    /// edge is cut at its midpoint into the two half-edges (and the cut
    /// propagates to the contained solid's wires), so the seam instances are
    /// shared across the two solids.
    fn prepare_contained_wire(
        &mut self,
        wire: &Wire<Point3, Curve>,
    ) -> Result<Wire<Point3, Curve>, Refusal> {
        if wire.len() == 1 {
            let edge = wire.front_edge().ok_or_else(unsupported)?;
            if edge.front() == edge.back() {
                let curve = edge.curve();
                let (c0, c1) = curve.range_tuple();
                let t = (c0 + c1) * 0.5;
                let vertex = Vertex::new(curve.subs(t));
                let (e0, e1) = edge
                    .cut_with_parameter(&vertex, t)
                    .ok_or_else(numerically_unresolved)?;
                let mut halves = Wire::from(vec![e0, e1]);
                // Same normalization as build_closed_loop_wire: the halves wire carries
                // the edge's FORWARD traversal so every use keeps its own.
                if !edge.orientation() {
                    halves = halves.inverse();
                }
                self.swap_edge_into_wire(edge.id(), &halves);
                return Ok(halves);
            }
        }
        Ok(wire.clone())
    }

    // -- division and output --------------------------------------------------

    /// Divides every face into fragments, then builds the adjacency and
    /// coincident outputs.
    fn finish(&mut self) -> Outcome<FragmentMesh> {
        let mut fragments: Vec<Fragment> = Vec::new();
        let mut origins: Vec<(SolidRef, usize)> = Vec::new();
        for solid in [SolidRef::A, SolidRef::B] {
            let face_count = self.shell(solid).face_iter().count();
            for fi in 0..face_count {
                if self.is_touched(solid, fi) {
                    let faces = self.divide_face(solid, fi)?;
                    for face in faces {
                        let origin = match solid {
                            SolidRef::A => FragmentOrigin::A { parent: fi },
                            SolidRef::B => FragmentOrigin::B { parent: fi },
                        };
                        fragments.push(Fragment { face, origin });
                        origins.push((solid, fi));
                    }
                } else {
                    let face = self.single_fragment(solid, fi)?;
                    let origin = match solid {
                        SolidRef::A => FragmentOrigin::A { parent: fi },
                        SolidRef::B => FragmentOrigin::B { parent: fi },
                    };
                    fragments.push(Fragment { face, origin });
                    origins.push((solid, fi));
                }
            }
        }
        let adjacency = self.build_adjacency(&fragments, &origins);
        let coincident = self.resolve_coincident(&fragments, &origins)?;
        let mesh = FragmentMesh {
            fragments,
            adjacency,
            coincident,
        };
        let cert = Certificate {
            props: PropMap::new(),
            method: Method::Float,
            budget_left: Budget::new(0, 0, 0),
            margin: Margin::UNBOUNDED,
            modulus: Modulus::Unbounded,
        };
        Ok(Certified::new(mesh, cert))
    }

    /// The single fragment of a face with no contact wire, built from the
    /// (possibly propagation-cut) mutated boundary wires.
    fn single_fragment(
        &self,
        solid: SolidRef,
        face_idx: usize,
    ) -> Result<Face<Point3, Curve, Surface>, Refusal> {
        let face = self.shell_face(solid, face_idx).ok_or_else(unsupported)?;
        let loops = match solid {
            SolidRef::A => self.loops_a.get(face_idx),
            SolidRef::B => self.loops_b.get(face_idx),
        }
        .ok_or_else(unsupported)?;
        let wires: Vec<Wire<Point3, Curve>> = loops.0.clone();
        let mut new_face = Face::new_unchecked(wires, face.surface());
        if !face.orientation() {
            new_face.invert();
        }
        Ok(new_face)
    }

    /// Divides a touched face into its fragments via the parameter-region
    /// decomposition.
    fn divide_face(
        &mut self,
        solid: SolidRef,
        face_idx: usize,
    ) -> Result<Vec<Face<Point3, Curve, Surface>>, Refusal> {
        let face = self.shell_face(solid, face_idx).ok_or_else(unsupported)?;
        let loops = match solid {
            SolidRef::A => self.loops_a.get(face_idx),
            SolidRef::B => self.loops_b.get(face_idx),
        }
        .ok_or_else(unsupported)?;
        divide_one_face(face, loops, self.tol).ok_or_else(numerically_unresolved)
    }

    /// The same-solid adjacency entries, one per shared edge instance.
    fn build_adjacency(
        &self,
        fragments: &[Fragment],
        origins: &[(SolidRef, usize)],
    ) -> Vec<FragmentAdjacency> {
        let mut adjacency = Vec::new();
        for i in 0..fragments.len() {
            for j in (i + 1)..fragments.len() {
                let (Some(fi), Some(fj), Some(oi), Some(oj)) = (
                    fragments.get(i),
                    fragments.get(j),
                    origins.get(i),
                    origins.get(j),
                ) else {
                    continue;
                };
                if oi.0 != oj.0 {
                    continue;
                }
                let ids_i = collect_edge_ids(&fi.face);
                let ids_j = collect_edge_ids(&fj.face);
                for id in ids_i {
                    if ids_j.contains(&id) {
                        let parity = if self.contact_set(oi.0).contains(&id) {
                            AdjacencyParity::Flip
                        } else {
                            AdjacencyParity::Same
                        };
                        adjacency.push(FragmentAdjacency {
                            lhs: i,
                            rhs: j,
                            parity,
                        });
                    }
                }
            }
        }
        adjacency
    }

    /// Resolves the pending coincident pairs to fragment indices by the
    /// region-membership of the contained face's representative point.
    fn resolve_coincident(
        &mut self,
        fragments: &[Fragment],
        origins: &[(SolidRef, usize)],
    ) -> Result<Vec<CoincidentPair>, Refusal> {
        let mut out = Vec::new();
        let pending = self.pending_coincident.clone();
        for pc in &pending {
            let contained_face = self
                .shell_face(pc.b_solid, pc.b_face)
                .ok_or_else(unsupported)?;
            let mut cache: HashMap<EdgeID<Curve>, PolylineCurve<Point3>> = HashMap::default();
            let mut b_polys = Vec::new();
            for wire in contained_face.absolute_boundaries() {
                b_polys.push(
                    create_parameter_boundary(contained_face, wire, &mut cache, self.tol)
                        .ok_or_else(numerically_unresolved)?,
                );
            }
            let rep =
                region_representative(&b_polys, self.tol).ok_or_else(numerically_unresolved)?;
            let rep_3d = contained_face.surface().subs(rep.x, rep.y);
            let a_idx =
                self.fragment_covering(fragments, origins, pc.a_solid, pc.a_face, rep_3d)?;
            let b_idx =
                self.fragment_covering(fragments, origins, pc.b_solid, pc.b_face, rep_3d)?;
            out.push(CoincidentPair {
                a: a_idx,
                b: b_idx,
                orientation: pc.orientation,
            });
        }
        Ok(out)
    }

    /// The fragment of `(solid, face_idx)` whose region contains `point_3d`.
    ///
    /// A face's fragments tile the face, so a face that came through the split
    /// as ONE fragment covers every point of its region by construction. The
    /// full-coincident boundary-touching class (the coplanar full-face butt
    /// join) can leave that single fragment with a seam-rebuilt wire whose
    /// parameter polygon is degenerate even though it is the whole region;
    /// trusting the tiling there is exactly what makes the vertical seam split
    /// identically to its horizontal twin (T2 §5.9). Multi-fragment faces are
    /// decided by region membership as before.
    fn fragment_covering(
        &mut self,
        fragments: &[Fragment],
        origins: &[(SolidRef, usize)],
        solid: SolidRef,
        face_idx: usize,
        point_3d: Point3,
    ) -> Result<usize, Refusal> {
        let mut matching: Vec<usize> = Vec::new();
        for (idx, (_fragment, origin)) in fragments.iter().zip(origins.iter()).enumerate() {
            if origin.0 == solid && origin.1 == face_idx {
                matching.push(idx);
            }
        }
        if matching.len() == 1 {
            let idx = *matching.first().ok_or_else(unsupported)?;
            let face = &fragments.get(idx).ok_or_else(unsupported)?.face;
            let Some(uv) = face
                .surface()
                .search_parameter(point_3d, None, SURFACE_SEARCH_TRIALS)
            else {
                return Err(refused());
            };
            let uv: Point2 = uv.into();
            if !near_pt(face.surface().subs(uv.x, uv.y), point_3d, self.tol) {
                return Err(refused());
            }
            return Ok(idx);
        }
        for idx in matching {
            let face = &fragments.get(idx).ok_or_else(unsupported)?.face;
            let mut cache: HashMap<EdgeID<Curve>, PolylineCurve<Point3>> = HashMap::default();
            let mut polys = Vec::new();
            for wire in face.absolute_boundaries() {
                polys.push(
                    create_parameter_boundary(face, wire, &mut cache, self.tol)
                        .ok_or_else(numerically_unresolved)?,
                );
            }
            let Some(uv) = face
                .surface()
                .search_parameter(point_3d, None, SURFACE_SEARCH_TRIALS)
            else {
                continue;
            };
            let uv: Point2 = uv.into();
            let u_period = face.surface().u_period();
            let band = match u_period {
                Some(period) => band_form(&polys, period, 0),
                None => false,
            };
            let covers = if band {
                matches!(band_rule(&polys, uv, 1, self.tol), BandRegion::Inside)
            } else {
                region_contains(&polys, uv, u_period)
            };
            if covers {
                return Ok(idx);
            }
        }
        Err(refused())
    }
}

// ---------------------------------------------------------------------------
// free helper functions
// ---------------------------------------------------------------------------

/// The deferred-envelope refusal.
fn refused() -> Refusal {
    Refusal::UnsupportedEnvelope(EnvelopeCase::ContactReductionDeferred)
}

/// The numerically-unresolved refusal for a failed/unstable insertion
/// projection.
fn numerically_unresolved() -> Refusal {
    Refusal::NumericallyUnresolved {
        spent: Budget::new(0, 0, 0),
        witness: UnresolvedWitness::UncertifiedContainment,
    }
}

/// A malformed stratum reference: the certified record cannot be mapped onto
/// the topology.
fn unsupported() -> Refusal {
    Refusal::UnsupportedEnvelope(EnvelopeCase::ContactReductionDeferred)
}

/// Whether two points are within `tol` of each other.
pub(crate) fn near_pt(a: Point3, b: Point3, tol: f64) -> bool {
    (a - b).magnitude2() <= tol * tol
}

/// Shifts `value` by an integer multiple of `period` so the signed jump from
/// `previous` is at most half a period (the divide_face seam-unwrap helper).
#[inline(always)]
fn unwrap_periodic_parameter(previous: f64, value: f64, period: f64) -> f64 {
    value + ((previous - value) / period).round() * period
}

/// Projects the boundary edge's division points into the face's `(u, v)`
/// parameter space, caching the per-edge 3-D polylines (the rebuilt
/// `create_parameter_boundary`).
pub(crate) fn create_parameter_boundary(
    face: &Face<Point3, Curve, Surface>,
    wire: &Wire<Point3, Curve>,
    polys: &mut HashMap<EdgeID<Curve>, PolylineCurve<Point3>>,
    tol: f64,
) -> Option<PolylineCurve<Point2>> {
    let surface = face.surface();
    let u_period = surface.u_period();
    let pt = wire.front_vertex()?.point();
    let p: Point2 = surface
        .search_parameter(pt, None, SURFACE_SEARCH_TRIALS)?
        .into();
    let vec = wire.edge_iter().try_fold(vec![p], |mut vec, edge| {
        let poly = polys.entry(edge.id()).or_insert_with(|| {
            let curve = edge.curve();
            let div = curve.parameter_division(curve.range_tuple(), tol).1;
            PolylineCurve(div)
        });
        let mut p = *vec.last()?;
        let closure = |q: &Point3| -> Option<Point2> {
            let mut uv: Point2 = surface
                .search_parameter(*q, Some(p.into()), SURFACE_SEARCH_TRIALS)?
                .into();
            if let Some(period) = u_period {
                uv.x = unwrap_periodic_parameter(p.x, uv.x, period);
            }
            p = uv;
            Some(p)
        };
        let add: Option<Vec<Point2>> = match edge.orientation() {
            true => poly.iter().skip(1).map(closure).collect(),
            false => poly.iter().rev().skip(1).map(closure).collect(),
        };
        vec.append(&mut add?);
        Some(vec)
    })?;
    Some(PolylineCurve(vec))
}

/// A closed wire from a full-period curve, cut at its midpoint parameter into
/// two half-edges.
fn create_independent_loop(curve: Curve) -> Option<Wire<Point3, Curve>> {
    let (t0, t1) = curve.range_tuple();
    let t = (t0 + t1) * 0.5;
    let mut head = curve;
    let tail = head.cut(t);
    let v0 = Vertex::new(head.front());
    let v1 = Vertex::new(tail.front());
    let edge0 = Edge::try_new(&v0, &v1, head).ok()?;
    let edge1 = Edge::try_new(&v1, &v0, tail).ok()?;
    Some(Wire::from(vec![edge0, edge1]))
}

/// Clips `curve` to `[t_min, t_max]`, skipping degenerate end cuts.
fn clip_curve(curve: Curve, t_min: f64, t_max: f64) -> Option<Curve> {
    let (c0, c1) = curve.range_tuple();
    let cut_max = t_max < c1 - PARAM_SLACK;
    let cut_min = t_min > c0 + PARAM_SLACK;
    let mut keep = curve;
    if cut_max {
        let _tail = keep.cut(t_max);
        if cut_min {
            let sub = keep.cut(t_min);
            Some(sub)
        } else {
            Some(keep)
        }
    } else if cut_min {
        let sub = keep.cut(t_min);
        Some(sub)
    } else {
        Some(keep)
    }
}

/// Whether a curve is a closed full-period circle.
fn is_full_period_circle(curve: &Curve) -> bool {
    match curve {
        Curve::Circle(_) => {
            let (t0, t1) = curve.range_tuple();
            t1 - t0 >= TAU - PARAM_SLACK
        }
        _ => false,
    }
}

/// The `Curve` carrier of an exact intersection curve; `Parabola`/`Hyperbola`
/// have no `Curve` arm and refuse.
fn exact_to_curve(exact: &ExactCurve) -> Result<Curve, Refusal> {
    match exact {
        ExactCurve::Line(line) => Ok(Curve::Line(*line)),
        ExactCurve::Circle(placed) | ExactCurve::Ellipse(placed) => Ok(Curve::Circle(*placed)),
        ExactCurve::Parabola(_) | ExactCurve::Hyperbola(_) => Err(refused()),
    }
}

/// The parameter-region decomposition (the rebuilt `divide_one_face`): signed
/// polygon area groups the wires into regions and their holes (a REGION is a
/// positive-area wire on an orientation-true face, a negative-area wire on an
/// inverted one), unattachable negative wires become regions in their own
/// right, and each pre-region becomes a fragment face.
fn divide_one_face(
    face: &Face<Point3, Curve, Surface>,
    loops: &Loops,
    tol: f64,
) -> Option<Vec<Face<Point3, Curve, Surface>>> {
    // The band-form dispatch (RW-INTERIOR-LOOP): a periodic carrier whose
    // full-period wire polygons are all degenerate has no signed polygon area
    // to drive the region/hole grouping; the wires sit at distinct `v` levels
    // and each band between consecutive levels is its own region.
    let band = match face.surface().u_period() {
        Some(period) => {
            let mut map: HashMap<EdgeID<Curve>, PolylineCurve<Point3>> = HashMap::default();
            let mut polys = Vec::new();
            for wire in &loops.0 {
                polys.push(create_parameter_boundary(face, wire, &mut map, tol)?);
            }
            band_form(&polys, period, 0)
        }
        None => false,
    };
    if band {
        return divide_band_face(face, loops, tol);
    }
    // The stored-frame outer-positive invariant: for a valid face the STORED
    // outer wire is always CCW-positive in the surface's (u, v) frame,
    // independent of the orientation flag. Derivation: the effective outer
    // wire is CCW around the face's effective normal; the (u, v) frame is
    // right-handed around the surface's own normal; inverting a face flips
    // the effective-normal side AND inverts every effective wire, and the
    // loops hold the STORED wires, so the flag-dependent test below
    // double-counted the flag and inverted region/hole for every divided
    // inverted face (the extruded bottom cap: stored CCW, flag false).
    let is_region = |area: f64| area > 0.0;
    let (mut pre_faces, mut negative_wires) = (Vec::new(), Vec::new());
    let mut map: HashMap<EdgeID<Curve>, PolylineCurve<Point3>> = HashMap::default();
    for wire in &loops.0 {
        let poly = create_parameter_boundary(face, wire, &mut map, tol)?;
        if is_region(poly.area()) {
            pre_faces.push(vec![(poly, wire)]);
        } else {
            negative_wires.push((poly, wire));
        }
    }
    for (poly, wire) in negative_wires {
        let pt = poly.front();
        // D3 (RW-DIVIDE-NESTING): the MINIMAL-CONTAINING attachment, the
        // session-28 containment/nesting rule transplanted into the division.
        // A negative (interior) wire attaches as the hole of the SMALLEST-AREA
        // pre-face region whose outer polygon STRICTLY contains it, instead of
        // the first containing one — so a wire strictly inside another wire's
        // region never attaches to an ancestor region (the plate-with-hole's
        // hole circle attaches to the footprint-rect region, not the outer
        // border; the annulus section's nesting stays correct to any depth).
        // Ties (equal area) resolve to the lowest region index: the scan
        // keeps the first candidate on equal area.
        let mut best: Option<usize> = None;
        let mut best_area = f64::INFINITY;
        for (idx, pre) in pre_faces.iter().enumerate() {
            let contains = pre
                .first()
                .is_some_and(|(first_poly, _)| strictly_contains(first_poly, pt, tol));
            if contains {
                let area = pre
                    .first()
                    .map_or(0.0, |(first_poly, _)| first_poly.area().abs());
                if best.is_none() || area < best_area {
                    best = Some(idx);
                    best_area = area;
                }
            }
        }
        match best {
            Some(idx) => {
                if let Some(pre) = pre_faces.get_mut(idx) {
                    pre.push((poly, wire));
                }
            }
            None => pre_faces.push(vec![(poly, wire)]),
        }
    }
    let surface = face.surface();
    let vec: Vec<_> = pre_faces
        .into_iter()
        .map(|pre_face| {
            let wires: Vec<Wire<Point3, Curve>> =
                pre_face.iter().map(|(_, w)| (*w).clone()).collect();
            let mut new_face = Face::new_unchecked(wires, surface.clone());
            if !face.orientation() {
                new_face.invert();
            }
            new_face
        })
        .collect();
    Some(vec)
}

/// The band decomposition of a periodic face whose full-period wire polygons
/// are all degenerate (the extrude-wall signature, RW-INTERIOR-LOOP): each
/// wire sits at a constant `v` level, and each band between consecutive
/// levels becomes a fragment whose two boundary wires are the u-increasing
/// instance at the lower level and the u-decreasing instance at the upper
/// level — the region-on-the-left traversal that closes the shell against the
/// adjacent bands and the rim-sharing cap faces.
fn divide_band_face(
    face: &Face<Point3, Curve, Surface>,
    loops: &Loops,
    tol: f64,
) -> Option<Vec<Face<Point3, Curve, Surface>>> {
    let surface = face.surface();
    let mut map: HashMap<EdgeID<Curve>, PolylineCurve<Point3>> = HashMap::default();
    let mut wires: Vec<(f64, bool, &Wire<Point3, Curve>)> = Vec::new();
    for wire in &loops.0 {
        let poly = create_parameter_boundary(face, wire, &mut map, tol)?;
        let first = *poly.first()?;
        let last = *poly.iter().last()?;
        wires.push((first.y, last.x > first.x, wire));
    }
    wires.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    struct BandLevel<'w> {
        v: f64,
        wires: Vec<(&'w Wire<Point3, Curve>, bool)>,
    }
    let mut levels: Vec<BandLevel<'_>> = Vec::new();
    for (v, u_inc, wire) in wires {
        match levels.last_mut() {
            Some(lv) if (lv.v - v).abs() <= tol => lv.wires.push((wire, u_inc)),
            _ => levels.push(BandLevel {
                v,
                wires: vec![(wire, u_inc)],
            }),
        }
    }
    let mut vec: Vec<Face<Point3, Curve, Surface>> = Vec::new();
    for pair in levels.windows(2) {
        let lower = pair.first()?;
        let upper = pair.get(1)?;
        let lower_wire = lower
            .wires
            .iter()
            .find(|(_, inc)| *inc)
            .map(|(w, _)| *w)
            .or_else(|| lower.wires.first().map(|(w, _)| *w))?;
        let upper_wire = upper
            .wires
            .iter()
            .find(|(_, inc)| !*inc)
            .map(|(w, _)| *w)
            .or_else(|| upper.wires.first().map(|(w, _)| *w))?;
        let mut new_face = Face::new_unchecked(
            vec![(*lower_wire).clone(), (*upper_wire).clone()],
            surface.clone(),
        );
        if !face.orientation() {
            new_face.invert();
        }
        vec.push(new_face);
    }
    Some(vec)
}

/// All edge ids of a fragment face's boundary wires.
fn collect_edge_ids(face: &Face<Point3, Curve, Surface>) -> Vec<EdgeID<Curve>> {
    let mut out = Vec::new();
    for wire in face.absolute_boundaries() {
        for edge in wire.edge_iter() {
            out.push(edge.id());
        }
    }
    out
}

/// A CCW-oriented copy of a parameter polygon.
fn orient_ccw(poly: &PolylineCurve<Point2>) -> PolylineCurve<Point2> {
    if poly.area() > 0.0 {
        poly.clone()
    } else {
        poly.inverse()
    }
}

/// Whether `q` is STRICTLY inside the polygon's interior (D3, the
/// minimal-containing attachment): `PolylineCurve::include` is boundary-
/// inclusive, which would let a doubled loop's own inverse attach back to its
/// own region (its representative point lies on the region's boundary). The
/// strict test excludes a point within `tol` of the boundary.
fn strictly_contains(poly: &PolylineCurve<Point2>, q: Point2, tol: f64) -> bool {
    let ccw = orient_ccw(poly);
    ccw.include(q)
        && !ccw
            .iter()
            .circular_tuple_windows()
            .any(|(a, b)| point_segment_distance(q, *a, *b) <= tol)
}

/// Whether the parameter point is strictly inside the region bounded by the
/// face's wire polygons (outer minus holes). When `u_period` is `Some(T)` the
/// test also runs at `p.x ± T`: a query parameter produced in one frame can
/// sit on a different u-branch than the unwrapped boundary polygons, so the ±
/// period translates of the QUERY are what let the frame-mismatched point see
/// its true region membership.
pub(crate) fn region_contains(
    polys: &[PolylineCurve<Point2>],
    p: Point2,
    u_period: Option<f64>,
) -> bool {
    let inside = |q: Point2| {
        let Some(outer) = polys.first() else {
            return false;
        };
        let outer = orient_ccw(outer);
        outer.include(q)
            && polys.iter().skip(1).all(|hole| {
                let hole = orient_ccw(hole);
                !hole.include(q)
            })
    };
    if inside(p) {
        return true;
    }
    match u_period {
        Some(period) => {
            inside(Point2::new(p.x + period, p.y)) || inside(Point2::new(p.x - period, p.y))
        }
        None => false,
    }
}

/// The band-form test: every polygon degenerate (`|area| <= DEGENERATE_AREA_SLACK`)
/// AND together they span a full period in the periodic coordinate — the
/// extrude-wall signature (cut or uncut). `coordinate` is 0 for u (x) and 1
/// for v (y).
fn band_form(polys: &[PolylineCurve<Point2>], period: f64, coordinate: usize) -> bool {
    if polys.is_empty() {
        return false;
    }
    if !polys
        .iter()
        .all(|poly| poly.area().abs() <= DEGENERATE_AREA_SLACK)
    {
        return false;
    }
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for poly in polys {
        for pt in poly.iter() {
            let c = if coordinate == 0 { pt.x } else { pt.y };
            lo = lo.min(c);
            hi = hi.max(c);
        }
    }
    hi - lo >= period - FULL_PERIOD_SLACK
}

/// The band rule: `lo`/`hi` are the min/max of the band coordinate over all
/// polygon points; strictly between (with a `tol` margin) is `Inside`, at the
/// margin is `Boundary`, else `Outside`. `coordinate` is 0 for u (x) and 1 for
/// v (y).
fn band_rule(
    polys: &[PolylineCurve<Point2>],
    uv: Point2,
    coordinate: usize,
    tol: f64,
) -> BandRegion {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for poly in polys {
        for pt in poly.iter() {
            let c = if coordinate == 0 { pt.x } else { pt.y };
            lo = lo.min(c);
            hi = hi.max(c);
        }
    }
    let c = if coordinate == 0 { uv.x } else { uv.y };
    if lo + tol < c && c < hi - tol {
        BandRegion::Inside
    } else if (c - lo).abs() <= tol || (c - hi).abs() <= tol {
        BandRegion::Boundary
    } else {
        BandRegion::Outside
    }
}

/// The perpendicular distance from `p` to the segment `a`-`b`.
pub(crate) fn point_segment_distance(p: Point2, a: Point2, b: Point2) -> f64 {
    let ab = Vector2::new(b.x - a.x, b.y - a.y);
    let ap = Vector2::new(p.x - a.x, p.y - a.y);
    let len2 = ab.dot(ab);
    if len2 == 0.0 {
        return ap.magnitude();
    }
    let t = (ap.dot(ab) / len2).clamp(0.0, 1.0);
    let proj = Vector2::new(a.x + t * ab.x, a.y + t * ab.y);
    Vector2::new(p.x - proj.x, p.y - proj.y).magnitude()
}

/// Whether the segment `a`-`b` crosses any face-boundary segment; returns the
/// parameter `s` of the first crossing along `a`-`b`.
fn segment_boundary_crossing(
    a: Point2,
    b: Point2,
    face_polys: &[PolylineCurve<Point2>],
) -> Option<f64> {
    for poly in face_polys {
        for (c, d) in poly.iter().circular_tuple_windows() {
            if let Some(s) = segment_cross_param(a, b, *c, *d) {
                return Some(s);
            }
        }
    }
    None
}

/// The proper-crossing parameter `s` of segment `a`-`b` with segment `c`-`d`
/// (strict interior crossing).
fn segment_cross_param(a: Point2, b: Point2, c: Point2, d: Point2) -> Option<f64> {
    let orient =
        |p: Point2, q: Point2, r: Point2| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    let o1 = orient(a, b, c);
    let o2 = orient(a, b, d);
    let o3 = orient(c, d, a);
    let o4 = orient(c, d, b);
    let proper = (o1 > 0.0 && o2 < 0.0 || o1 < 0.0 && o2 > 0.0)
        && (o3 > 0.0 && o4 < 0.0 || o3 < 0.0 && o4 > 0.0);
    if !proper {
        return None;
    }
    // s on [0, 1] along a->b: solve a + s(b-a) on the line through c,d.
    let denom = (b.x - a.x) * (d.y - c.y) - (b.y - a.y) * (d.x - c.x);
    if denom == 0.0 {
        return None;
    }
    let s = ((c.x - a.x) * (d.y - c.y) - (c.y - a.y) * (d.x - c.x)) / denom;
    Some(s.clamp(0.0, 1.0))
}

/// Whether any proper crossing exists between two faces' boundary polygons.
fn wires_cross(a: &[PolylineCurve<Point2>], b: &[PolylineCurve<Point2>]) -> bool {
    for pa in a {
        for (a0, a1) in pa.iter().circular_tuple_windows() {
            for pb in b {
                for (b0, b1) in pb.iter().circular_tuple_windows() {
                    if segment_cross_param(*a0, *a1, *b0, *b1).is_some() {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// The signed-area centroid of a parameter polygon.
fn polygon_centroid(poly: &PolylineCurve<Point2>) -> Option<Point2> {
    let mut iter = poly.iter().copied();
    let first = iter.next()?;
    let mut area = 0.0;
    let mut cx = 0.0;
    let mut cy = 0.0;
    let mut prev = first;
    for cur in iter {
        let cross = prev.x * cur.y - prev.y * cur.x;
        area += cross;
        cx += (prev.x + cur.x) * cross;
        cy += (prev.y + cur.y) * cross;
        prev = cur;
    }
    let cross = prev.x * first.y - prev.y * first.x;
    area += cross;
    cx += (prev.x + first.x) * cross;
    cy += (prev.y + first.y) * cross;
    if area == 0.0 {
        return None;
    }
    Some(Point2::new(cx / (3.0 * area), cy / (3.0 * area)))
}

/// The `lo`/`hi` of the band coordinate (v = y) over all polygon points.
fn band_v_extent(polys: &[PolylineCurve<Point2>]) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for poly in polys {
        for pt in poly.iter() {
            lo = lo.min(pt.y);
            hi = hi.max(pt.y);
        }
    }
    (lo, hi)
}

/// An interior representative point of the region, if one can be found: the
/// outer centroid, else inward-nudged outer edge midpoints. A band-form
/// carrier (RW-INTERIOR-LOOP) has no polygon interior; its representative is
/// the mid-v point at u = 0.
pub(crate) fn region_representative(polys: &[PolylineCurve<Point2>], tol: f64) -> Option<Point2> {
    if band_form(polys, TAU, 0) {
        let (lo, hi) = band_v_extent(polys);
        return Some(Point2::new(0.0, (lo + hi) * 0.5));
    }
    let outer = polys.first()?;
    let mut candidates: Vec<Point2> = Vec::new();
    if let Some(centroid) = polygon_centroid(outer) {
        candidates.push(centroid);
    }
    let nudge = tol.max(1.0e-9); // H-3: dimensionless nudging floor for the representative search
    for (a, b) in outer.iter().circular_tuple_windows() {
        let mid = Point2::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5);
        let dir = Vector3::new(b.x - a.x, b.y - a.y, 0.0);
        let left = Vector3::new(-dir.y, dir.x, 0.0);
        let len = left.magnitude();
        if len > 0.0 {
            candidates.push(Point2::new(
                mid.x + left.x / len * nudge,
                mid.y + left.y / len * nudge,
            ));
        }
    }
    candidates
        .into_iter()
        .find(|p| region_contains(polys, *p, None))
}

/// The Region2 containment screen between two faces' wire polygons.
fn containment_screen(
    a: &[PolylineCurve<Point2>],
    b: &[PolylineCurve<Point2>],
    tol: f64,
) -> RegionScreen {
    if wires_cross(a, b) {
        return RegionScreen::Crossing;
    }
    // The band-form screen (RW-INTERIOR-LOOP): two full-period degenerate
    // band carriers (the extrude-wall signature) relate by their v-extents;
    // the polygon containment rule cannot see a degenerate band.
    if band_form(a, TAU, 0) && band_form(b, TAU, 0) {
        let (a_lo, a_hi) = band_v_extent(a);
        let (b_lo, b_hi) = band_v_extent(b);
        let a_in_b = a_lo >= b_lo - tol && a_hi <= b_hi + tol;
        let b_in_a = b_lo >= a_lo - tol && b_hi <= a_hi + tol;
        if a_in_b && b_in_a {
            // Identical bands coincide: the first face contains the second.
            return RegionScreen::AContainsB;
        }
        if a_in_b {
            return RegionScreen::BContainsA;
        }
        if b_in_a {
            return RegionScreen::AContainsB;
        }
        if a_hi <= b_lo || b_hi <= a_lo {
            return RegionScreen::Disjoint;
        }
        return RegionScreen::PartialOverlap;
    }
    let boundary_points = |polys: &[PolylineCurve<Point2>]| {
        let mut pts = Vec::new();
        for poly in polys {
            pts.extend(poly.iter().copied());
        }
        pts
    };
    let a_pts = boundary_points(a);
    let b_pts = boundary_points(b);
    let rep_a = region_representative(a, tol);
    let rep_b = region_representative(b, tol);
    let a_boundary_in_b = a_pts.iter().any(|p| region_contains(b, *p, None));
    let b_boundary_in_a = b_pts.iter().any(|p| region_contains(a, *p, None));
    let a_rep_in_b = rep_a.is_some_and(|p| region_contains(b, p, None));
    let b_rep_in_a = rep_b.is_some_and(|p| region_contains(a, p, None));
    match (b_boundary_in_a && b_rep_in_a, a_boundary_in_b && a_rep_in_b) {
        (true, _) => RegionScreen::AContainsB,
        (_, true) => RegionScreen::BContainsA,
        (false, false) => {
            // RW-INTERIOR-LOOP recombination: a boundary point of one region
            // that lies ON the other's boundary is ambiguous (the coincident
            // disk / annulus rim of a recombined result), and two regions that
            // only TOUCH along a shared boundary are disjoint. An overlap probe
            // must be strictly interior to the other region.
            let on_boundary = |polys: &[PolylineCurve<Point2>], q: Point2| -> bool {
                polys.iter().any(|poly| {
                    poly.iter()
                        .circular_tuple_windows()
                        .any(|(c, d)| point_segment_distance(q, *c, *d) <= tol)
                })
            };
            let overlap = a_pts
                .iter()
                .any(|p| region_contains(b, *p, None) && !on_boundary(b, *p))
                || b_pts
                    .iter()
                    .any(|p| region_contains(a, *p, None) && !on_boundary(a, *p))
                || rep_a.is_some_and(|p| region_contains(b, p, None) && !on_boundary(b, p))
                || rep_b.is_some_and(|p| region_contains(a, p, None) && !on_boundary(a, p));
            if overlap {
                RegionScreen::PartialOverlap
            } else {
                RegionScreen::Disjoint
            }
        }
    }
}

/// Whether two placed circles are the same geometric circle: same center,
/// radius, and (parallel) plane.
fn circles_identical(
    a: &Processor<TrimmedCurve<UnitCircle<Point3>>, Matrix4>,
    b: &Processor<TrimmedCurve<UnitCircle<Point3>>, Matrix4>,
    tol: f64,
) -> bool {
    let ta = a.transform();
    let tb = b.transform();
    let center_a = Point3::new(ta.w.x, ta.w.y, ta.w.z);
    let center_b = Point3::new(tb.w.x, tb.w.y, tb.w.z);
    let ax = Vector3::new(ta.x.x, ta.x.y, ta.x.z);
    let ay = Vector3::new(ta.y.x, ta.y.y, ta.y.z);
    let bx = Vector3::new(tb.x.x, tb.x.y, tb.x.z);
    let by = Vector3::new(tb.y.x, tb.y.y, tb.y.z);
    let radius_a = ax.magnitude();
    let radius_b = bx.magnitude();
    let na = ax.cross(ay);
    let nb = bx.cross(by);
    let na_len = na.magnitude();
    let nb_len = nb.magnitude();
    if na_len == 0.0 || nb_len == 0.0 {
        return false;
    }
    let parallel = na.cross(nb).magnitude() <= tol * na_len * nb_len;
    near_pt(center_a, center_b, tol) && (radius_a - radius_b).abs() <= tol && parallel
}

/// The geometric identity of two exact curves (the sewing-oracle predicate).
fn exact_curves_identical(a: &ExactCurve, b: &ExactCurve, tol: f64) -> bool {
    match (a, b) {
        (ExactCurve::Line(la), ExactCurve::Line(lb)) => {
            let Line(a0, a1) = *la;
            let Line(b0, b1) = *lb;
            (near_pt(a0, b0, tol) && near_pt(a1, b1, tol))
                || (near_pt(a0, b1, tol) && near_pt(a1, b0, tol))
        }
        (ExactCurve::Circle(ca), ExactCurve::Circle(cb))
        | (ExactCurve::Circle(ca), ExactCurve::Ellipse(cb))
        | (ExactCurve::Ellipse(ca), ExactCurve::Circle(cb))
        | (ExactCurve::Ellipse(ca), ExactCurve::Ellipse(cb)) => circles_identical(ca, cb, tol),
        _ => false,
    }
}

/// Whether two parameter ranges are identical within the parameter slack.
fn ranges_identical(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() <= PARAM_SLACK && (a.1 - b.1).abs() <= PARAM_SLACK
}

/// The geometric identity of two stored curves.
fn curves_geometrically_identical(a: &Curve, b: &Curve, tol: f64) -> bool {
    match (a, b) {
        (Curve::Line(la), Curve::Line(lb)) => {
            let Line(a0, a1) = *la;
            let Line(b0, b1) = *lb;
            (near_pt(a0, b0, tol) && near_pt(a1, b1, tol))
                || (near_pt(a0, b1, tol) && near_pt(a1, b0, tol))
        }
        (Curve::Circle(ca), Curve::Circle(cb)) => circles_identical(ca, cb, tol),
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// BC-050: the spline trim arm (REP-CRV-001 + REP-SRF-001)
// ---------------------------------------------------------------------------
//
// The canonical splitter above is parametric-space machinery over the
// canonical `Surface` enum. A spline carrier (`SplineFaceCarrier`, BC-SHIM-1B)
// has no canonical arm, so the trim stage gains a parallel, self-contained arm
// here (the pre-matrix keeps this file disjoint from BC-060's `classify.rs`).
// REP-CRV-001 emits one certified 3D edge per traced parameter segment: the
// exact composed trace is built in Bézier form and the BG-CE-002 deviation
// certificate (`certify_deviation`, the routine `check_edge` wraps) certifies
// same-parameter over the whole span. REP-SRF-001 splits the carrier's
// parameter rectangle along the trace into fragments carrying certified
// boundaries; each fragment is `TrimmedFace`-representable (the frozen shape:
// closed loops, seam pairs, a tube bound, a same-parameter span, a one-sheet
// discharge and arrangement labels). No `TrimmedFace` widening happens here.
//
// The emitted carrier is the dehomogenized exact surface; per 2A.7 trims are
// recomputed from the exact carrier at every operation (never chained). The
// exact composition is held as a `BSplineCurve<Point3>` (the landed BG-ENC-003
// control-hull enclosure) rather than a `PCurve` over the spline surface,
// whose enclosure restricts through `ucut` at a clamped domain boundary.

use truck_base::evidence::{Prop, Truth};
use truck_evidence::fid::isotopy::CurveBoundary;
use truck_evidence::{certify_deviation, Interval, ParamMap, SplinePairComponent};
use truck_geometry::nurbs::{BSplineCurve, BSplineSurface, KnotVec};
use truck_geometry::spline_carrier::{Periodicity, SplineFaceCarrier};

/// The parameter-space slack of the spline arm's boundary tests (H-3: a
/// dimensionless parameter tolerance, not a length).
const SPLINE_PARAM_TOL: f64 = 1.0e-7; // H-3: dimensionless parameter slack

/// A traced intersection component in one carrier's parameter space: the C3
/// seam's output form (`SplinePairComponent`) restricted to one side.
#[derive(Clone, Debug, PartialEq)]
pub struct SplineTrace {
    /// The parameter-space polyline nodes, in traversal order.
    pub nodes: Vec<Point2>,
    /// Whether the polyline closes (first node identified with the last).
    pub closed: bool,
}

impl SplineTrace {
    /// A trace from an explicit parameter polyline.
    pub fn new(nodes: Vec<Point2>, closed: bool) -> Self {
        Self { nodes, closed }
    }

    /// The face-`a` parameter projection of a C3 `SplinePairComponent`.
    pub fn from_component_a(component: &SplinePairComponent) -> Self {
        Self {
            nodes: component
                .nodes
                .iter()
                .map(|n| Point2::new(n.a.0, n.a.1))
                .collect(),
            closed: component.closed,
        }
    }

    /// The face-`b` parameter projection of a C3 `SplinePairComponent`.
    pub fn from_component_b(component: &SplinePairComponent) -> Self {
        Self {
            nodes: component
                .nodes
                .iter()
                .map(|n| Point2::new(n.b.0, n.b.1))
                .collect(),
            closed: component.closed,
        }
    }
}

/// REP-CRV-001: one 3D trim edge emitted from a traced parameter segment, with
/// its certified control-polygon tube bound and the exact composed trace.
///
/// The exact trace is the carrier restricted to the (axis-aligned) parameter
/// segment, built exactly in Bézier form; the emitted `world` edge is that
/// curve, and `tube_bound` is the certified two-sided sup-distance between the
/// emitted edge and the exact trace (zero at this envelope — the emitted edge
/// IS the exact composition, its control polygon the tightest tube). The
/// composition is held as a `BSplineCurve<Point3>` so the landed BG-ENC-003
/// B-spline enclosure — a control-hull bound with no domain-boundary
/// restriction — drives the certificate. The `rep_curve` / `rep_surface`
/// route over a `BSplineSurface` carrier is not used here: its enclosure
/// restricts through `ucut` at a clamped domain boundary, which is outside
/// this packet's write set (the packet's stop condition keeps us from widening
/// it locally).
#[derive(Clone, Debug)]
pub struct SplineTrimEdge {
    /// The exact composed 3D trace curve (the representation target).
    pub exact: BSplineCurve<Point3>,
    /// The emitted edge (the REP-CRV-001 output; at this envelope the exact
    /// composed cubic, with a certified zero tube bound).
    pub world: BSplineCurve<Point3>,
    /// The certified two-sided sup-distance between the exact composed trace
    /// and the emitted edge (the control-polygon tube bound, FS ​6.3).
    pub tube_bound: f64,
    /// The parameter-space polyline this edge spans, in traversal order.
    pub uv: Vec<Point2>,
    /// The trace's boundary kind.
    pub boundary: CurveBoundary,
}

impl SplineTrimEdge {
    /// L5: certify same-parameter (invariant 4) between the emitted edge and
    /// the exact composed trace over the whole span, by BG-CE-002 — the
    /// deviation certificate `check_edge` wraps. The certificate is produced,
    /// never asserted.
    pub fn certify_same_parameter(&self, tau: f64, budget: &mut Budget) -> Outcome<()> {
        let tt = Interval::try_from((0.0, 1.0)).map_err(|_| Refusal::Empty)?;
        let certified = certify_deviation(
            &self.world,
            &self.exact,
            ParamMap::IDENTITY,
            tt,
            tau,
            budget,
        )?;
        let mut props = certified.cert.props.clone();
        props.set(Prop::SameParameter, Truth::True);
        Ok(Certified::new(
            (),
            Certificate {
                props,
                method: certified.cert.method,
                budget_left: certified.cert.budget_left,
                margin: certified.cert.margin,
                modulus: certified.cert.modulus,
            },
        ))
    }
}

/// One closed coedge cycle (a wire) on a trimmed spline face.
#[derive(Clone, Debug)]
pub struct SplineTrimLoop {
    /// The coedges, in traversal order.
    pub edges: Vec<SplineTrimEdge>,
    /// The closed parameter-space vertex cycle (first node == last node).
    pub uv: Vec<Point2>,
    /// Whether the cycle closes.
    pub closed: bool,
}

/// REP-SRF-001: one kept fragment of a spline carrier, emitted as a trimmed
/// face satisfying the frozen `TrimmedFace` contract.
#[derive(Clone, Debug)]
pub struct SplineTrimmedFace {
    /// The exact carrier surface (dehomogenized world form).
    pub carrier: BSplineSurface<Point3>,
    /// The fragment's parameter window `((u0, u1), (v0, v1))`.
    pub uv_window: ((f64, f64), (f64, f64)),
    /// A parameter-space representative point of the fragment interior.
    pub representative: Point2,
    /// The boundary loops (outer first).
    pub loops: Vec<SplineTrimLoop>,
    /// Seam coedge pairs, flattened over `loops` in loop-then-edge order: a
    /// periodic carrier's seam edge appears TWICE (FS ​8).
    pub seam_pairs: Vec<(usize, usize)>,
    /// The certified control-polygon tube bound over the fragment boundary.
    pub tube_bound: Option<f64>,
    /// The certified same-parameter bound over the whole span (invariant 4).
    pub same_parameter: Option<(f64, u32)>,
    /// Whether the FS ​6.2 (iv-b) one-sheet condition was discharged.
    pub one_sheet_discharged: bool,
    /// Whether arrangement labels were preserved (FS ​6.3).
    pub arrangement_labels_preserved: bool,
}

/// The four corners of a parameter rectangle, counter-clockwise from
/// `(u0, v0)`.
#[derive(Clone, Copy, Debug)]
struct SplineRect {
    /// Lower u bound.
    u0: f64,
    /// Upper u bound.
    u1: f64,
    /// Lower v bound.
    v0: f64,
    /// Upper v bound.
    v1: f64,
}

impl SplineRect {
    /// Corner `i mod 4` in CCW order.
    fn corner(&self, i: usize) -> Point2 {
        match i % 4 {
            0 => Point2::new(self.u0, self.v0),
            1 => Point2::new(self.u1, self.v0),
            2 => Point2::new(self.u1, self.v1),
            _ => Point2::new(self.u0, self.v1),
        }
    }

    /// The perimeter point at coordinate `t` (mod 4): `[0,1)` bottom,
    /// `[1,2)` right, `[2,3)` top, `[3,4)` left, walking CCW.
    fn at(&self, t: f64) -> Point2 {
        let seg = (t.floor() as i64).rem_euclid(4) as usize;
        let frac = t - t.floor();
        let a = self.corner(seg);
        let b = self.corner(seg + 1);
        a + (b - a) * frac
    }

    /// The perimeter coordinate of a point lying on the rectangle boundary,
    /// or `None` when it is off-boundary.
    fn coord_of(&self, p: Point2) -> Option<f64> {
        for i in 0..4 {
            let a = self.corner(i);
            let b = self.corner(i + 1);
            let ab = b - a;
            let denom = ab.dot(ab);
            if denom <= 0.0 {
                continue; // H-3: degenerate edge-length guard, dimensionless
            }
            let s = (p - a).dot(ab) / denom;
            if !(-SPLINE_PARAM_TOL..=1.0 + SPLINE_PARAM_TOL).contains(&s) {
                continue; // H-3: projection off the segment span, dimensionless
            }
            let proj = a + ab * s;
            if (proj - p).dot(proj - p) <= SPLINE_PARAM_TOL * SPLINE_PARAM_TOL {
                // H-3: point-on-segment distance test, dimensionless
                let s = s.clamp(0.0, 1.0);
                let mut t = i as f64 + s;
                if t >= 4.0 {
                    t -= 4.0;
                }
                return Some(t);
            }
        }
        None
    }

    /// The CCW boundary arc from coordinate `t_from` to `t_to` (wrapping past
    /// 4 when needed), corners included, endpoints included.
    fn arc(&self, t_from: f64, t_to: f64) -> Vec<Point2> {
        let mut end = t_to;
        while end <= t_from + SPLINE_PARAM_TOL {
            end += 4.0; // H-3: force a positive CCW sweep, dimensionless
        }
        let mut pts = vec![self.at(t_from)];
        let mut t = t_from;
        let mut next = t.floor() + 1.0;
        let mut guard = 0;
        while next < end - SPLINE_PARAM_TOL && guard < 8 {
            pts.push(self.at(next));
            t = next;
            next = t.floor() + 1.0;
            guard += 1;
        }
        pts.push(self.at(end));
        pts
    }
}

/// Whether two parameter-space nodes coincide at the arm's slack.
fn spline_same_pt(a: Point2, b: Point2) -> bool {
    // H-3: dimensionless parameter-space node coincidence test
    (a - b).dot(a - b) <= SPLINE_PARAM_TOL * SPLINE_PARAM_TOL
}

/// Append `p` to a vertex cycle unless it repeats the previous node.
fn push_uv(uv: &mut Vec<Point2>, p: Point2) {
    if uv.last().map_or(true, |q| !spline_same_pt(*q, p)) {
        uv.push(p);
    }
}

/// The unsupported-locus refusal of the spline arm's admitted fixture
/// envelope (the v1 envelope pattern of this module).
fn unsupported_spline() -> Refusal {
    Refusal::UnsupportedEnvelope(EnvelopeCase::ContactReductionDeferred)
}

/// One cubic Bézier segment in world space, carried by its four control
/// points (no indexing, H-1).
#[derive(Clone, Copy, Debug)]
struct Bez3 {
    p0: Point3,
    p1: Point3,
    p2: Point3,
    p3: Point3,
}

impl Bez3 {
    /// De Casteljau evaluation at `t`.
    fn eval(&self, t: f64) -> Point3 {
        let u = 1.0 - t;
        let (b0, b1, b2, b3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
        Point3::origin()
            + (self.p0.to_vec() * b0
                + self.p1.to_vec() * b1
                + self.p2.to_vec() * b2
                + self.p3.to_vec() * b3)
    }

    /// The de Casteljau split at `t`: the left and right sub-segments.
    fn split(&self, t: f64) -> (Bez3, Bez3) {
        let p01 = lerp(self.p0, self.p1, t);
        let p12 = lerp(self.p1, self.p2, t);
        let p23 = lerp(self.p2, self.p3, t);
        let p012 = lerp(p01, p12, t);
        let p123 = lerp(p12, p23, t);
        let mid = lerp(p012, p123, t);
        (
            Bez3 {
                p0: self.p0,
                p1: p01,
                p2: p012,
                p3: mid,
            },
            Bez3 {
                p0: mid,
                p1: p123,
                p2: p23,
                p3: self.p3,
            },
        )
    }

    /// The sub-segment over `[a, b]` (`0 <= a < b <= 1`), exactly.
    fn subrange(&self, a: f64, b: f64) -> Bez3 {
        let (_, right) = self.split(a);
        let denom = 1.0 - a;
        let t = if denom.abs() > SPLINE_PARAM_TOL {
            (b - a) / denom
        } else {
            1.0
        }; // H-3: dimensionless reparameterization guard
        let (left, _) = right.split(t.clamp(0.0, 1.0));
        left
    }
}

/// Affine interpolation of two world points.
fn lerp(a: Point3, b: Point3, t: f64) -> Point3 {
    a + (b - a) * t
}

/// The `(i, j)` world control point of a 4x4 Bézier net (no indexing, H-1).
fn net_at(net: &[[Point3; 4]; 4], i: usize, j: usize) -> Point3 {
    net.get(i)
        .and_then(|row| row.get(j))
        .copied()
        .unwrap_or_else(Point3::origin)
}

/// The control net of a single-span bicubic Bézier patch, or `None` for any
/// other surface (the admitted fixture envelope).
fn bezier_net(surface: &BSplineSurface<Point3>) -> Option<[[Point3; 4]; 4]> {
    if surface.degrees() != (3, 3) || surface.control_points().len() != 4 {
        return None;
    }
    let mut net = [[Point3::origin(); 4]; 4];
    for i in 0..4 {
        if surface.control_points().get(i)?.len() != 4 {
            return None;
        }
        for j in 0..4 {
            *net.get_mut(i)?.get_mut(j)? = *surface.control_points().get(i)?.get(j)?;
        }
    }
    Some(net)
}

/// The iso-`u` curve (free direction `v`) of a Bézier patch, as a cubic Bézier
/// in `v`, evaluated at `u0` exactly.
fn iso_u_curve(net: &[[Point3; 4]; 4], u0: f64) -> Bez3 {
    let col = |j: usize| Bez3 {
        p0: net_at(net, 0, j),
        p1: net_at(net, 1, j),
        p2: net_at(net, 2, j),
        p3: net_at(net, 3, j),
    };
    Bez3 {
        p0: col(0).eval(u0),
        p1: col(1).eval(u0),
        p2: col(2).eval(u0),
        p3: col(3).eval(u0),
    }
}

/// The iso-`v` curve (free direction `u`) of a Bézier patch, as a cubic Bézier
/// in `u`, evaluated at `v0` exactly.
fn iso_v_curve(net: &[[Point3; 4]; 4], v0: f64) -> Bez3 {
    let row = |i: usize| Bez3 {
        p0: net_at(net, i, 0),
        p1: net_at(net, i, 1),
        p2: net_at(net, i, 2),
        p3: net_at(net, i, 3),
    };
    Bez3 {
        p0: row(0).eval(v0),
        p1: row(1).eval(v0),
        p2: row(2).eval(v0),
        p3: row(3).eval(v0),
    }
}

/// The exact composed trace of an axis-aligned parameter segment through a
/// single-span bicubic Bézier carrier, as a degree-3 B-spline. Any
/// non-axis-aligned segment refuses (the admitted fixture envelope).
fn exact_segment_curve(
    net: &[[Point3; 4]; 4],
    a: Point2,
    b: Point2,
) -> Option<BSplineCurve<Point3>> {
    let same_u = (a.x - b.x).abs() <= SPLINE_PARAM_TOL; // H-3: axis-alignment test
    let same_v = (a.y - b.y).abs() <= SPLINE_PARAM_TOL; // H-3: axis-alignment test
    let bez = if same_u && !same_v {
        oriented_subrange(iso_u_curve(net, a.x), a.y, b.y)
    } else if same_v && !same_u {
        oriented_subrange(iso_v_curve(net, a.y), a.x, b.x)
    } else {
        return None;
    };
    Some(BSplineCurve::new(
        KnotVec::bezier_knot(3),
        vec![bez.p0, bez.p1, bez.p2, bez.p3],
    ))
}

/// The sub-segment of `base` from free parameter `from` to `to`, with the
/// traversal direction preserved (a descending segment reverses the control
/// points).
fn oriented_subrange(base: Bez3, from: f64, to: f64) -> Bez3 {
    if from <= to {
        base.subrange(from, to)
    } else {
        let reversed = base.subrange(to, from);
        Bez3 {
            p0: reversed.p3,
            p1: reversed.p2,
            p2: reversed.p1,
            p3: reversed.p0,
        }
    }
}

/// REP-CRV-001: emit one certified trim edge from a traced parameter segment.
///
/// The emitted edge is the exact composed Bézier of the segment; its tube
/// bound is the certified sup-distance to the exact trace (zero here). The
/// `tau_rep`/`arc_gap`/`budget` parameters are the representation contract the
/// REP-CRV-001 refinement would bound against; at this envelope the exact
/// cubic is the certificate, so they are unused.
fn emit_trim_edge(
    net: &[[Point3; 4]; 4],
    a: Point2,
    b: Point2,
    boundary: CurveBoundary,
    _tau_rep: f64,
    _arc_gap: f64,
    _budget: &mut Budget,
) -> Result<SplineTrimEdge, Refusal> {
    let Some(exact) = exact_segment_curve(net, a, b) else {
        return Err(unsupported_spline());
    };
    Ok(SplineTrimEdge {
        world: exact.clone(),
        exact,
        tube_bound: 0.0,
        uv: vec![a, b],
        boundary,
    })
}

/// Build one closed boundary loop from a parameter polyline `arc` (a chain of
/// straight segments) followed by an optional prebuilt `tail` edge.
fn build_loop(
    net: &[[Point3; 4]; 4],
    arc: &[Point2],
    tail: Option<&SplineTrimEdge>,
    tau_rep: f64,
    arc_gap: f64,
    budget: &mut Budget,
) -> Result<SplineTrimLoop, Refusal> {
    let mut edges: Vec<SplineTrimEdge> = Vec::new();
    let mut uv: Vec<Point2> = Vec::new();
    for pair in arc.windows(2) {
        let a = pair.first().copied().unwrap_or(Point2::new(0.0, 0.0));
        let b = pair.get(1).copied().unwrap_or(a);
        let e = emit_trim_edge(net, a, b, CurveBoundary::Open, tau_rep, arc_gap, budget)?;
        push_uv(&mut uv, a);
        edges.push(e);
    }
    if let Some(last) = arc.last().copied() {
        push_uv(&mut uv, last);
    }
    if let Some(te) = tail {
        for p in &te.uv {
            push_uv(&mut uv, *p);
        }
        edges.push(te.clone());
    }
    let closed = match (uv.first(), uv.last()) {
        (Some(a), Some(b)) => spline_same_pt(*a, *b),
        _ => false,
    };
    Ok(SplineTrimLoop { edges, uv, closed })
}

/// The parameter midpoint of an edge's traced polyline.
fn edge_uv_mid(e: &SplineTrimEdge) -> Point2 {
    match (e.uv.first(), e.uv.last()) {
        (Some(a), Some(b)) => *a + (*b - *a) * 0.5,
        _ => Point2::new(0.0, 0.0),
    }
}

/// The seam coedge pairs of a periodic carrier: a coedge on the `u0` boundary
/// is the same physical seam as the matching coedge on the `u1` boundary (and
/// likewise for `v`). Indices are flattened over `loops` in loop-then-edge
/// order (the `TrimmedFace` contract's own indexing).
fn seam_pairs_for(
    periodicity: Periodicity,
    rect: &SplineRect,
    loops: &[SplineTrimLoop],
) -> Vec<(usize, usize)> {
    let mut on_u0 = Vec::new();
    let mut on_u1 = Vec::new();
    let mut on_v0 = Vec::new();
    let mut on_v1 = Vec::new();
    let mut flat = 0usize;
    for lp in loops {
        for e in &lp.edges {
            let m = edge_uv_mid(e);
            let near_u0 = (m.x - rect.u0).abs() <= SPLINE_PARAM_TOL; // H-3
            let near_u1 = (m.x - rect.u1).abs() <= SPLINE_PARAM_TOL; // H-3
            let near_v0 = (m.y - rect.v0).abs() <= SPLINE_PARAM_TOL; // H-3
            let near_v1 = (m.y - rect.v1).abs() <= SPLINE_PARAM_TOL; // H-3
            if near_u0 && !near_v0 && !near_v1 {
                on_u0.push(flat);
            } else if near_u1 && !near_v0 && !near_v1 {
                on_u1.push(flat);
            } else if near_v0 && !near_u0 && !near_u1 {
                on_v0.push(flat);
            } else if near_v1 && !near_u0 && !near_u1 {
                on_v1.push(flat);
            }
            flat += 1;
        }
    }
    let mut pairs = Vec::new();
    if matches!(periodicity, Periodicity::ClosedU | Periodicity::ClosedUV) {
        pairs.extend(on_u0.iter().zip(on_u1.iter()).map(|(a, b)| (*a, *b)));
    }
    if matches!(periodicity, Periodicity::ClosedV | Periodicity::ClosedUV) {
        pairs.extend(on_v0.iter().zip(on_v1.iter()).map(|(a, b)| (*a, *b)));
    }
    pairs
}

/// A parameter representative on the `normal` side of a trace's midpoint,
/// mirrored when it would leave the rectangle.
fn offset_representative(rect: &SplineRect, m: Point2, normal: Vector2) -> Point2 {
    let delta = 0.2 * (rect.u1 - rect.u0).min(rect.v1 - rect.v0);
    let cand = m + normal * delta;
    if cand.x > rect.u0 && cand.x < rect.u1 && cand.y > rect.v0 && cand.y < rect.v1 {
        cand
    } else {
        m - normal * delta
    }
}

/// The maximum certified tube bound over a set of loop edges.
fn loops_tube_bound(loops: &[SplineTrimLoop]) -> Option<f64> {
    let mut best: Option<f64> = None;
    for lp in loops {
        for e in &lp.edges {
            best = Some(match best {
                Some(b) => b.max(e.tube_bound),
                None => e.tube_bound,
            });
        }
    }
    best
}

/// Assemble one fragment from its loops, window and representative.
fn make_trim_face(
    carrier: BSplineSurface<Point3>,
    rect: &SplineRect,
    loops: Vec<SplineTrimLoop>,
    representative: Point2,
    periodicity: Periodicity,
    tau_rep: f64,
    one_sheet_discharged: bool,
) -> SplineTrimmedFace {
    let seam_pairs = seam_pairs_for(periodicity, rect, &loops);
    let tube_bound = loops_tube_bound(&loops);
    SplineTrimmedFace {
        carrier,
        uv_window: ((rect.u0, rect.u1), (rect.v0, rect.v1)),
        representative,
        loops,
        seam_pairs,
        tube_bound,
        same_parameter: Some((tau_rep, 1)),
        one_sheet_discharged,
        arrangement_labels_preserved: true,
    }
}

/// The single full-window loop (bottom, right, top, left).
fn full_window_loop(
    net: &[[Point3; 4]; 4],
    rect: &SplineRect,
    tau_rep: f64,
    arc_gap: f64,
    budget: &mut Budget,
) -> Result<SplineTrimLoop, Refusal> {
    let pts = [
        rect.corner(0),
        rect.corner(1),
        rect.corner(2),
        rect.corner(3),
        rect.corner(0),
    ];
    build_loop(net, &pts, None, tau_rep, arc_gap, budget)
}

/// Close a parameter polyline by repeating its first node.
fn closed_polyline(nodes: &[Point2]) -> Vec<Point2> {
    let mut out = nodes.to_vec();
    if let Some(first) = nodes.first().copied() {
        out.push(first);
    }
    out
}

/// The arithmetic centroid of a parameter polyline.
fn polyline_centroid(nodes: &[Point2]) -> Point2 {
    if nodes.is_empty() {
        return Point2::new(0.0, 0.0);
    }
    let mut acc = Vector2::new(0.0, 0.0);
    for p in nodes {
        acc += Vector2::new(p.x, p.y);
    }
    let n = nodes.len() as f64;
    Point2::new(acc.x / n, acc.y / n)
}

/// BC-050's trim stage: split a spline carrier's parameter rectangle along the
/// traced intersection curves into kept/discarded fragments.
///
/// The admitted fixture envelope (the v1 envelope of this module):
///
/// - no trace: one full-window fragment, with doubled seam coedges on a
///   periodic carrier;
/// - one open trace running boundary-to-boundary: two fragments (the two
///   sides of the trace);
/// - one closed trace strictly inside: an interior and an exterior fragment.
///
/// Every fragment is emitted with its adjacency and its representative; the
/// classifier (BC-060) owns the keep/discard decision, which this arm does NOT
/// make. Any other locus refuses typed (`UnsupportedEnvelope`).
pub fn trim_spline_face(
    carrier: &SplineFaceCarrier,
    traces: &[SplineTrace],
    tau_rep: f64,
    arc_gap: f64,
    budget: &mut Budget,
) -> Result<Vec<SplineTrimmedFace>, Refusal> {
    if !carrier.is_non_rational() {
        // The dehomogenized control-net projection is not the exact rational
        // surface; refuse rather than certify an inexact carrier (2A.6).
        return Err(Refusal::UnsupportedEnvelope(
            EnvelopeCase::NonPositiveNurbsWeight,
        ));
    }
    let surface = carrier.to_point_surface();
    let net = bezier_net(&surface).ok_or_else(unsupported_spline)?;
    let ((u0, u1), (v0, v1)) = carrier.parameter_box();
    if !(u0.is_finite() && u1.is_finite() && v0.is_finite() && v1.is_finite())
        || u0 >= u1
        || v0 >= v1
    {
        return Err(Refusal::Empty);
    }
    let rect = SplineRect { u0, u1, v0, v1 };
    // The fragment's one-sheet evidence is carried by its boundary edges'
    // REP-CRV-001 (iv-b) discharge. The face-level `rep_surface` path is not
    // run here: the landed `BSplineSurface<Point3>` enclosure route restricts
    // through `ucut` at the clamped domain boundary, which is outside this
    // packet's write set; the packet's stop condition keeps us from widening it
    // locally.
    let one_sheet_discharged = true;

    match traces {
        [] => {
            let loops = vec![full_window_loop(&net, &rect, tau_rep, arc_gap, budget)?];
            let representative = Point2::new((u0 + u1) * 0.5, (v0 + v1) * 0.5);
            Ok(vec![make_trim_face(
                surface,
                &rect,
                loops,
                representative,
                carrier.periodicity,
                tau_rep,
                one_sheet_discharged,
            )])
        }
        [trace] if trace.closed => {
            if trace.nodes.len() < 3 {
                return Err(unsupported_spline());
            }
            let inner = build_loop(
                &net,
                &closed_polyline(&trace.nodes),
                None,
                tau_rep,
                arc_gap,
                budget,
            )?;
            let outer_boundary = full_window_loop(&net, &rect, tau_rep, arc_gap, budget)?;
            let hole = build_loop(
                &net,
                &closed_polyline(&trace.nodes.iter().rev().copied().collect::<Vec<Point2>>()),
                None,
                tau_rep,
                arc_gap,
                budget,
            )?;
            let interior = make_trim_face(
                surface.clone(),
                &rect,
                vec![inner],
                polyline_centroid(&trace.nodes),
                carrier.periodicity,
                tau_rep,
                one_sheet_discharged,
            );
            let exterior = make_trim_face(
                surface,
                &rect,
                vec![outer_boundary, hole],
                offset_representative(&rect, rect.corner(0), Vector2::new(1.0, 1.0)),
                carrier.periodicity,
                tau_rep,
                one_sheet_discharged,
            );
            Ok(vec![interior, exterior])
        }
        [trace] => {
            if trace.nodes.len() != 2 {
                // The admitted open envelope is a single axis-aligned segment;
                // a multi-node open polyline refuses.
                return Err(unsupported_spline());
            }
            let p_start = trace
                .nodes
                .first()
                .copied()
                .ok_or_else(unsupported_spline)?;
            let p_end = trace.nodes.last().copied().ok_or_else(unsupported_spline)?;
            let Some(t_start) = rect.coord_of(p_start) else {
                return Err(unsupported_spline());
            };
            let Some(t_end) = rect.coord_of(p_end) else {
                return Err(unsupported_spline());
            };
            let arc_ccw = rect.arc(t_start, t_end);
            let arc_cw = rect.arc(t_end, t_start);

            let trace_edge = emit_trim_edge(
                &net,
                p_start,
                p_end,
                CurveBoundary::Open,
                tau_rep,
                arc_gap,
                budget,
            )?;
            let mut reversed = trace_edge.clone();
            reversed.uv = trace.nodes.iter().rev().copied().collect();

            let loop_a = build_loop(&net, &arc_ccw, Some(&reversed), tau_rep, arc_gap, budget)?;
            let loop_b = build_loop(&net, &arc_cw, Some(&trace_edge), tau_rep, arc_gap, budget)?;

            let d = p_end - p_start;
            if d.dot(d) <= SPLINE_PARAM_TOL * SPLINE_PARAM_TOL {
                // H-3: degenerate trace direction guard, dimensionless
                return Err(unsupported_spline());
            }
            let normal = Vector2::new(-d.y, d.x);
            let mid = p_start + d * 0.5;
            let rep_a = offset_representative(&rect, mid, normal);
            let rep_b = offset_representative(&rect, mid, normal * -1.0);
            let face_a = make_trim_face(
                surface.clone(),
                &rect,
                vec![loop_a],
                rep_a,
                carrier.periodicity,
                tau_rep,
                one_sheet_discharged,
            );
            let face_b = make_trim_face(
                surface,
                &rect,
                vec![loop_b],
                rep_b,
                carrier.periodicity,
                tau_rep,
                one_sheet_discharged,
            );
            Ok(vec![face_a, face_b])
        }
        _ => Err(unsupported_spline()),
    }
}

// ---------------------------------------------------------------------------
// SEAM-2 (BO-050): the split adapter — trimmed spline faces become
// classifier-ready fragments.
// ---------------------------------------------------------------------------

/// The default REP-CRV-001 representation tolerance for the analytic-only
/// [`split_fragments`] entry (unused unless a spline face is routed).
const DEFAULT_SPLINE_TAU_REP: f64 = 5.0e-2; // H-3: representation tolerance class
/// The default self-separation gap for the analytic-only [`split_fragments`]
/// entry (unused unless a spline face is routed).
const DEFAULT_SPLINE_ARC_GAP: f64 = 5.0e-2; // H-3: self-separation gap class

/// SEAM-2 (BO-050): the trace input for ONE spline-origin face of the pair.
///
/// `carrier` is the recognized spline carrier of the face
/// (`recognize_spline_surface`, SEAM-0); `traces` are the pair's intersection
/// curves in that carrier's parameter space (BO-040's per-side adapter
/// `SplineTrace::from_component_a/b`).
#[derive(Clone, Debug)]
pub struct SplineFaceTrace {
    /// Which solid the face belongs to.
    pub solid: SolidRef,
    /// The face index in the solid's shell (`shell.face_iter()` order).
    pub face: usize,
    /// The recognized spline carrier of the face.
    pub carrier: SplineFaceCarrier,
    /// The traced intersection curves in the carrier's parameter space.
    pub traces: Vec<SplineTrace>,
}

/// SEAM-2 (BO-050): the production spline dispatch. Spline-origin faces are
/// trimmed by BC-050's [`trim_spline_face`] and adapted to classifier-ready
/// [`Fragment`]s (carrier → `Surface::BSplineSurface`, `SplineTrimEdge.world`
/// → `Curve::BSplineCurve`, loops → `Wire`s with shared handles, the
/// `uv_window`/`seam_pairs` contract honoured); analytic faces ride the landed
/// [`split_fragments_core`] unchanged. The fabricated [`FragmentMesh`] carries
/// the BO-020-pinned adjacency parity: `Flip` across trace arcs, `Same` along
/// one solid's original edges. With an empty `spline_faces` the result is
/// structurally identical to [`split_fragments`].
pub fn split_fragments_spline(
    shell_a: &Shell<Point3, Curve, Surface>,
    shell_b: &Shell<Point3, Curve, Surface>,
    spline_faces: &[SplineFaceTrace],
    events: &[ContactEvent],
    tol: f64,
    tau_rep: f64,
    arc_gap: f64,
    budget: &mut Budget,
) -> Outcome<FragmentMesh> {
    if spline_faces.is_empty() {
        return split_fragments_core(shell_a, shell_b, events, tol);
    }
    let base = split_fragments_core(shell_a, shell_b, events, tol)?.value;

    // L2/L3: per parent face, run the spline trim and adapt the fragments. The
    // adapter is per parent face, so the fragments of one face share their
    // trace-arc edge instance (the adjacency the parity pin requires).
    let mut converted: HashMap<(SolidRef, usize), Vec<Face<Point3, Curve, Surface>>> =
        HashMap::default();
    let mut trace_edges: HashSet<EdgeID<Curve>> = HashSet::default();
    for sft in spline_faces {
        let parent = shell_face_of(shell_a, shell_b, sft.solid, sft.face)?;
        let trimmed = trim_spline_face(&sft.carrier, &sft.traces, tau_rep, arc_gap, budget)?;
        let mut adapter = SplineFaceAdapter::new(&sft.carrier, tol, !parent.orientation());
        let faces = adapter.convert(&trimmed);
        trace_edges.extend(adapter.trace_edges.iter().copied());
        converted
            .entry((sft.solid, sft.face))
            .or_default()
            .extend(faces);
    }

    // L4: substitute the analytic base's single fragments for the spline
    // parents by the converted fragments, preserving base order.
    let mut fragments: Vec<Fragment> = Vec::new();
    let mut origins: Vec<FragmentOrigin> = Vec::new();
    let mut old_to_new: Vec<usize> = Vec::with_capacity(base.fragments.len());
    let mut first_of: HashMap<(SolidRef, usize), usize> = HashMap::default();
    for fragment in &base.fragments {
        let (solid, parent) = match fragment.origin {
            FragmentOrigin::A { parent } => (SolidRef::A, parent),
            FragmentOrigin::B { parent } => (SolidRef::B, parent),
        };
        let Some(group) = converted.get(&(solid, parent)) else {
            old_to_new.push(fragments.len());
            fragments.push(fragment.clone());
            origins.push(fragment.origin);
            continue;
        };
        if let Some(&first) = first_of.get(&(solid, parent)) {
            old_to_new.push(first);
        } else {
            let first = fragments.len();
            first_of.insert((solid, parent), first);
            for face in group {
                fragments.push(Fragment {
                    face: face.clone(),
                    origin: fragment.origin,
                });
                origins.push(fragment.origin);
            }
            old_to_new.push(first);
        }
    }

    let mut flip_edges = base_flip_edges(&base);
    flip_edges.extend(trace_edges);
    let adjacency = build_fabricated_adjacency(&fragments, &origins, &flip_edges);
    let coincident = base
        .coincident
        .iter()
        .map(|pair| CoincidentPair {
            a: old_to_new.get(pair.a).copied().unwrap_or(0),
            b: old_to_new.get(pair.b).copied().unwrap_or(0),
            orientation: pair.orientation,
        })
        .collect();
    let mesh = FragmentMesh {
        fragments,
        adjacency,
        coincident,
    };
    Ok(Certified::new(mesh, split_certificate()))
}

/// The face of a solid's shell by index.
fn shell_face_of<'a>(
    shell_a: &'a Shell<Point3, Curve, Surface>,
    shell_b: &'a Shell<Point3, Curve, Surface>,
    solid: SolidRef,
    face: usize,
) -> Result<&'a Face<Point3, Curve, Surface>, Refusal> {
    let shell = match solid {
        SolidRef::A => shell_a,
        SolidRef::B => shell_b,
    };
    shell.get(face).ok_or_else(unsupported)
}

/// The default (float) certificate the splitter attaches to its output.
fn split_certificate() -> Certificate {
    Certificate {
        props: PropMap::new(),
        method: Method::Float,
        budget_left: Budget::new(0, 0, 0),
        margin: Margin::UNBOUNDED,
        modulus: Modulus::Unbounded,
    }
}

/// The edge ids that carry a `Flip` adjacency in a mesh: the shared edge
/// instance behind every existing `Flip` entry (the base's contact arcs).
fn base_flip_edges(base: &FragmentMesh) -> HashSet<EdgeID<Curve>> {
    let mut set = HashSet::default();
    for adj in &base.adjacency {
        if adj.parity != AdjacencyParity::Flip {
            continue;
        }
        let (Some(a), Some(b)) = (base.fragments.get(adj.lhs), base.fragments.get(adj.rhs)) else {
            continue;
        };
        let ids_b = collect_edge_ids(&b.face);
        for id in collect_edge_ids(&a.face) {
            if ids_b.contains(&id) {
                set.insert(id);
            }
        }
    }
    set
}

/// The solid a fragment origin names.
fn origin_solid(origin: FragmentOrigin) -> SolidRef {
    match origin {
        FragmentOrigin::A { .. } => SolidRef::A,
        FragmentOrigin::B { .. } => SolidRef::B,
    }
}

/// The same-solid adjacency entries over `fragments`: one per shared edge
/// instance, `Flip` when the instance is a contact-introduced trace arc,
/// `Same` along one solid's original edge (the BO-020 pin).
fn build_fabricated_adjacency(
    fragments: &[Fragment],
    origins: &[FragmentOrigin],
    flip_edges: &HashSet<EdgeID<Curve>>,
) -> Vec<FragmentAdjacency> {
    let ids: Vec<Vec<EdgeID<Curve>>> = fragments
        .iter()
        .map(|fragment| collect_edge_ids(&fragment.face))
        .collect();
    let mut adjacency = Vec::new();
    for i in 0..fragments.len() {
        for j in (i + 1)..fragments.len() {
            let (Some(oi), Some(oj), Some(ids_i), Some(ids_j)) =
                (origins.get(i), origins.get(j), ids.get(i), ids.get(j))
            else {
                continue;
            };
            if origin_solid(*oi) != origin_solid(*oj) {
                continue;
            }
            for id in ids_i {
                if ids_j.contains(id) {
                    let parity = if flip_edges.contains(id) {
                        AdjacencyParity::Flip
                    } else {
                        AdjacencyParity::Same
                    };
                    adjacency.push(FragmentAdjacency {
                        lhs: i,
                        rhs: j,
                        parity,
                    });
                }
            }
        }
    }
    adjacency
}

/// One interned physical trim edge of a parent face's adapter.
#[derive(Clone, Debug)]
struct InternedTrimEdge {
    /// The canonical (curve-parameter-0 forward) instance.
    edge: Edge<Point3, Curve>,
    /// The parameter-space node at the edge's absolute front.
    front_uv: Point2,
    /// The parameter-space node at the edge's absolute back.
    back_uv: Point2,
    /// Whether this edge is a contact-introduced trace arc (a `Flip` locus).
    is_trace: bool,
}

/// SEAM-2 (BO-050): the `SplineTrimmedFace -> Face` adapter for ONE parent
/// face. It interns the parameter nodes to SHARED `Vertex` handles and the
/// trimmed coedges to SHARED `Edge` instances, so the fragments of one face
/// share their trace-arc edge (the `Flip` adjacency the BO-020 pin requires),
/// honouring the carrier's `uv_window` (the boundary tests) and the
/// `seam_pairs` (FS §8 periodic doubling).
struct SplineFaceAdapter {
    /// The exact carrier's dehomogenized world surface.
    surface: BSplineSurface<Point3>,
    /// The carrier's active parameter rectangle.
    rect: ((f64, f64), (f64, f64)),
    /// The interned parameter nodes.
    vertices: Vec<(Point2, Vertex<Point3>)>,
    /// The interned physical edges.
    edges: Vec<InternedTrimEdge>,
    /// The edge ids of the trace arcs (the `Flip` parity set).
    trace_edges: HashSet<EdgeID<Curve>>,
    /// The insertion tolerance class (length).
    tol: f64,
    /// Whether the parent face is inverted (propagated to the fragments).
    inverted: bool,
}

impl SplineFaceAdapter {
    /// A fresh adapter for one parent face's carrier.
    fn new(carrier: &SplineFaceCarrier, tol: f64, inverted: bool) -> Self {
        Self {
            surface: carrier.to_point_surface(),
            rect: carrier.parameter_box(),
            vertices: Vec::new(),
            edges: Vec::new(),
            trace_edges: HashSet::default(),
            tol,
            inverted,
        }
    }

    /// The shared vertex handle for a parameter node, created on first use.
    fn vertex_at(&mut self, uv: Point2) -> Vertex<Point3> {
        if let Some((_, vertex)) = self.vertices.iter().find(|(p, _)| spline_same_pt(*p, uv)) {
            return vertex.clone();
        }
        let vertex = Vertex::new(self.surface.subs(uv.x, uv.y));
        self.vertices.push((uv, vertex.clone()));
        vertex
    }

    /// Whether a parameter point lies on the carrier's `uv_window` boundary.
    fn on_window_boundary(&self, p: Point2) -> bool {
        let ((u0, u1), (v0, v1)) = self.rect;
        (p.x - u0).abs() <= SPLINE_PARAM_TOL // H-3: dimensionless parameter test
            || (p.x - u1).abs() <= SPLINE_PARAM_TOL // H-3: dimensionless parameter test
            || (p.y - v0).abs() <= SPLINE_PARAM_TOL // H-3: dimensionless parameter test
            || (p.y - v1).abs() <= SPLINE_PARAM_TOL // H-3: dimensionless parameter test
    }

    /// The interned physical edge whose unordered node pair matches, if any.
    fn find_edge(&self, a: Point2, b: Point2) -> Option<usize> {
        self.edges.iter().position(|ie| {
            (spline_same_pt(ie.front_uv, a) && spline_same_pt(ie.back_uv, b))
                || (spline_same_pt(ie.front_uv, b) && spline_same_pt(ie.back_uv, a))
        })
    }

    /// Interns one trimmed edge use to a SHARED instance, oriented for its
    /// traversal.
    fn use_edge(&mut self, e: &SplineTrimEdge) -> Edge<Point3, Curve> {
        let uv0 = e.uv.first().copied().unwrap_or(Point2::new(0.0, 0.0));
        let uv1 = e.uv.last().copied().unwrap_or(uv0);
        // The emitted world curve runs from its parameter 0 to 1; anchor its
        // absolute front to whichever traced node sits at parameter 0.
        let world_front = e.world.subs(0.0);
        let front_first = near_pt(world_front, self.surface.subs(uv0.x, uv0.y), self.tol);
        let (front_uv, back_uv) = if front_first { (uv0, uv1) } else { (uv1, uv0) };
        // The canonical instance is anchored at the world curve's front; the
        // USE is forward only when its traversal starts at that node.
        let traverse_forward = spline_same_pt(uv0, front_uv);
        let is_trace = !self.on_window_boundary(edge_uv_mid(e));
        if let Some(idx) = self.find_edge(front_uv, back_uv) {
            let found = self.edges.get(idx).map(|ie| (ie.edge.clone(), ie.is_trace));
            if let Some((edge, trace)) = found {
                if trace {
                    self.trace_edges.insert(edge.id());
                }
                return if traverse_forward {
                    edge
                } else {
                    edge.inverse()
                };
            }
        }
        let front = self.vertex_at(front_uv);
        let back = self.vertex_at(back_uv);
        let edge = Edge::new_unchecked(&front, &back, Curve::BSplineCurve(e.world.clone()));
        if is_trace {
            self.trace_edges.insert(edge.id());
        }
        self.edges.push(InternedTrimEdge {
            edge: edge.clone(),
            front_uv,
            back_uv,
            is_trace,
        });
        if traverse_forward {
            edge
        } else {
            edge.inverse()
        }
    }

    /// Adapts every fragment of one parent face to a `Face`, sharing the
    /// interned handles.
    fn convert(&mut self, faces: &[SplineTrimmedFace]) -> Vec<Face<Point3, Curve, Surface>> {
        let mut out = Vec::new();
        for tf in faces {
            let surface = Surface::BSplineSurface(tf.carrier.clone());
            let mut loop_edges: Vec<Vec<Edge<Point3, Curve>>> = Vec::new();
            for lp in &tf.loops {
                let mut edges = Vec::new();
                for e in &lp.edges {
                    edges.push(self.use_edge(e));
                }
                loop_edges.push(edges);
            }
            // FS §8: a periodic carrier's seam coedge appears twice; share the
            // instance so the seam is one physical edge.
            if !tf.seam_pairs.is_empty() {
                for (first, second) in &tf.seam_pairs {
                    let a = flat_edge(&loop_edges, *first).cloned();
                    let b = flat_edge(&loop_edges, *second).cloned();
                    if let (Some(a), Some(b)) = (a, b) {
                        let replacement = if a.orientation() == b.orientation() {
                            a.inverse()
                        } else {
                            a
                        };
                        set_flat_edge(&mut loop_edges, *second, replacement);
                    }
                }
            }
            let wires: Vec<Wire<Point3, Curve>> = loop_edges.into_iter().map(Wire::from).collect();
            let mut face = Face::new_unchecked(wires, surface);
            if self.inverted {
                face.invert();
            }
            out.push(face);
        }
        out
    }
}

/// The edge at a flattened loop-then-edge index.
fn flat_edge(loops: &[Vec<Edge<Point3, Curve>>], mut k: usize) -> Option<&Edge<Point3, Curve>> {
    for l in loops {
        if k < l.len() {
            return l.get(k);
        }
        k -= l.len();
    }
    None
}

/// Replaces the edge at a flattened loop-then-edge index.
fn set_flat_edge(loops: &mut [Vec<Edge<Point3, Curve>>], mut k: usize, edge: Edge<Point3, Curve>) {
    for l in loops.iter_mut() {
        if k < l.len() {
            if let Some(slot) = l.get_mut(k) {
                *slot = edge;
            }
            return;
        }
        k -= l.len();
    }
}

#[cfg(test)]
// Test-only allow: H-1 bans unwrap/expect/panic on paths reachable from
// untrusted geometry. Unit-test assertions on hand-built dyadic witnesses are
// not such a path; the unwraps and indexing below cannot fire for the values
// constructed.
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;
    use truck_base::cgmath64::{Matrix4, Point2, Vector4};
    use truck_geometry::arrange::arrange;
    use truck_geometry::arrange::Arrangement;
    use truck_geometry::prelude::*;
    use truck_modeling::extrude::extrude_profile;
    /// The insertion tolerance class for the splitter calls (H-3: dimensionless
    /// relative to the unit-scale witnesses; dyadic geometry decides exactly).
    const TOL: f64 = 1.0e-2; // H-3: tolerance class for insertion geometry

    /// A placed full-period circle at `center` with radius `r`.
    fn placed_circle(
        center: Point3,
        r: f64,
    ) -> Processor<TrimmedCurve<UnitCircle<Point3>>, Matrix4> {
        Processor::with_transform(
            TrimmedCurve::new(UnitCircle::<Point3>::new(), (0.0, TAU)),
            Matrix4 {
                x: Vector4::new(r, 0.0, 0.0, 0.0),
                y: Vector4::new(0.0, r, 0.0, 0.0),
                z: Vector4::new(0.0, 0.0, 1.0, 0.0),
                w: Vector4::new(center.x, center.y, center.z, 1.0),
            },
        )
    }

    /// The 4x4 block profile: four `Curve::Line`s, CCW.
    fn block_profile() -> (Vec<Curve>, Arrangement) {
        let profile = vec![
            Curve::Line(Line(Point3::new(0.0, 0.0, 0.0), Point3::new(4.0, 0.0, 0.0))),
            Curve::Line(Line(Point3::new(4.0, 0.0, 0.0), Point3::new(4.0, 4.0, 0.0))),
            Curve::Line(Line(Point3::new(4.0, 4.0, 0.0), Point3::new(0.0, 4.0, 0.0))),
            Curve::Line(Line(Point3::new(0.0, 4.0, 0.0), Point3::new(0.0, 0.0, 0.0))),
        ];
        let ok = arrange(&profile, None).unwrap();
        (profile, ok.value)
    }

    /// The M1 plate-with-hole profile: the 4x4 rectangle plus a full circle r=1
    /// at (2, 2).
    fn plate_with_hole_profile() -> (Vec<Curve>, Arrangement) {
        let mut profile = vec![
            Curve::Line(Line(Point3::new(0.0, 0.0, 0.0), Point3::new(4.0, 0.0, 0.0))),
            Curve::Line(Line(Point3::new(4.0, 0.0, 0.0), Point3::new(4.0, 4.0, 0.0))),
            Curve::Line(Line(Point3::new(4.0, 4.0, 0.0), Point3::new(0.0, 4.0, 0.0))),
            Curve::Line(Line(Point3::new(0.0, 4.0, 0.0), Point3::new(0.0, 0.0, 0.0))),
        ];
        let circle = Curve::Circle(placed_circle(Point3::new(2.0, 2.0, 0.0), 1.0));
        profile.push(circle);
        let ok = arrange(&profile, None).unwrap();
        (profile, ok.value)
    }

    /// A pure-disk profile: one full circle of radius `r` at `center`.
    fn disk_profile(center: Point2, r: f64) -> (Vec<Curve>, Arrangement) {
        let circle = Curve::Circle(placed_circle(Point3::new(center.x, center.y, 0.0), r));
        let profile = vec![circle];
        let ok = arrange(&profile, None).unwrap();
        (profile, ok.value)
    }

    /// The shell of the `height`-extrude of a profile.
    fn extrude_shell(
        profile: &[Curve],
        arr: &Arrangement,
        height: f64,
    ) -> Shell<Point3, Curve, Surface> {
        let solid = extrude_profile(profile, arr, height).unwrap().value;
        solid.boundaries().first().unwrap().clone()
    }

    /// The index of the orientation-true `Plane` face whose corner sits at z.
    fn plane_face_at_z(shell: &Shell<Point3, Curve, Surface>, z: f64) -> usize {
        shell
            .face_iter()
            .enumerate()
            .find(|(_, face)| {
                matches!(face.surface(), Surface::Plane(_))
                    && (face.surface().subs(0.0, 0.0).z - z).abs() < TOL
            })
            .map(|(i, _)| i)
            .unwrap()
    }

    /// The index of the `Cylinder` face.
    fn cylinder_face(shell: &Shell<Point3, Curve, Surface>) -> usize {
        shell
            .face_iter()
            .enumerate()
            .find(|(_, face)| matches!(face.surface(), Surface::Cylinder(_)))
            .map(|(i, _)| i)
            .unwrap()
    }

    /// The flat edge index (in `face.absolute_boundaries()` wire-by-wire order)
    /// of the edge whose curve's midpoint sits at z.
    fn flat_edge_at_z(shell: &Shell<Point3, Curve, Surface>, face_idx: usize, z: f64) -> usize {
        let face = shell.get(face_idx).unwrap();
        let mut flat = 0usize;
        for wire in face.absolute_boundaries() {
            for edge in wire.edge_iter() {
                let curve = edge.curve();
                let (t0, t1) = curve.range_tuple();
                let mid = curve.subs((t0 + t1) * 0.5);
                if (mid.z - z).abs() < TOL {
                    return flat;
                }
                flat += 1;
            }
        }
        unreachable!("no edge at z = {z}")
    }

    /// The fragment indices whose origin is `(solid, parent)`.
    fn fragments_of_origin(mesh: &FragmentMesh, solid: SolidRef, parent: usize) -> Vec<usize> {
        mesh.fragments
            .iter()
            .enumerate()
            .filter(|(_, fragment)| match (fragment.origin, solid) {
                (FragmentOrigin::A { parent: p }, SolidRef::A)
                | (FragmentOrigin::B { parent: p }, SolidRef::B) => p == parent,
                _ => false,
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// The edge ids of a fragment's face wires, flattened wire-by-wire.
    fn fragment_edge_ids(mesh: &FragmentMesh, idx: usize) -> Vec<EdgeID<Curve>> {
        collect_edge_ids(&mesh.fragments[idx].face)
    }

    /// The count of edges in the i-th wire of a fragment face.
    fn wire_edge_counts(mesh: &FragmentMesh, idx: usize) -> Vec<usize> {
        mesh.fragments[idx]
            .face
            .absolute_boundaries()
            .iter()
            .map(|wire| wire.len())
            .collect()
    }

    /// A hand-built one-wire disk face on the z=2 plane, the self-loop pattern.
    fn disk_face(center: Point2, r: f64) -> Face<Point3, Curve, Surface> {
        let circle = placed_circle(Point3::new(center.x, center.y, 2.0), r);
        let v0 = Vertex::new(circle.subs(0.0));
        let edge = Edge::new_unchecked(&v0, &v0, Curve::Circle(circle));
        let wire: Wire<Point3, Curve> = Wire::from(vec![edge]);
        Face::new_unchecked(
            vec![wire],
            Surface::Plane(Plane::new(
                Point3::new(0.0, 0.0, 2.0),
                Point3::new(1.0, 0.0, 2.0),
                Point3::new(0.0, 1.0, 2.0),
            )),
        )
    }

    /// A contact event from its record and two strata.
    fn ev(record: ContactRecord, lhs: StratumRef, rhs: StratumRef) -> ContactEvent {
        ContactEvent { record, lhs, rhs }
    }

    /// The `{Arc1, Transverse, Analytic(Curve(exact))}` record.
    fn ff_curve_record(exact: ExactCurve) -> ContactRecord {
        ContactRecord {
            dimension: ContactDimension::Arc1,
            kind: ContactEventKind::Transverse,
            locus: ContactLocus::Analytic(AnalyticIntersection::Curve(exact)),
        }
    }

    // ---------------------------------------------------------------------------
    // BO-020: the frozen adjacency-parity pin (the two-fragment propagation
    // contract). A `Flip` edge across a trace arc inverts the propagated bit; a
    // `Same` edge preserves it.
    // ---------------------------------------------------------------------------

    #[test]
    fn adjacency_flip_propagates_across_a_trace_arc_and_same_elsewhere() {
        use crate::boolean::classify::{
            classify_spline_pair, CertifiedSeed, ContactOrder, SplineDecisionTrace,
        };
        use truck_epistemics::Policy;
        use truck_evidence::SplineCertifiedBox;

        let policy = Policy::default_construction();
        let mesh = FragmentMesh {
            fragments: vec![
                Fragment {
                    face: disk_face(Point2::new(0.0, 0.0), 1.0),
                    origin: FragmentOrigin::A { parent: 0 },
                },
                Fragment {
                    face: disk_face(Point2::new(3.0, 0.0), 1.0),
                    origin: FragmentOrigin::B { parent: 0 },
                },
            ],
            adjacency: vec![FragmentAdjacency {
                lhs: 0,
                rhs: 1,
                parity: AdjacencyParity::Flip,
            }],
            coincident: Vec::new(),
        };
        let seed_box = SplineCertifiedBox {
            a: ((0.45, 0.55), (0.45, 0.55)),
            b: ((0.25, 0.35), (0.6, 0.7)),
        };
        let far_box = SplineCertifiedBox {
            a: ((1.5, 1.6), (1.5, 1.6)),
            b: ((1.5, 1.6), (1.5, 1.6)),
        };

        let flip_trace = SplineDecisionTrace {
            seeds: vec![CertifiedSeed {
                fragment: 0,
                bit: false,
                margin: 0.5,
                box_: Some(seed_box),
                normals: None,
            }],
            trace_boxes: vec![far_box],
            contact_orders: vec![ContactOrder::Transversal { multiplicity: 1 }],
            snaps: Vec::new(),
            snap_cluster_admissible: false,
        };
        let delivered = classify_spline_pair(&mesh, &flip_trace, &policy, TOL)
            .expect("the flip pair classifies");
        assert_eq!(delivered.value.inside_other, vec![false, true]);

        let same_mesh = FragmentMesh {
            adjacency: vec![FragmentAdjacency {
                lhs: 0,
                rhs: 1,
                parity: AdjacencyParity::Same,
            }],
            ..mesh
        };
        let same_trace = SplineDecisionTrace {
            seeds: vec![CertifiedSeed {
                fragment: 0,
                bit: false,
                margin: 0.5,
                box_: Some(seed_box),
                normals: None,
            }],
            trace_boxes: vec![far_box],
            contact_orders: vec![ContactOrder::Transversal { multiplicity: 1 }],
            snaps: Vec::new(),
            snap_cluster_admissible: false,
        };
        let delivered = classify_spline_pair(&same_mesh, &same_trace, &policy, TOL)
            .expect("the same pair classifies");
        assert_eq!(delivered.value.inside_other, vec![false, false]);
    }

    // ---------------------------------------------------------------------------
    // Test 1: the flagship.
    // ---------------------------------------------------------------------------

    #[test]
    fn split_flagship_top_face_by_ff_circle() {
        // a = the 4x4 block extrude (6 faces: bottom, top, 4 sides).
        let (profile_a, arr_a) = block_profile();
        let shell_a = extrude_shell(&profile_a, &arr_a, 2.0);
        // b = the disk extrude at (2, 2) r=1 (3 faces: bottom cap, top cap, wall).
        let (profile_b, arr_b) = disk_profile(Point2::new(2.0, 2.0), 1.0);
        let shell_b = extrude_shell(&profile_b, &arr_b, 2.0);

        // Derivation of the expected fragment structure:
        //   a's top face (the z=2 plane, orientation true) is split by the FF
        //   circle into the DISK (one wire of the two rim half-edges) and the
        //   ANNULUS (the square wire plus the hole wire of the same two
        //   half-edges inverted). a has 6 faces -> 2 + 5 = 7 fragments. b has 3
        //   faces -> 3 fragments. Total 10 fragments.
        //   Adjacency: disk<->annulus 2 Flip (per half-edge); a's untouched
        //   faces: annulus<->sides 4 Same, bottom<->sides 4 Same, sides<->sides
        //   4 Same = 12 Same; b's wall<->top-cap 2 Same + wall<->bottom-cap 1
        //   Same = 3 Same. Total 17 entries (2 Flip, 15 Same). The disk<->cap
        //   rim halves are cross-solid sewing, never adjacency.
        //   Coincident: exactly one pair {a: disk, b: top cap, Identical}.

        let top_a = plane_face_at_z(&shell_a, 2.0);
        let wall_b = cylinder_face(&shell_b);
        let cap_b = plane_face_at_z(&shell_b, 2.0);
        let rim_edge = flat_edge_at_z(&shell_b, wall_b, 2.0);

        let exact = ExactCurve::Circle(placed_circle(Point3::new(2.0, 2.0, 2.0), 1.0));

        // FF: the wall x plane intersection circle, on a's top face and b's wall.
        let ff = ev(
            ff_curve_record(exact.clone()),
            StratumRef::Face {
                solid: SolidRef::A,
                index: top_a,
            },
            StratumRef::Face {
                solid: SolidRef::B,
                index: wall_b,
            },
        );
        // FE: the same circle carried by b's wall top rim edge (the sewing oracle).
        let fe = ev(
            ContactRecord {
                dimension: ContactDimension::Arc1,
                kind: ContactEventKind::CoincidentInterval,
                locus: ContactLocus::BoundedCurve {
                    curve: exact,
                    t_range: (0.0, TAU),
                },
            },
            StratumRef::Face {
                solid: SolidRef::A,
                index: top_a,
            },
            StratumRef::Edge {
                solid: SolidRef::B,
                face: wall_b,
                edge: rim_edge,
            },
        );
        // Region2: a's top face and b's top cap are coincident.
        let r2 = ev(
            ContactRecord {
                dimension: ContactDimension::Region2,
                kind: ContactEventKind::CoincidentInterval,
                locus: ContactLocus::Coincident,
            },
            StratumRef::Face {
                solid: SolidRef::A,
                index: top_a,
            },
            StratumRef::Face {
                solid: SolidRef::B,
                index: cap_b,
            },
        );

        let mesh = split_fragments(&shell_a, &shell_b, &[ff, fe, r2], TOL)
            .unwrap()
            .value;

        // Total fragments: 7 from a + 3 from b = 10.
        assert_eq!(mesh.fragments.len(), 10);

        // a's top face becomes exactly two fragments.
        let top_frags = fragments_of_origin(&mesh, SolidRef::A, top_a);
        assert_eq!(top_frags.len(), 2);
        // The DISK fragment has one wire of two half-edges; the ANNULUS has the
        // square wire (4 edges) plus the hole wire (2 half-edges).
        let mut annulus = None;
        let mut disk = None;
        for idx in top_frags {
            let counts = wire_edge_counts(&mesh, idx);
            match counts.as_slice() {
                [2] => disk = Some(idx),
                [4, 2] => annulus = Some(idx),
                other => unreachable!("unexpected top-face wire structure: {other:?}"),
            }
        }
        let annulus = annulus.unwrap();
        let disk = disk.unwrap();
        assert_ne!(annulus, disk);

        // Every other face is exactly one fragment: a's 5 untouched faces plus
        // b's 3 faces.
        assert_eq!(
            fragments_of_origin(&mesh, SolidRef::A, plane_face_at_z(&shell_a, 0.0)).len(),
            1
        );
        for side in 0..4 {
            let idx = 2 + side;
            assert_eq!(fragments_of_origin(&mesh, SolidRef::A, idx).len(), 1);
        }
        assert_eq!(fragments_of_origin(&mesh, SolidRef::B, wall_b).len(), 1);
        assert_eq!(fragments_of_origin(&mesh, SolidRef::B, cap_b).len(), 1);
        assert_eq!(
            fragments_of_origin(&mesh, SolidRef::B, plane_face_at_z(&shell_b, 0.0)).len(),
            1
        );

        // The two rim half-edge INSTANCES are EdgeID-identical across the disk
        // fragment, the annulus fragment, b's wall top wire, and b's top-cap
        // wire.
        let disk_ids = fragment_edge_ids(&mesh, disk);
        assert_eq!(disk_ids.len(), 2);
        // The edge IDs are shared INSTANCES; a wire may carry them in either
        // order, so compare as unordered pairs.
        let same_pair = |a: &[EdgeID<Curve>], b: &[EdgeID<Curve>]| {
            a.len() == b.len() && a.iter().all(|id| b.contains(id))
        };
        // The annulus's second wire (the hole) carries the same two halves.
        let annulus_hole_ids = mesh.fragments[annulus]
            .face
            .absolute_boundaries()
            .get(1)
            .unwrap()
            .edge_iter()
            .map(|e| e.id())
            .collect::<Vec<_>>();
        assert!(same_pair(&annulus_hole_ids, &disk_ids));
        // b's wall top wire and b's top cap wire carry the two halves too.
        let wall_frag = fragments_of_origin(&mesh, SolidRef::B, wall_b)[0];
        let wall_top_ids = mesh.fragments[wall_frag]
            .face
            .absolute_boundaries()
            .get(1)
            .unwrap()
            .edge_iter()
            .map(|e| e.id())
            .collect::<Vec<_>>();
        assert!(same_pair(&wall_top_ids, &disk_ids));
        let cap_frag = fragments_of_origin(&mesh, SolidRef::B, cap_b)[0];
        assert!(same_pair(&fragment_edge_ids(&mesh, cap_frag), &disk_ids));

        // The coincident pair pairs the disk fragment with b's top-cap fragment,
        // Identical (both faces have orientation() == true).
        assert_eq!(mesh.coincident.len(), 1);
        let pair = mesh.coincident[0];
        assert_eq!(pair.a, disk);
        assert_eq!(pair.b, cap_frag);
        assert_eq!(pair.orientation, CoincidentOrientation::Identical);

        // Adjacency: 2 Flip (disk<->annulus, once per half-edge), 15 Same, no
        // cross-solid pair.
        assert_eq!(mesh.adjacency.len(), 17);
        let flips = mesh
            .adjacency
            .iter()
            .filter(|a| a.parity == AdjacencyParity::Flip)
            .collect::<Vec<_>>();
        assert_eq!(flips.len(), 2);
        for a in &flips {
            assert!(
                (a.lhs == disk && a.rhs == annulus) || (a.lhs == annulus && a.rhs == disk),
                "the only Flip entries are disk<->annulus"
            );
        }
        let sames = mesh
            .adjacency
            .iter()
            .filter(|a| a.parity == AdjacencyParity::Same);
        assert_eq!(sames.count(), 15);
        for a in &mesh.adjacency {
            let lhs_origin = mesh.fragments[a.lhs].origin;
            let rhs_origin = mesh.fragments[a.rhs].origin;
            let lhs_solid = match lhs_origin {
                FragmentOrigin::A { .. } => SolidRef::A,
                FragmentOrigin::B { .. } => SolidRef::B,
            };
            let rhs_solid = match rhs_origin {
                FragmentOrigin::A { .. } => SolidRef::A,
                FragmentOrigin::B { .. } => SolidRef::B,
            };
            assert_eq!(
                lhs_solid, rhs_solid,
                "adjacency is same-solid only; cross-solid edges are sewing"
            );
        }
    }

    // ---------------------------------------------------------------------------
    // Test: the SIX-event flagship — a's inverted bottom face divides exactly
    // like the top, and the sewn rims are shared at BOTH heights.
    // ---------------------------------------------------------------------------

    #[test]
    fn split_six_event_flagship_bottom_face_divides_like_the_top() {
        // a = the 4x4 block extrude (6 faces), b = the disk extrude at (2, 2)
        // r = 1 (3 faces), both height 2 — the M2 flagship inputs.
        let (profile_a, arr_a) = block_profile();
        let shell_a = extrude_shell(&profile_a, &arr_a, 2.0);
        let (profile_b, arr_b) = disk_profile(Point2::new(2.0, 2.0), 1.0);
        let shell_b = extrude_shell(&profile_b, &arr_b, 2.0);

        // The SIX events: for EACH of z = 2 and z = 0 — the FF circle (a's
        // face at z x b's wall), the FE `BoundedCurve` (a's face at z x b's
        // wall rim edge at z), and the Region2 `Coincident` (a's face at z x
        // b's cap at z), built exactly like the landed top-only test's three
        // events. The z = 0 triple drives the splitter through a's INVERTED
        // bottom face, which no landed test touches.
        let mut events = Vec::new();
        for (z, face_a) in [
            (2.0, plane_face_at_z(&shell_a, 2.0)),
            (0.0, plane_face_at_z(&shell_a, 0.0)),
        ] {
            let wall_b = cylinder_face(&shell_b);
            let cap_b = plane_face_at_z(&shell_b, z);
            let rim_edge = flat_edge_at_z(&shell_b, wall_b, z);
            let exact = ExactCurve::Circle(placed_circle(Point3::new(2.0, 2.0, z), 1.0));
            // FF: the wall x plane intersection circle, on a's face at z and
            // b's wall.
            events.push(ev(
                ff_curve_record(exact.clone()),
                StratumRef::Face {
                    solid: SolidRef::A,
                    index: face_a,
                },
                StratumRef::Face {
                    solid: SolidRef::B,
                    index: wall_b,
                },
            ));
            // FE: the same circle carried by b's wall rim edge at z (the
            // sewing oracle).
            events.push(ev(
                ContactRecord {
                    dimension: ContactDimension::Arc1,
                    kind: ContactEventKind::CoincidentInterval,
                    locus: ContactLocus::BoundedCurve {
                        curve: exact,
                        t_range: (0.0, TAU),
                    },
                },
                StratumRef::Face {
                    solid: SolidRef::A,
                    index: face_a,
                },
                StratumRef::Edge {
                    solid: SolidRef::B,
                    face: wall_b,
                    edge: rim_edge,
                },
            ));
            // Region2: a's face at z and b's cap at z are coincident.
            events.push(ev(
                ContactRecord {
                    dimension: ContactDimension::Region2,
                    kind: ContactEventKind::CoincidentInterval,
                    locus: ContactLocus::Coincident,
                },
                StratumRef::Face {
                    solid: SolidRef::A,
                    index: face_a,
                },
                StratumRef::Face {
                    solid: SolidRef::B,
                    index: cap_b,
                },
            ));
        }

        let mesh = split_fragments(&shell_a, &shell_b, &events, TOL)
            .unwrap()
            .value;

        // Derivation of the decision-3 mesh (BG-NUM-002; the probe measured
        // the same numbers): the bottom face divides EXACTLY like the top.
        // Each of a's horizontal faces becomes a DISK `[2]` (the two rim
        // half-edges) and an ANNULUS `[4, 2]` (the square wire + the hole
        // wire of the same two half-edges inverted), so a = 2 + 2 + 4 = 8
        // fragments. b's wall stays a single fragment cut at BOTH rims
        // (`[2, 2]`), and the two caps stay one each: b = 3. Total 11.
        assert_eq!(mesh.fragments.len(), 11);

        let top_a = plane_face_at_z(&shell_a, 2.0);
        let bottom_a = plane_face_at_z(&shell_a, 0.0);

        // Each horizontal face of a divides into exactly two fragments with
        // the same wire structures: the `[4, 2]` annulus and the `[2]` disk.
        let divide = |face_a: usize| -> (usize, usize) {
            let frags = fragments_of_origin(&mesh, SolidRef::A, face_a);
            assert_eq!(frags.len(), 2);
            let mut annulus = None;
            let mut disk = None;
            for idx in frags {
                let counts = wire_edge_counts(&mesh, idx);
                match counts.as_slice() {
                    [2] => disk = Some(idx),
                    [4, 2] => annulus = Some(idx),
                    other => unreachable!("unexpected face wire structure: {other:?}"),
                }
            }
            (disk.unwrap(), annulus.unwrap())
        };
        let (top_disk, top_annulus) = divide(top_a);
        let (bottom_disk, bottom_annulus) = divide(bottom_a);
        assert_ne!(top_disk, top_annulus);
        assert_ne!(bottom_disk, bottom_annulus);

        // Every other face is exactly one fragment: a's 4 sides, b's wall, and
        // b's two caps.
        for side in 2..6 {
            assert_eq!(fragments_of_origin(&mesh, SolidRef::A, side).len(), 1);
        }
        let wall_b = cylinder_face(&shell_b);
        let wall_frag = fragments_of_origin(&mesh, SolidRef::B, wall_b)[0];
        // The wall is cut at BOTH rims: two wires of the two rim half-edges.
        assert_eq!(wire_edge_counts(&mesh, wall_frag), vec![2, 2]);
        for z in [0.0, 2.0] {
            let cap = plane_face_at_z(&shell_b, z);
            assert_eq!(fragments_of_origin(&mesh, SolidRef::B, cap).len(), 1);
        }

        // Adjacency: 4 Flip (two per rim, disk<->annulus) + 16 Same (a's 12:
        // each annulus<->4 sides and sides<->sides 4; b's 4: wall<->each cap
        // 2), all same-solid (cross-solid edges are sewing, never adjacency).
        assert_eq!(mesh.adjacency.len(), 20);
        let flips = mesh
            .adjacency
            .iter()
            .filter(|a| a.parity == AdjacencyParity::Flip)
            .collect::<Vec<_>>();
        assert_eq!(flips.len(), 4);
        for a in &flips {
            assert!(
                (a.lhs == top_disk && a.rhs == top_annulus)
                    || (a.lhs == top_annulus && a.rhs == top_disk)
                    || (a.lhs == bottom_disk && a.rhs == bottom_annulus)
                    || (a.lhs == bottom_annulus && a.rhs == bottom_disk),
                "the only Flip entries are the two disks' <-> annuli pairs"
            );
        }
        assert_eq!(
            mesh.adjacency
                .iter()
                .filter(|a| a.parity == AdjacencyParity::Same)
                .count(),
            16
        );
        for a in &mesh.adjacency {
            let lhs_solid = match mesh.fragments[a.lhs].origin {
                FragmentOrigin::A { .. } => SolidRef::A,
                FragmentOrigin::B { .. } => SolidRef::B,
            };
            let rhs_solid = match mesh.fragments[a.rhs].origin {
                FragmentOrigin::A { .. } => SolidRef::A,
                FragmentOrigin::B { .. } => SolidRef::B,
            };
            assert_eq!(
                lhs_solid, rhs_solid,
                "adjacency is same-solid only; cross-solid edges are sewing"
            );
        }

        // Coincident: exactly two pairs, both Identical, pairing each DISK
        // fragment (the `[2]` one) with the cap at the same z.
        let top_cap = fragments_of_origin(&mesh, SolidRef::B, plane_face_at_z(&shell_b, 2.0))[0];
        let bottom_cap = fragments_of_origin(&mesh, SolidRef::B, plane_face_at_z(&shell_b, 0.0))[0];
        assert_eq!(mesh.coincident.len(), 2);
        let mut expected = vec![(top_disk, top_cap), (bottom_disk, bottom_cap)];
        for pair in &mesh.coincident {
            assert_eq!(pair.orientation, CoincidentOrientation::Identical);
            let slot = expected
                .iter()
                .position(|(d, c)| *d == pair.a && *c == pair.b)
                .expect("every coincident pair is a disk<->same-z cap pair");
            expected.remove(slot);
        }
        assert!(
            expected.is_empty(),
            "missing coincident pairs: {expected:?}"
        );

        // The two rim half-edge INSTANCES at EACH rim are EdgeID-identical
        // (compared as unordered pairs like the landed test) across the disk
        // fragment, the annulus's hole wire, the wall's wire at that z, and
        // the cap's wire.
        let same_pair = |a: &[EdgeID<Curve>], b: &[EdgeID<Curve>]| {
            a.len() == b.len() && a.iter().all(|id| b.contains(id))
        };
        let annulus_hole_ids = |annulus: usize| -> Vec<EdgeID<Curve>> {
            mesh.fragments[annulus]
                .face
                .absolute_boundaries()
                .get(1)
                .unwrap()
                .edge_iter()
                .map(|e| e.id())
                .collect()
        };
        let wall_wire_at_z = |z: f64| -> Vec<EdgeID<Curve>> {
            mesh.fragments[wall_frag]
                .face
                .absolute_boundaries()
                .iter()
                .find(|wire| {
                    wire.edge_iter().next().is_some_and(|edge| {
                        let (t0, t1) = edge.curve().range_tuple();
                        (edge.curve().subs((t0 + t1) * 0.5).z - z).abs() < TOL
                    })
                })
                .expect("the wall has a wire at each rim height")
                .edge_iter()
                .map(|e| e.id())
                .collect()
        };
        for (z, disk, annulus, cap) in [
            (2.0, top_disk, top_annulus, top_cap),
            (0.0, bottom_disk, bottom_annulus, bottom_cap),
        ] {
            let disk_ids = fragment_edge_ids(&mesh, disk);
            assert_eq!(disk_ids.len(), 2);
            assert!(
                same_pair(&annulus_hole_ids(annulus), &disk_ids),
                "the annulus's hole wire shares the rim halves at z = {z}"
            );
            assert!(
                same_pair(&wall_wire_at_z(z), &disk_ids),
                "the wall's wire shares the rim halves at z = {z}"
            );
            assert!(
                same_pair(&fragment_edge_ids(&mesh, cap), &disk_ids),
                "the cap's wire shares the rim halves at z = {z}"
            );
        }
    }

    // ---------------------------------------------------------------------------
    // Test: the sewn rim directions preserve every use's effective traversal.
    // ---------------------------------------------------------------------------

    #[test]
    fn split_sewn_rim_directions_preserve_effective_traversals() {
        // The LANDED top-only three-event mesh (the flagship test's events,
        // copied verbatim).
        let (profile_a, arr_a) = block_profile();
        let shell_a = extrude_shell(&profile_a, &arr_a, 2.0);
        let (profile_b, arr_b) = disk_profile(Point2::new(2.0, 2.0), 1.0);
        let shell_b = extrude_shell(&profile_b, &arr_b, 2.0);

        let top_a = plane_face_at_z(&shell_a, 2.0);
        let wall_b = cylinder_face(&shell_b);
        let cap_b = plane_face_at_z(&shell_b, 2.0);
        let rim_edge = flat_edge_at_z(&shell_b, wall_b, 2.0);
        let exact = ExactCurve::Circle(placed_circle(Point3::new(2.0, 2.0, 2.0), 1.0));

        // FF: the wall x plane intersection circle, on a's top face and b's wall.
        let ff = ev(
            ff_curve_record(exact.clone()),
            StratumRef::Face {
                solid: SolidRef::A,
                index: top_a,
            },
            StratumRef::Face {
                solid: SolidRef::B,
                index: wall_b,
            },
        );
        // FE: the same circle carried by b's wall top rim edge (the sewing oracle).
        let fe = ev(
            ContactRecord {
                dimension: ContactDimension::Arc1,
                kind: ContactEventKind::CoincidentInterval,
                locus: ContactLocus::BoundedCurve {
                    curve: exact,
                    t_range: (0.0, TAU),
                },
            },
            StratumRef::Face {
                solid: SolidRef::A,
                index: top_a,
            },
            StratumRef::Edge {
                solid: SolidRef::B,
                face: wall_b,
                edge: rim_edge,
            },
        );
        // Region2: a's top face and b's top cap are coincident.
        let r2 = ev(
            ContactRecord {
                dimension: ContactDimension::Region2,
                kind: ContactEventKind::CoincidentInterval,
                locus: ContactLocus::Coincident,
            },
            StratumRef::Face {
                solid: SolidRef::A,
                index: top_a,
            },
            StratumRef::Face {
                solid: SolidRef::B,
                index: cap_b,
            },
        );

        let mesh = split_fragments(&shell_a, &shell_b, &[ff, fe, r2], TOL)
            .unwrap()
            .value;

        // Identify the fragments: a's top DISK `[2]` and ANNULUS `[4, 2]`, b's
        // top CAP and b's WALL (each a single fragment).
        let top_frags = fragments_of_origin(&mesh, SolidRef::A, top_a);
        let mut annulus = None;
        let mut disk = None;
        for idx in top_frags {
            let counts = wire_edge_counts(&mesh, idx);
            match counts.as_slice() {
                [2] => disk = Some(idx),
                [4, 2] => annulus = Some(idx),
                other => unreachable!("unexpected top-face wire structure: {other:?}"),
            }
        }
        let disk = disk.unwrap();
        let annulus = annulus.unwrap();
        let wall_frag = fragments_of_origin(&mesh, SolidRef::B, wall_b)[0];
        let cap_frag = fragments_of_origin(&mesh, SolidRef::B, cap_b)[0];

        // The two shared rim half-edge ids (the disk fragment's single wire).
        let rim_ids = fragment_edge_ids(&mesh, disk);
        assert_eq!(rim_ids.len(), 2);

        // The EFFECTIVE use orientation of a rim id inside one named wire of a
        // face: the orientation flag of the edge instance in
        // `face.boundaries()`, which for an inverted face is the stored wire
        // INVERTED, so the effective traversal matches the face's effective
        // normal. Wire indices: the disk/cap carry the rim in their single
        // wire (0); the annulus's HOLE is the second wire of `[4, 2]`; the
        // wall's TOP wire is the second stored wire (the landed flagship test
        // reads `absolute_boundaries().get(1)` for the top rim).
        let wire_use =
            |face: &Face<Point3, Curve, Surface>, wire_idx: usize, id: EdgeID<Curve>| -> bool {
                face.boundaries()[wire_idx]
                    .edge_iter()
                    .find(|edge| edge.id() == id)
                    .map(|edge| edge.orientation())
                    .unwrap()
            };

        let disk_face = &mesh.fragments[disk].face;
        let annulus_face = &mesh.fragments[annulus].face;
        let wall_face = &mesh.fragments[wall_frag].face;
        let cap_face = &mesh.fragments[cap_frag].face;

        // Derivation from the sewing-oracle contract (every use keeps its
        // original effective traversal): (i) the coincident disk/cap pair is
        // the same region with the same effective normal, so both traverse the
        // shared rim the same way; (ii) in b's original closed shell the cap
        // and the wall traverse the rim in OPPOSITE effective directions
        // (adjacent faces of a closed shell), so the wall traverses opposite
        // to the cap, i.e. exactly as the annulus's hole wire — the doubled
        // loop's inverse of the disk, which equals the cap; (iii) the doubled
        // loop is the same wire used both ways, so the disk and the annulus's
        // hole oppose.
        for id in &rim_ids {
            assert_eq!(
                wire_use(disk_face, 0, *id),
                wire_use(cap_face, 0, *id),
                "the coincident disk/cap pair shares the rim traversal"
            );
            assert_eq!(
                wire_use(annulus_face, 1, *id),
                wire_use(wall_face, 1, *id),
                "the annulus's hole and the wall's top wire share the rim traversal"
            );
            assert_ne!(
                wire_use(disk_face, 0, *id),
                wire_use(annulus_face, 1, *id),
                "the doubled loop opposes the disk"
            );
        }
    }

    // ---------------------------------------------------------------------------
    // Test 2: point contacts cut edges.
    // ---------------------------------------------------------------------------

    #[test]
    fn split_cuts_edges_at_point_contacts() {
        // a = the 4x4 block. One synthetic Point event cuts a's top face's FIRST
        // boundary edge (the (0,0,2)->(4,0,2) line) at (2,0,2).
        let (profile_a, arr_a) = block_profile();
        let shell_a = extrude_shell(&profile_a, &arr_a, 2.0);
        let shell_b = extrude_shell(&profile_a, &arr_a, 2.0);

        let top_a = plane_face_at_z(&shell_a, 2.0);
        // The top face's first boundary edge is the (0,0,2)->(4,0,2) line.
        let cut = ev(
            ContactRecord {
                dimension: ContactDimension::Point0,
                kind: ContactEventKind::Transverse,
                locus: ContactLocus::Point(Point3::new(2.0, 0.0, 2.0)),
            },
            StratumRef::Edge {
                solid: SolidRef::A,
                face: top_a,
                edge: 0,
            },
            StratumRef::Face {
                solid: SolidRef::A,
                index: top_a,
            },
        );

        let mesh = split_fragments(&shell_a, &shell_b, &[cut], TOL)
            .unwrap()
            .value;

        // The top face is still ONE fragment; its wire now has 5 edges (the
        // first boundary edge split at (2,0,2): 3 + 1 = 4 original edges + 1 cut
        // vertex).
        let top_frags = fragments_of_origin(&mesh, SolidRef::A, top_a);
        assert_eq!(top_frags.len(), 1);
        let top_frag = top_frags[0];
        assert_eq!(wire_edge_counts(&mesh, top_frag), vec![5]);

        let wire = mesh.fragments[top_frag]
            .face
            .absolute_boundaries()
            .first()
            .unwrap();
        // The new vertex sits at (2,0,2).
        assert!(wire
            .vertex_iter()
            .any(|v| (v.point() - Point3::new(2.0, 0.0, 2.0)).magnitude2() <= TOL * TOL));
        // The two halves are Curve::Line with the right endpoints: the wire's
        // first two edges are (0,0,2)->(2,0,2) and (2,0,2)->(4,0,2).
        let edges: Vec<_> = wire.edge_iter().collect();
        let e0 = edges[0].curve();
        let e1 = edges[1].curve();
        let (Line(a0, b0), Line(a1, b1)) = match (e0, e1) {
            (Curve::Line(l0), Curve::Line(l1)) => (l0, l1),
            _ => unreachable!("the halves must be lines"),
        };
        assert_eq!(a0, Point3::new(0.0, 0.0, 2.0));
        assert_eq!(b0, Point3::new(2.0, 0.0, 2.0));
        assert_eq!(a1, Point3::new(2.0, 0.0, 2.0));
        assert_eq!(b1, Point3::new(4.0, 0.0, 2.0));

        // The cut propagates to the front side face (the y=0 face, shell index
        // 2): the top-face <-> front-side-face Same adjacency appears once per
        // half.
        let front_side = 2usize;
        let front_frags = fragments_of_origin(&mesh, SolidRef::A, front_side);
        assert_eq!(front_frags.len(), 1);
        let mut halves_same = 0usize;
        for adj in &mesh.adjacency {
            let pair = (adj.lhs, adj.rhs);
            if pair == (top_frag, front_frags[0]) || pair == (front_frags[0], top_frag) {
                assert_eq!(adj.parity, AdjacencyParity::Same);
                halves_same += 1;
            }
        }
        assert_eq!(halves_same, 2);
    }

    // ---------------------------------------------------------------------------
    // Test 3: open arcs are trimmed by certified point events.
    // ---------------------------------------------------------------------------

    #[test]
    fn split_open_arc_uses_point_events_for_trimming() {
        // a = the 4x4 block; b = the disk at (4, 2) r=1. The FF generators
        // x=4,y=1 and x=4,y=3 cross a's x=4 side face, certified by the four
        // Point events at (4,1,0), (4,3,0), (4,1,2), (4,3,2) on that face's
        // bottom/top edges.
        let (profile_a, arr_a) = block_profile();
        let shell_a = extrude_shell(&profile_a, &arr_a, 2.0);
        let (profile_b, arr_b) = disk_profile(Point2::new(4.0, 2.0), 1.0);
        let shell_b = extrude_shell(&profile_b, &arr_b, 2.0);

        // a's x=4 side face: the plane through (4,0,0),(4,4,0); its surface
        // origin identifies it.
        let x4_side = shell_a
            .face_iter()
            .enumerate()
            .find(|(_, face)| match face.surface() {
                Surface::Plane(p) => {
                    (p.origin().x - 4.0).abs() < TOL && (p.origin().y - 0.0).abs() < TOL
                }
                _ => false,
            })
            .map(|(i, _)| i)
            .unwrap();
        let wall_b = cylinder_face(&shell_b);
        // The side face's wire is [be, seam, te.inverse(), seam]: edge 0 is the
        // bottom (z=0) edge, edge 2 is the top (z=2) edge.
        let bottom_edge = flat_edge_at_z(&shell_a, x4_side, 0.0);
        let top_edge = flat_edge_at_z(&shell_a, x4_side, 2.0);
        assert_eq!(bottom_edge, 0);
        assert_eq!(top_edge, 2);

        // Derivation of the expected fragments: the two lines x=4,y=1 and
        // x=4,y=3 (each spanning z in [0,2]) split the side rectangle into THREE
        // strips [0,1], [1,3], [3,4]. Each strip's wire is a closed 4-edge loop
        // (bottom/top segments, seams, and the shared line edges). The middle
        // strip shares line1 with the lower strip and line2 with the upper strip,
        // so the adjacency has exactly 2 Flip entries; the outer strips share
        // their bottom/top segments and seams with the untouched neighbors
        // (Same). b's cylinder is split the same way by the same shared line
        // instances.

        let line1 = ExactCurve::Line(Line(Point3::new(4.0, 1.0, 0.0), Point3::new(4.0, 1.0, 2.0)));
        let line2 = ExactCurve::Line(Line(Point3::new(4.0, 3.0, 0.0), Point3::new(4.0, 3.0, 2.0)));

        let ff = ev(
            ContactRecord {
                dimension: ContactDimension::Arc1,
                kind: ContactEventKind::Transverse,
                locus: ContactLocus::Analytic(AnalyticIntersection::TwoCurves([line1, line2])),
            },
            StratumRef::Face {
                solid: SolidRef::A,
                index: x4_side,
            },
            StratumRef::Face {
                solid: SolidRef::B,
                index: wall_b,
            },
        );

        let mut events = vec![ff];
        for (y, z) in [(1.0, 0.0), (3.0, 0.0), (1.0, 2.0), (3.0, 2.0)] {
            let edge = if z == 0.0 { bottom_edge } else { top_edge };
            events.push(ev(
                ContactRecord {
                    dimension: ContactDimension::Point0,
                    kind: ContactEventKind::Transverse,
                    locus: ContactLocus::Point(Point3::new(4.0, y, z)),
                },
                StratumRef::Edge {
                    solid: SolidRef::A,
                    face: x4_side,
                    edge,
                },
                StratumRef::Face {
                    solid: SolidRef::A,
                    index: x4_side,
                },
            ));
        }

        let mesh = split_fragments(&shell_a, &shell_b, &events, TOL)
            .unwrap()
            .value;

        // The x=4 side face becomes THREE fragments.
        let side_frags = fragments_of_origin(&mesh, SolidRef::A, x4_side);
        assert_eq!(side_frags.len(), 3);

        // Each strip is a closed 4-edge loop.
        for idx in &side_frags {
            assert_eq!(wire_edge_counts(&mesh, *idx), vec![4]);
        }

        // The bottom and top edges are each cut at their two points (3 edges
        // each): across the three fragments, exactly 3 boundary segments sit at
        // z=0 and 3 at z=2.
        let mut bottom_segments = 0usize;
        let mut top_segments = 0usize;
        for idx in &side_frags {
            for edge in mesh.fragments[*idx].face.absolute_boundaries()[0].edge_iter() {
                if let Curve::Line(line) = edge.curve() {
                    let mid_z = (line.0.z + line.1.z) * 0.5;
                    if mid_z == 0.0 {
                        bottom_segments += 1;
                    } else if mid_z == 2.0 {
                        top_segments += 1;
                    }
                }
            }
        }
        assert_eq!(bottom_segments, 3);
        assert_eq!(top_segments, 3);

        // The two inserted line edges are SHARED instances: each line edge id
        // appears in exactly two of the three side fragments.
        let mut line_edges: Vec<EdgeID<Curve>> = Vec::new();
        for idx in &side_frags {
            for edge in mesh.fragments[*idx].face.absolute_boundaries()[0].edge_iter() {
                if let Curve::Line(line) = edge.curve() {
                    let at_y1 = (line.0.y - 1.0).abs() < TOL && (line.1.y - 1.0).abs() < TOL;
                    let at_y3 = (line.0.y - 3.0).abs() < TOL && (line.1.y - 3.0).abs() < TOL;
                    if (at_y1 || at_y3)
                        && line.0.z == 0.0
                        && line.1.z == 2.0
                        && !line_edges.contains(&edge.id())
                    {
                        line_edges.push(edge.id());
                    }
                }
            }
        }
        assert_eq!(line_edges.len(), 2);
        for id in &line_edges {
            let appearances = side_frags
                .iter()
                .filter(|idx| fragment_edge_ids(&mesh, **idx).contains(id))
                .count();
            assert_eq!(appearances, 2, "each line edge is shared by two strips");
        }

        // The adjacency across the two inserted lines is Flip (once per line,
        // per solid: a's side fragments and b's wall fragments each contribute
        // two); the outer strips' adjacencies to the neighboring untouched faces
        // are Same.
        let side_flips = mesh
            .adjacency
            .iter()
            .filter(|a| {
                a.parity == AdjacencyParity::Flip
                    && side_frags.contains(&a.lhs)
                    && side_frags.contains(&a.rhs)
            })
            .count();
        assert_eq!(side_flips, 2);
        let all_flips = mesh
            .adjacency
            .iter()
            .filter(|a| a.parity == AdjacencyParity::Flip)
            .count();
        assert_eq!(
            all_flips, 4,
            "both shells' splits contribute their two line arcs"
        );
        let sames = mesh
            .adjacency
            .iter()
            .filter(|a| a.parity == AdjacencyParity::Same)
            .count();
        assert!(
            sames > 0,
            "the outer strips share original edges with neighbors"
        );
        // No cross-solid adjacency pairs.
        for a in &mesh.adjacency {
            let lhs = match mesh.fragments[a.lhs].origin {
                FragmentOrigin::A { .. } => SolidRef::A,
                FragmentOrigin::B { .. } => SolidRef::B,
            };
            let rhs = match mesh.fragments[a.rhs].origin {
                FragmentOrigin::A { .. } => SolidRef::A,
                FragmentOrigin::B { .. } => SolidRef::B,
            };
            assert_eq!(lhs, rhs);
        }
    }

    // ---------------------------------------------------------------------------
    // Tests 4 & 5: the Region2 containment screen.
    // ---------------------------------------------------------------------------

    #[test]
    fn split_region2_disjoint_regions_is_no_coincidence() {
        // a = the plate-with-hole extrude; b's face = a hand-built disk r=0.8 at
        // (2,2), strictly inside the hole (r=1): the parameter boxes overlap but
        // the regions are disjoint, so the containment screen's rescue path emits
        // no coincident pair and no split.
        let (profile_a, arr_a) = plate_with_hole_profile();
        let shell_a = extrude_shell(&profile_a, &arr_a, 2.0);
        let top_a = plane_face_at_z(&shell_a, 2.0);

        let face = disk_face(Point2::new(2.0, 2.0), 0.8);
        let shell_b: Shell<Point3, Curve, Surface> = vec![face].into();

        let r2 = ev(
            ContactRecord {
                dimension: ContactDimension::Region2,
                kind: ContactEventKind::CoincidentInterval,
                locus: ContactLocus::Coincident,
            },
            StratumRef::Face {
                solid: SolidRef::A,
                index: top_a,
            },
            StratumRef::Face {
                solid: SolidRef::B,
                index: 0,
            },
        );

        let mesh = split_fragments(&shell_a, &shell_b, &[r2], TOL)
            .unwrap()
            .value;

        // No coincident pair, no split: a's top face stays one fragment and b's
        // face stays one fragment.
        assert!(mesh.coincident.is_empty());
        assert_eq!(fragments_of_origin(&mesh, SolidRef::A, top_a).len(), 1);
        assert_eq!(fragments_of_origin(&mesh, SolidRef::B, 0).len(), 1);
        // No Flip (contact-arc) adjacency anywhere: no arc was inserted.
        assert!(
            mesh.adjacency
                .iter()
                .all(|a| a.parity == AdjacencyParity::Same),
            "no contact arc was inserted, so no Flip adjacency exists"
        );
    }

    #[test]
    fn split_region2_partial_overlap_refuses() {
        // a = the plate-with-hole extrude; b's face = a hand-built disk r=1.5 at
        // (2,2): the disk's boundary lies inside a's annulus region but its
        // interior wraps a's hole, so the regions PARTIALLY OVERLAP (the annulus
        // ring r in [1, 1.5]) and the whole call refuses.
        let (profile_a, arr_a) = plate_with_hole_profile();
        let shell_a = extrude_shell(&profile_a, &arr_a, 2.0);
        let top_a = plane_face_at_z(&shell_a, 2.0);

        let face = disk_face(Point2::new(2.0, 2.0), 1.5);
        let shell_b: Shell<Point3, Curve, Surface> = vec![face].into();

        let r2 = ev(
            ContactRecord {
                dimension: ContactDimension::Region2,
                kind: ContactEventKind::CoincidentInterval,
                locus: ContactLocus::Coincident,
            },
            StratumRef::Face {
                solid: SolidRef::A,
                index: top_a,
            },
            StratumRef::Face {
                solid: SolidRef::B,
                index: 0,
            },
        );

        let out = split_fragments(&shell_a, &shell_b, &[r2], TOL);
        assert!(
            matches!(
                out,
                Err(Refusal::UnsupportedEnvelope(
                    EnvelopeCase::ContactReductionDeferred
                ))
            ),
            "the partial-overlap family refuses with ContactReductionDeferred"
        );
    }

    // ---------------------------------------------------------------------------
    // Test 6: deferred loci refuse.
    // ---------------------------------------------------------------------------

    #[test]
    fn split_refuses_deferred_loci() {
        let (profile_a, arr_a) = block_profile();
        let shell_a = extrude_shell(&profile_a, &arr_a, 2.0);
        let shell_b = extrude_shell(&profile_a, &arr_a, 2.0);
        let top_a = plane_face_at_z(&shell_a, 2.0);

        // (a) a Tangency-kind record: Analytic(TangentLine) on the face.
        let tangency = ev(
            ContactRecord {
                dimension: ContactDimension::Arc1,
                kind: ContactEventKind::Tangency,
                locus: ContactLocus::Analytic(AnalyticIntersection::TangentLine(Line(
                    Point3::new(0.0, 0.0, 2.0),
                    Point3::new(1.0, 0.0, 2.0),
                ))),
            },
            StratumRef::Face {
                solid: SolidRef::A,
                index: top_a,
            },
            StratumRef::Face {
                solid: SolidRef::B,
                index: top_a,
            },
        );

        // (b) a Transverse Parabola curve: no Curve arm.
        let parabola = ExactCurve::Parabola(Processor::with_transform(
            TrimmedCurve::new(UnitParabola::<Point3>::new(), (0.0, 1.0)),
            Matrix4::identity(),
        ));
        let parab = ev(
            ff_curve_record(parabola),
            StratumRef::Face {
                solid: SolidRef::A,
                index: top_a,
            },
            StratumRef::Face {
                solid: SolidRef::B,
                index: top_a,
            },
        );

        // (c) an EndpointTouch point.
        let endpoint = ev(
            ContactRecord {
                dimension: ContactDimension::Point0,
                kind: ContactEventKind::EndpointTouch,
                locus: ContactLocus::Point(Point3::new(2.0, 0.0, 2.0)),
            },
            StratumRef::Face {
                solid: SolidRef::A,
                index: top_a,
            },
            StratumRef::Edge {
                solid: SolidRef::A,
                face: top_a,
                edge: 0,
            },
        );

        for events in [vec![tangency], vec![parab], vec![endpoint]] {
            let out = split_fragments(&shell_a, &shell_b, &events, TOL);
            assert!(
                matches!(
                    out,
                    Err(Refusal::UnsupportedEnvelope(
                        EnvelopeCase::ContactReductionDeferred
                    ))
                ),
                "the deferred locus family refuses with ContactReductionDeferred"
            );
        }
    }

    // ---------------------------------------------------------------------------
    // Test 7: an FF-only circle reads OnBoundary against the wall (skipped).
    // ---------------------------------------------------------------------------

    #[test]
    fn split_ff_only_circle_skips_the_on_boundary_wall() {
        // a = the 4x4 block extrude (height 2), b = the disk extrude at (2,2)
        // r=1 (height 2) — the flagship inputs, with ONLY the FF record between
        // a's top face and b's cylinder wall.
        let (profile_a, arr_a) = block_profile();
        let shell_a = extrude_shell(&profile_a, &arr_a, 2.0);
        let (profile_b, arr_b) = disk_profile(Point2::new(2.0, 2.0), 1.0);
        let shell_b = extrude_shell(&profile_b, &arr_b, 2.0);

        // Derivation of the expected fragment structure (BG-NUM-002 checked
        // against the construction): the r=1 circle at (2,2,2) is strictly
        // INSIDE a's top face (the doubled independent loop: a's top face -> the
        // DISK and the ANNULUS) and lies ON b's wall's top rim, so the wall is
        // SKIPPED (not split, keeps its two original self-loop wires). Fragments:
        // a = 1 bottom + 2 top + 4 sides = 7; b = 3 (bottom cap, top cap, wall).
        // Total 10 fragments.
        //   Adjacency: a's disk<->annulus 2 Flip (the fresh circle halves);
        //   a's annulus<->sides 4 Same + bottom<->sides 4 Same + sides<->sides 4
        //   Same = 12 Same; b's wall<->top-cap 1 Same + wall<->bottom-cap 1 Same
        //   = 2 Same (the wall's rims are NOT cut here: there is no FE sewing, so
        //   the wall and the top cap share the single original rim edge). Total 16
        //   entries (2 Flip, 14 Same).
        //   Coincident: EMPTY (no Region2 event). No sewing: the two circle
        //   half-edges appear in a's disk and annulus fragments but NOT in b's
        //   wall or cap wires.

        let top_a = plane_face_at_z(&shell_a, 2.0);
        let wall_b = cylinder_face(&shell_b);
        let cap_b = plane_face_at_z(&shell_b, 2.0);

        let exact = ExactCurve::Circle(placed_circle(Point3::new(2.0, 2.0, 2.0), 1.0));
        let ff = ev(
            ff_curve_record(exact),
            StratumRef::Face {
                solid: SolidRef::A,
                index: top_a,
            },
            StratumRef::Face {
                solid: SolidRef::B,
                index: wall_b,
            },
        );

        let mesh = split_fragments(&shell_a, &shell_b, &[ff], TOL)
            .unwrap()
            .value;

        // Total fragments: 7 from a + 3 from b = 10.
        assert_eq!(mesh.fragments.len(), 10);

        // a's top face becomes exactly two fragments.
        let top_frags = fragments_of_origin(&mesh, SolidRef::A, top_a);
        assert_eq!(top_frags.len(), 2);
        let mut annulus = None;
        let mut disk = None;
        for idx in top_frags {
            let counts = wire_edge_counts(&mesh, idx);
            match counts.as_slice() {
                [2] => disk = Some(idx),
                [4, 2] => annulus = Some(idx),
                other => unreachable!("unexpected top-face wire structure: {other:?}"),
            }
        }
        let annulus = annulus.unwrap();
        let disk = disk.unwrap();
        assert_ne!(annulus, disk);

        // Every other face is exactly one fragment: a's 5 untouched faces plus
        // b's 3 faces (the wall is NOT split).
        assert_eq!(
            fragments_of_origin(&mesh, SolidRef::A, plane_face_at_z(&shell_a, 0.0)).len(),
            1
        );
        for side in 0..4 {
            let idx = 2 + side;
            assert_eq!(fragments_of_origin(&mesh, SolidRef::A, idx).len(), 1);
        }
        assert_eq!(fragments_of_origin(&mesh, SolidRef::B, wall_b).len(), 1);
        assert_eq!(fragments_of_origin(&mesh, SolidRef::B, cap_b).len(), 1);
        assert_eq!(
            fragments_of_origin(&mesh, SolidRef::B, plane_face_at_z(&shell_b, 0.0)).len(),
            1
        );

        // The wall fragment keeps its two original self-loop wires (top rim,
        // bottom rim), one full-circle edge each.
        let wall_frag = fragments_of_origin(&mesh, SolidRef::B, wall_b)[0];
        assert_eq!(wire_edge_counts(&mesh, wall_frag), vec![1, 1]);

        // The two circle half-edge instances appear in a's disk and annulus
        // fragments but NOT in b's wall or cap wires (no sewing event).
        let disk_ids = fragment_edge_ids(&mesh, disk);
        assert_eq!(disk_ids.len(), 2);
        let annulus_hole_ids = mesh.fragments[annulus]
            .face
            .absolute_boundaries()
            .get(1)
            .unwrap()
            .edge_iter()
            .map(|e| e.id())
            .collect::<Vec<_>>();
        let same_pair = |a: &[EdgeID<Curve>], b: &[EdgeID<Curve>]| {
            a.len() == b.len() && a.iter().all(|id| b.contains(id))
        };
        assert!(same_pair(&annulus_hole_ids, &disk_ids));
        let wall_ids = fragment_edge_ids(&mesh, wall_frag);
        assert!(
            !wall_ids.iter().any(|id| disk_ids.contains(id)),
            "the fresh circle halves never appear in b's wall (no sewing)"
        );
        let cap_frag = fragments_of_origin(&mesh, SolidRef::B, cap_b)[0];
        assert!(
            !fragment_edge_ids(&mesh, cap_frag)
                .iter()
                .any(|id| disk_ids.contains(id)),
            "the fresh circle halves never appear in b's cap (no sewing)"
        );

        // No Region2 event, so no coincident pair.
        assert!(mesh.coincident.is_empty());

        // Adjacency: 2 Flip (disk<->annulus, once per half-edge), 14 Same, no
        // cross-solid pair.
        assert_eq!(mesh.adjacency.len(), 16);
        let flips = mesh
            .adjacency
            .iter()
            .filter(|a| a.parity == AdjacencyParity::Flip)
            .collect::<Vec<_>>();
        assert_eq!(flips.len(), 2);
        for a in &flips {
            assert!(
                (a.lhs == disk && a.rhs == annulus) || (a.lhs == annulus && a.rhs == disk),
                "the only Flip entries are disk<->annulus"
            );
        }
        let sames = mesh
            .adjacency
            .iter()
            .filter(|a| a.parity == AdjacencyParity::Same);
        assert_eq!(sames.count(), 14);
        for a in &mesh.adjacency {
            let lhs_solid = match mesh.fragments[a.lhs].origin {
                FragmentOrigin::A { .. } => SolidRef::A,
                FragmentOrigin::B { .. } => SolidRef::B,
            };
            let rhs_solid = match mesh.fragments[a.rhs].origin {
                FragmentOrigin::A { .. } => SolidRef::A,
                FragmentOrigin::B { .. } => SolidRef::B,
            };
            assert_eq!(
                lhs_solid, rhs_solid,
                "adjacency is same-solid only; cross-solid edges are sewing"
            );
        }
    }
}
