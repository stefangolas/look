//! The rank-0 planar slice, widened to faces with holes.
//!
//! # What this module is
//!
//! [`super::planar_slice`] carries a *hole-free* planar face from source
//! evidence to a validated mesh. On the corpus that leaves 187 of the 209
//! legacy-failed planar candidates stopped at `multiple_bounds_or_holes`. This
//! module is the smallest sound extension that admits them: one authoritative
//! `FACE_OUTER_BOUND`, one or more ordinary `FACE_BOUND` inner loops, all
//! line- or polyline-bounded, all pairwise disjoint, every inner loop strictly
//! inside the outer one and mutually exterior.
//!
//! # What it recovers on `00009190`: nothing, and why that is the result
//!
//! Measured in shadow over all 1,873 multi-bound planar rank-0 candidates:
//!
//! ```text
//! unsupported_curve_representation [outer]   1737
//! unsupported_curve_representation [inner]    129
//! resolved                                      7
//! ```
//!
//! and over the 187-face target bucket specifically, **187 of 187 exit at
//! `unsupported_curve_representation` attributed to the outer bound**. The
//! seven faces that do resolve were all meshed by the legacy path already, so
//! the recovery gate correctly declines every one of them: this expansion
//! recovers zero faces.
//!
//! That is the honest measurement, and it relocates the backlog. The bound
//! *topology* of the target population is well within the admitted subset —
//! 176 of the 187 are one outer plus one inner — so the obstruction was never
//! holes. It is that the outer loops are built from arcs, and the first
//! milestone admits only lines and polylines. The next expansion for planar
//! faces is therefore **certified circular-arc curve witnesses**, not more
//! boundary topology; this module is what proves that, and it is already in
//! place for the arcs to flow through when they arrive.
//!
//! ```text
//! Step 0 source evidence
//!   -> Step 1 certified planar rank-0 ambient
//!   -> Step 2H regular source traversal of every bound
//!   -> Step 3H certified planar curve occurrences, per bound
//!   -> Steps 4-6H rank-0 lift, trivial deck, one-copy cover
//!   -> Step 7H per-loop Jordan proof
//!            + pairwise boundary disjointness
//!            + strict containment
//!   -> material region = outer disk minus the closed hole disks
//!   -> Step 8AH certified polygonal realization of every component
//!   -> Step 8BH constrained triangulation with holes
//!   -> final validity, including chi = 1 - h
//! ```
//!
//! # What it deliberately does not do
//!
//! It is not an arrangement engine. Nested holes, touching components,
//! crossings, overlaps, curved inner boundaries and multiple outer bounds are
//! each refused with their own named [`SliceExit`], because the histogram over
//! those refusals is the next expansion's specification. No geometric healing
//! happens anywhere: a face that would need a boundary moved to become
//! admissible is refused, not repaired.
//!
//! # Why source authority, and not signed area, decides which loop is outer
//!
//! A hole traversed with the same handedness as its outer loop is legal STEP.
//! Winding therefore cannot classify material, and this module never asks it
//! to: `FACE_OUTER_BOUND` standing — carried through
//! [`OuterBoundStanding`] — is the only thing consulted. Orientation is
//! retained solely to reproduce the source's handedness in the emitted
//! winding, exactly as the hole-free slice does.
//!
//! # Why a constrained Delaunay triangulation, where the hole-free slice ear
//! clips
//!
//! Ear clipping needs a single simple polygon. Merging holes into one requires
//! bridge edges, and a bridge is a *visibility* claim about the region that
//! would have to be proved before it could be trusted. A CDT needs no such
//! claim: every boundary segment goes in as a constraint, and the material
//! triangles are then selected by an exact representative-point test that is
//! only licensed *after* proving no triangle interior meets a boundary
//! component. Whatever the CDT does, [`final_validity_with_holes`] re-derives
//! every property from the emitted complex alone.
//!
//! # Three hazards this module is shaped around
//!
//! **Relative deck gauge between components.** Each loop is developed
//! separately, and for a *positive-rank* ambient that would be unsound: two
//! zero-holonomy loops each admit translation by `kg`, so developing them
//! independently and never solving their relative placement could put a real
//! hole outside the outer loop, or select a hole from the wrong quotient copy.
//! Here the ambient is certified **rank 0**: the deck group is trivial, there
//! is no generator, [`planar_slice::rank0_lift`] is the identity on
//! coordinates, and every component is projected by the *same*
//! [`PlaneSchema`] Gram solve at the same authoritative source-vertex
//! positions. There is no gauge freedom to solve, which is why independent
//! per-loop development is sound *here and only here*. A rank-1 extension of
//! holes must add a face-level relative-placement solve before reusing any of
//! this; it cannot inherit the argument.
//!
//! **Containment is not disjointness.** The material region's components are
//! emphatically *not* pairwise disjoint disks — every hole disk lies inside
//! the outer one, which is the whole point. What
//! [`certify_region_with_holes`] requires is disjointness of the *boundaries*
//! plus strict containment of each hole in the outer loop and mutual
//! exteriority among the holes. Requiring the outer and inner disks to be
//! disjoint would reject every well-formed face with a hole.
//!
//! **A centroid does not speak for a triangle.** A triangle can straddle a
//! hole boundary while its centroid sits in retained material, so centroid
//! classification alone would happily emit a triangle spanning a hole and then
//! declare the mesh valid. It is not load-bearing here. Every boundary segment
//! is a CDT constraint, and the battery independently establishes that the
//! mesh's boundary edge set *equals* the constraint set and that no mesh edge
//! crosses a constraint. A triangle spanning a hole fails both: its crossing
//! edge trips the second, and the swallowed boundary segments are missing from
//! the first.

use super::super::source_evidence::{BoundId, EdgeUseId, SourceBoundInput, SourceFaceInput};
use super::ambient::CertifiedAmbientLattice;
use super::planar_slice::{
    self, classify_segments, jordan_arrangement_of, lift_to_3d, on_segment, transversal,
    PlanarMesh, SegmentIntersection, SimpleJordanArrangement, SliceCategory, SliceExit, SliceStage,
    TriangulatedRegion,
};
use super::support::{CurveSchema, PlaneSchema};
use truck_geometry::prelude::{InnerSpace, Point2, Point3};
use truck_topology::compress::OuterBoundStanding;

type SliceResult<T> = Result<T, SliceExit>;

// ---------------------------------------------------------------------------
// Bound classification
// ---------------------------------------------------------------------------

/// A face's bounds, split by the authority the source declared.
///
/// The outer bound is *named* by [`OuterBoundStanding`], never inferred from
/// area, orientation, containment or source order.
#[derive(Debug, Clone)]
pub struct PlanarMultiBoundInput<'a> {
    /// The bound the source declared `FACE_OUTER_BOUND`.
    pub outer: &'a SourceBoundInput,
    /// Every other bound, in source order. Non-empty.
    pub inners: Vec<&'a SourceBoundInput>,
}

/// What [`classify_bounds`] concluded about a face's bound structure.
#[derive(Debug, Clone)]
pub enum MultiBoundEntry<'a> {
    /// Exactly one bound, and it is the authoritative outer one. This is the
    /// hole-free slice's population; running it here would duplicate that path
    /// rather than extend it.
    DelegateToHoleFreeSlice,
    /// One authoritative outer bound and at least one inner bound.
    MultiBound(PlanarMultiBoundInput<'a>),
}

/// Split a face's bounds into the authoritative outer one and the inner ones.
///
/// `OuterBoundStanding::Declared { declared_count: 1, bound_index }` is the
/// only admitted state. Having exactly one bound is *not* outer standing: a
/// `FACE_BOUND`-only face is legal STEP and its single loop is not thereby an
/// outer bound, so material selection has no ground to stand on.
pub fn classify_bounds<'a>(
    input: &'a SourceFaceInput,
    outer_bound: OuterBoundStanding,
) -> SliceResult<MultiBoundEntry<'a>> {
    let outer_index = match outer_bound {
        OuterBoundStanding::NotRetained | OuterBoundStanding::NoneDeclared => {
            return Err(SliceExit::MissingOuterBoundAuthority)
        }
        OuterBoundStanding::Declared {
            declared_count: 1,
            bound_index,
        } => bound_index as usize,
        OuterBoundStanding::Declared { .. } => return Err(SliceExit::MultipleOuterBoundsDeclared),
    };
    if outer_index >= input.bounds.len() {
        // The standing names a bound the evidence does not contain.
        return Err(SliceExit::MissingOuterBoundAuthority);
    }
    if input.bounds.len() == 1 {
        return Ok(MultiBoundEntry::DelegateToHoleFreeSlice);
    }
    let outer = &input.bounds[outer_index];
    let inners: Vec<&SourceBoundInput> = input
        .bounds
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != outer_index)
        .map(|(_, bound)| bound)
        .collect();
    // A degenerate evidence term cannot be traversed and cannot be proved
    // absent, so a face carrying one is outside this subset rather than a face
    // with one fewer hole. It may be a real collapsed `VERTEX_LOOP`, which a
    // plane cannot close, or it may be lost data; nothing here can tell.
    for bound in std::iter::once(outer).chain(inners.iter().copied()) {
        if matches!(
            bound,
            SourceBoundInput::DegenerateEvidenceUnavailable { .. }
        ) {
            return Err(match std::ptr::eq(bound, outer) {
                true => SliceExit::DegenerateTraversal,
                false => SliceExit::DegenerateInnerBound,
            });
        }
    }
    Ok(MultiBoundEntry::MultiBound(PlanarMultiBoundInput {
        outer,
        inners,
    }))
}

// ---------------------------------------------------------------------------
// Step 2H — traverse every bound independently
// ---------------------------------------------------------------------------

/// Step 2H's product: one closed regular traversal per bound.
#[derive(Debug, Clone)]
pub struct RegularPlanarMultiBoundTraversal {
    /// The authoritative outer bound's traversal.
    pub outer: planar_slice::RegularClosedTraversal,
    /// Each inner bound's traversal, in source order.
    pub inners: Vec<planar_slice::RegularClosedTraversal>,
}

/// Step 2H. Run the hole-free slice's per-bound traversal on every bound.
///
/// The only face-level obligation this stage adds is that no `EdgeUseId`
/// repeats *across* bounds. A repeated underlying `EdgeId` is not an error and
/// is not checked: one edge may legitimately be used by two bounds, and
/// conflating the two identities is exactly the mistake that would reject a
/// well-formed face.
pub fn regular_planar_multibound_traversal(
    bounds: &PlanarMultiBoundInput<'_>,
    curves: &mut impl FnMut(usize) -> CurveSchema,
) -> Result<RegularPlanarMultiBoundTraversal, (SliceExit, BoundRole)> {
    let outer = planar_slice::traverse_bound(bounds.outer, curves)
        .map_err(|exit| (exit, BoundRole::Outer))?;
    let mut inners = Vec::with_capacity(bounds.inners.len());
    for (position, inner) in bounds.inners.iter().enumerate() {
        inners.push(
            planar_slice::traverse_bound(inner, curves)
                .map_err(|exit| (exit, BoundRole::Inner(position)))?,
        );
    }

    let mut seen: Vec<EdgeUseId> = Vec::new();
    for (position, traversal) in std::iter::once(&outer).chain(inners.iter()).enumerate() {
        for occurrence in &traversal.occurrences {
            if seen.contains(&occurrence.edge_use) {
                return Err((
                    SliceExit::DuplicateEdgeUseId,
                    match position {
                        0 => BoundRole::Outer,
                        other => BoundRole::Inner(other - 1),
                    },
                ));
            }
            seen.push(occurrence.edge_use);
        }
    }

    Ok(RegularPlanarMultiBoundTraversal { outer, inners })
}

/// Which bound of a face an obstruction was found on.
///
/// Reported alongside the exit because "an inner bound has an unsupported
/// curve" and "the outer bound has one" are different facts about the face and
/// name different work. Collapsing them loses exactly the distinction the
/// expansion backlog is planned from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoundRole {
    /// The authoritative `FACE_OUTER_BOUND`.
    Outer,
    /// The inner bound at this position in source order.
    Inner(usize),
}

impl BoundRole {
    /// A short stable tag, for probe records.
    pub fn tag(self) -> &'static str {
        match self {
            Self::Outer => "outer",
            Self::Inner(_) => "inner",
        }
    }
}

// ---------------------------------------------------------------------------
// Step 7H — per-loop Jordan proof, pairwise disjointness, containment
// ---------------------------------------------------------------------------

/// One boundary component, proved to be a simple closed Jordan curve.
#[derive(Debug, Clone)]
pub struct BoundaryLoop {
    /// Which bound this loop realizes.
    pub bound: BoundId,
    /// The certified arrangement: the cycle and each segment's origin.
    pub arrangement: SimpleJordanArrangement,
    /// The cycle's signed area. Its *sign* is the source traversal's
    /// handedness in the plane's chart and carries no material meaning; its
    /// magnitude is the disk's area.
    pub signed_area: f64,
}

impl BoundaryLoop {
    /// The loop's vertex cycle.
    pub fn cycle(&self) -> &[Point2] {
        &self.arrangement.cycle
    }
}

/// How two distinct boundary components relate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentRelation {
    /// The boundaries share no point.
    Disjoint,
    /// They meet transversally.
    Cross,
    /// They meet without crossing.
    Touch,
    /// They share a positive-length segment.
    Overlap,
}

impl ComponentRelation {
    /// How strong a statement this relation makes, so that a pair related in
    /// more than one way is reported by its strongest.
    fn severity(self) -> u8 {
        match self {
            Self::Disjoint => 0,
            Self::Touch => 1,
            Self::Cross => 2,
            Self::Overlap => 3,
        }
    }
}

/// Classify what two loops' boundaries share, by exhaustive exact pairwise
/// segment classification.
///
/// The scan is complete rather than short-circuiting, and reports the *most
/// severe* relation found. Two loops sharing a whole edge also touch at that
/// edge's endpoints, so returning the first contact encountered would make the
/// reported reason depend on iteration order — and would report a shared edge
/// as a touch. The refusal is the same either way; the diagnostic is not, and
/// the diagnostic is what the next expansion is planned from.
///
/// `O(n*m)`, which this slice admits. No epsilon appears anywhere below
/// [`classify_segments`], so proximity alone can neither create nor remove a
/// contact.
/// Axis-aligned bounding box of a 2D segment for exact sweep-line pruning.
#[derive(Clone, Copy)]
struct SegBox {
    min_x: f64,
    max_x: f64,
    min_y: f64,
    max_y: f64,
    p0: Point2,
    p1: Point2,
    id: usize,
}

impl SegBox {
    #[inline]
    fn new(id: usize, p0: Point2, p1: Point2) -> Self {
        Self {
            min_x: p0.x.min(p1.x),
            max_x: p0.x.max(p1.x),
            min_y: p0.y.min(p1.y),
            max_y: p0.y.max(p1.y),
            p0,
            p1,
            id,
        }
    }

    #[inline]
    fn swapped_axes(self) -> Self {
        Self {
            min_x: self.min_y,
            max_x: self.max_y,
            min_y: self.min_x,
            max_y: self.max_x,
            p0: self.p0,
            p1: self.p1,
            id: self.id,
        }
    }

    #[inline]
    fn y_overlaps(self, other: Self) -> bool {
        !(self.max_y < other.min_y || other.max_y < self.min_y)
    }
}

/// Picks `true` to sweep along `y` instead of `x` when segments are relatively
/// narrower along `y` (preventing vertical strips at constant `x` from piling
/// into the active set).
fn prefer_y_sweep(a: &[SegBox], b: &[SegBox]) -> bool {
    let mut g_min_x = f64::INFINITY;
    let mut g_max_x = f64::NEG_INFINITY;
    let mut g_min_y = f64::INFINITY;
    let mut g_max_y = f64::NEG_INFINITY;
    let mut sum_dx = 0.0;
    let mut sum_dy = 0.0;
    for s in a.iter().chain(b.iter()) {
        g_min_x = g_min_x.min(s.min_x);
        g_max_x = g_max_x.max(s.max_x);
        g_min_y = g_min_y.min(s.min_y);
        g_max_y = g_max_y.max(s.max_y);
        sum_dx += s.max_x - s.min_x;
        sum_dy += s.max_y - s.min_y;
    }
    let span_x = (g_max_x - g_min_x).max(1.0e-30);
    let span_y = (g_max_y - g_min_y).max(1.0e-30);
    (sum_dy / span_y) < (sum_dx / span_x)
}

/// Exact interval sweep visiting every pair `(ea, eb)` with overlapping closed
/// 2D bounding boxes (mathematically identical to checking all pairs, since
/// disjoint closed AABBs cannot intersect). Dynamically selects `x` or `y` as
/// the sweep axis to avoid worst-case piling on vertical or horizontal strips.
fn sweep_two_segment_sets(
    mut a: Vec<SegBox>,
    mut b: Vec<SegBox>,
    mut visit: impl FnMut(&SegBox, &SegBox) -> bool,
) {
    if a.is_empty() || b.is_empty() {
        return;
    }
    if prefer_y_sweep(&a, &b) {
        for s in &mut a {
            *s = s.swapped_axes();
        }
        for s in &mut b {
            *s = s.swapped_axes();
        }
    }
    a.sort_by(|u, v| u.min_x.total_cmp(&v.min_x));
    b.sort_by(|u, v| u.min_x.total_cmp(&v.min_x));
    let mut active_b: Vec<usize> = Vec::new();
    let mut next_b = 0usize;
    for ea in &a {
        while next_b < b.len() && b[next_b].min_x <= ea.min_x {
            if b[next_b].max_x >= ea.min_x {
                active_b.push(next_b);
            }
            next_b += 1;
        }
        active_b.retain(|&jb| b[jb].max_x >= ea.min_x);
        for &jb in &active_b {
            let eb = &b[jb];
            if ea.y_overlaps(*eb) && !visit(ea, eb) {
                return;
            }
        }
        for eb in &b[next_b..] {
            if eb.min_x > ea.max_x {
                break;
            }
            if ea.y_overlaps(*eb) && !visit(ea, eb) {
                return;
            }
        }
    }
}

/// Classifies the pairwise geometric relationship between two closed 2D
/// boundary cycles (`Disjoint`, `Touch`, `Cross`, or `Overlap`).
pub fn classify_components(a: &[Point2], b: &[Point2]) -> ComponentRelation {
    let (n, m) = (a.len(), b.len());
    let segs_a: Vec<SegBox> = (0..n)
        .map(|i| SegBox::new(i, a[i], a[(i + 1) % n]))
        .collect();
    let segs_b: Vec<SegBox> = (0..m)
        .map(|j| SegBox::new(j, b[j], b[(j + 1) % m]))
        .collect();
    let mut worst = ComponentRelation::Disjoint;
    sweep_two_segment_sets(segs_a, segs_b, |ea, eb| {
        let relation = match classify_segments(ea.p0, ea.p1, eb.p0, eb.p1) {
            SegmentIntersection::Empty => return true,
            SegmentIntersection::Overlap => ComponentRelation::Overlap,
            SegmentIntersection::Point(_) => match transversal(ea.p0, ea.p1, eb.p0, eb.p1) {
                true => ComponentRelation::Cross,
                false => ComponentRelation::Touch,
            },
        };
        if relation.severity() > worst.severity() {
            worst = relation;
        }
        worst != ComponentRelation::Overlap
    });
    worst
}

/// Whether `p` lies strictly inside the simple closed polygon `cycle`.
///
/// `None` means `p` lies *on* the boundary, where "inside" has no answer. Every
/// caller must treat that as an undecided containment rather than picking a
/// side.
///
/// Exact. The parity count uses `robust::orient2d` for the side test rather
/// than an explicit intersection abscissa, so no division and no epsilon enters
/// and a vertex exactly at `p`'s height is handled by the half-open `>`
/// comparison rather than by perturbation.
pub fn point_strictly_inside(p: Point2, cycle: &[Point2]) -> Option<bool> {
    let n = cycle.len();
    // On-boundary first: the parity argument below is valid only off it.
    for i in 0..n {
        let (a, b) = (cycle[i], cycle[(i + 1) % n]);
        let d = robust::orient2d(
            robust::Coord { x: a.x, y: a.y },
            robust::Coord { x: b.x, y: b.y },
            robust::Coord { x: p.x, y: p.y },
        );
        if d == 0.0 && on_segment(a, b, p) {
            return None;
        }
        if !d.is_finite() {
            return None;
        }
    }
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (cycle[i], cycle[(i + 1) % n]);
        // The half-open crossing rule: exactly one of the two endpoints counts
        // as above, so a segment ending on the ray is counted once overall.
        if (a.y > p.y) == (b.y > p.y) {
            continue;
        }
        let d = robust::orient2d(
            robust::Coord { x: a.x, y: a.y },
            robust::Coord { x: b.x, y: b.y },
            robust::Coord { x: p.x, y: p.y },
        );
        // Upward segment: `p` is strictly left of it exactly when the crossing
        // lies to `p`'s right. Downward reverses both.
        let to_the_right = match b.y > a.y {
            true => d > 0.0,
            false => d < 0.0,
        };
        if to_the_right {
            inside = !inside;
        }
    }
    Some(inside)
}

/// The material region: the outer disk with the closed hole disks removed.
#[derive(Debug, Clone)]
pub struct PlanarRegionWithHolesCertificate {
    /// The authoritative outer boundary component.
    pub outer: BoundaryLoop,
    /// The inner boundary components, in source order.
    pub holes: Vec<BoundaryLoop>,
    /// `|outer area| - sum |hole area|`. Positive, by containment.
    pub material_area: f64,
}

/// Step 7H. Certify the arrangement of every boundary component.
///
/// Three obligations, in this order, because each licenses the next:
///
/// 1. every loop is individually a simple closed Jordan curve — already
///    discharged by the caller through the hole-free slice's own predicates;
/// 2. every *pair* of distinct components is disjoint;
/// 3. containment, decided by an exact point-in-polygon test.
///
/// Step 3 is licensed only by step 2: with the boundaries proved disjoint, all
/// of one loop lies strictly on one side of another, so *any* of its vertices
/// is a valid representative and no interior point has to be constructed.
pub fn certify_region_with_holes(
    outer: BoundaryLoop,
    holes: Vec<BoundaryLoop>,
) -> SliceResult<PlanarRegionWithHolesCertificate> {
    let all: Vec<&BoundaryLoop> = std::iter::once(&outer).chain(holes.iter()).collect();

    // 2. Pairwise boundary disjointness.
    for i in 0..all.len() {
        for j in (i + 1)..all.len() {
            match classify_components(all[i].cycle(), all[j].cycle()) {
                ComponentRelation::Disjoint => {}
                ComponentRelation::Cross => return Err(SliceExit::BoundaryComponentsCross),
                ComponentRelation::Touch => return Err(SliceExit::BoundaryComponentsTouch),
                ComponentRelation::Overlap => return Err(SliceExit::BoundaryComponentsOverlap),
            }
        }
    }

    // 3a. Every inner loop is strictly inside the authoritative outer loop.
    //     The source says it is a hole of this face; a loop outside the outer
    //     boundary contradicts that, so it is `Inconsistent` and not merely
    //     unsupported.
    for hole in &holes {
        match point_strictly_inside(hole.cycle()[0], outer.cycle()) {
            Some(true) => {}
            Some(false) => return Err(SliceExit::InnerBoundOutsideOuter),
            None => return Err(SliceExit::ContainmentUndecided),
        }
    }

    // 3b. Inner loops are mutually exterior. For two Jordan curves with
    //     disjoint boundaries, either one's interior contains the other or the
    //     interiors are disjoint, so refuting both containments settles it.
    for i in 0..holes.len() {
        for j in (i + 1)..holes.len() {
            for (a, b) in [(i, j), (j, i)] {
                match point_strictly_inside(holes[a].cycle()[0], holes[b].cycle()) {
                    Some(false) => {}
                    Some(true) => return Err(SliceExit::NestedHole),
                    None => return Err(SliceExit::ContainmentUndecided),
                }
            }
        }
    }

    let material_area =
        outer.signed_area.abs() - holes.iter().map(|hole| hole.signed_area.abs()).sum::<f64>();
    if !material_area.is_finite() || material_area <= 0.0 {
        // Containment proves this positive, so reaching here is a defect in
        // this module rather than a verdict about the face.
        return Err(SliceExit::MeshGeometryInvalid);
    }

    Ok(PlanarRegionWithHolesCertificate {
        outer,
        holes,
        material_area,
    })
}

// ---------------------------------------------------------------------------
// Step 8BH — constrained triangulation with holes
// ---------------------------------------------------------------------------

/// Where each vertex of the flattened complex came from.
#[derive(Debug, Clone)]
pub struct BoundaryComponentMap {
    /// `component[v]` is the index into `[outer] ++ holes` of the loop that
    /// contributed vertex `v`.
    pub component: Vec<usize>,
    /// The half-open index range each component occupies.
    pub ranges: Vec<(usize, usize)>,
}

/// Step 8BH. Triangulate the polygon-with-holes.
///
/// Every segment of every component goes in as a constraint. The CDT covers
/// the convex hull, so material selection is a separate, *licensed* step: the
/// triangles whose interiors meet no boundary component are classified by an
/// exact representative point, inside the outer loop and outside every hole.
///
/// The classification is licensed by the no-crossing proof that precedes it. A
/// triangle whose interior meets no constraint lies wholly inside or wholly
/// outside each Jordan curve, so its centroid decides for the whole triangle.
/// Without that proof a centroid test would be exactly the substitute for the
/// coverage obligation that Step 8B forbids.
pub fn triangulate_with_holes(
    certificate: &PlanarRegionWithHolesCertificate,
) -> SliceResult<(TriangulatedRegion, BoundaryComponentMap)> {
    run_triangulation_with_holes_cdt(certificate)
}

#[inline]
fn run_spade_cdt_shielded<T>(f: impl FnOnce() -> SliceResult<T>) -> SliceResult<T> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(res) => res,
        Err(_) => Err(SliceExit::TriangulationDidNotComplete),
    }
}

#[inline]
fn canonical_ccw_tri([a, b, c]: [usize; 3]) -> [usize; 3] {
    if b < a && b < c {
        [b, c, a]
    } else if c < a && c < b {
        [c, a, b]
    } else {
        [a, b, c]
    }
}

#[inline]
fn coord_cmp_2d(a: Point2, b: Point2) -> std::cmp::Ordering {
    a.x.total_cmp(&b.x).then_with(|| a.y.total_cmp(&b.y))
}

#[allow(clippy::type_complexity)]
fn run_canonical_spade_cdt(
    vertices: &mut Vec<Point2>,
    ranges: &[(usize, usize)],
    loops: &[&BoundaryLoop],
    interior: &[[f64; 2]],
    strict_errors: bool,
) -> SliceResult<(
    Vec<[usize; 3]>,
    std::collections::BTreeSet<(usize, usize)>,
    std::collections::BTreeSet<(usize, usize)>,
)> {
    use spade::{
        handles::FixedVertexHandle, ConstrainedDelaunayTriangulation, Point2 as SPoint2,
        PositionInTriangulation, Triangulation,
    };
    use std::collections::{BTreeMap, BTreeSet};

    let boundary_len = vertices.len();
    let mut material_dir: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut nonmaterial_dir: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut constraints: Vec<(usize, usize)> = Vec::new();
    for (comp_idx, &(start, end)) in ranges.iter().enumerate() {
        let count = end - start;
        let area = loops[comp_idx].signed_area;
        let forward_is_material = if comp_idx == 0 {
            area > 0.0
        } else {
            area < 0.0
        };
        for k in 0..count {
            let u = start + k;
            let v = start + (k + 1) % count;
            constraints.push((u, v));
            if forward_is_material {
                material_dir.insert((u, v));
                nonmaterial_dir.insert((v, u));
            } else {
                material_dir.insert((v, u));
                nonmaterial_dir.insert((u, v));
            }
        }
    }

    // Canonicalize N3 vertex, constraint, and interior point insertion order by
    // coordinate value so CDT output is invariant to loop rotation and hash seeds.
    let mut boundary_order: Vec<usize> = (0..boundary_len).collect();
    boundary_order.sort_by(|&a, &b| coord_cmp_2d(vertices[a], vertices[b]).then_with(|| a.cmp(&b)));

    let canonical_edge = |u: usize, v: usize| -> (usize, usize) {
        match coord_cmp_2d(vertices[u], vertices[v]) {
            std::cmp::Ordering::Less => (u, v),
            std::cmp::Ordering::Greater => (v, u),
            std::cmp::Ordering::Equal => (u.min(v), u.max(v)),
        }
    };
    constraints.sort_by(|&(u1, v1), &(u2, v2)| {
        let (a1, b1) = canonical_edge(u1, v1);
        let (a2, b2) = canonical_edge(u2, v2);
        coord_cmp_2d(vertices[a1], vertices[a2])
            .then_with(|| coord_cmp_2d(vertices[b1], vertices[b2]))
            .then_with(|| a1.cmp(&a2))
            .then_with(|| b1.cmp(&b2))
    });

    let mut interior_order: Vec<usize> = (0..interior.len()).collect();
    interior_order.sort_by(|&a, &b| {
        interior[a][0]
            .total_cmp(&interior[b][0])
            .then_with(|| interior[a][1].total_cmp(&interior[b][1]))
            .then_with(|| a.cmp(&b))
    });

    let inner_tris = run_spade_cdt_shielded(|| {
        let mut cdt: ConstrainedDelaunayTriangulation<SPoint2<f64>> =
            ConstrainedDelaunayTriangulation::new();
        let mut handles: Vec<Option<FixedVertexHandle>> = vec![None; boundary_len];
        let mut index_of: BTreeMap<usize, usize> = BTreeMap::new();
        for &orig_idx in &boundary_order {
            let point = vertices[orig_idx];
            // No `spade_round` and no proximity search: the formal path does not
            // move a coordinate to make a library accept it, and does not weld two
            // vertices it proved distinct. A coordinate the triangulator cannot
            // represent is a statement about the machine.
            let handle = cdt
                .insert(SPoint2::new(point.x, point.y))
                .map_err(|_| SliceExit::ExecutionBudgetExhausted)?;
            if index_of.insert(handle.index(), orig_idx).is_some() {
                return Err(SliceExit::MeshTopologyInvalid);
            }
            handles[orig_idx] = Some(handle);
        }

        for &(from, to) in &constraints {
            let (Some(ha), Some(hb)) = (handles[from], handles[to]) else {
                return Err(SliceExit::MeshTopologyInvalid);
            };
            if !cdt.can_add_constraint(ha, hb) {
                // The constraints were proved pairwise non-crossing and
                // non-overlapping, so a refusal contradicts a discharged
                // obligation.
                return Err(SliceExit::TriangulationDidNotComplete);
            }
            cdt.add_constraint(ha, hb);
        }

        for &orig_i in &interior_order {
            let [x, y] = interior[orig_i];
            if !(x.is_finite() && y.is_finite()) {
                continue;
            }
            let sp = SPoint2::new(x, y);
            let allowed = match cdt.locate(sp) {
                PositionInTriangulation::OnFace(_) => true,
                PositionInTriangulation::OnEdge(e) => !cdt.directed_edge(e).is_constraint_edge(),
                _ => false,
            };
            if !allowed {
                continue;
            }
            if let Ok(handle) = cdt.insert(sp) {
                if let std::collections::btree_map::Entry::Vacant(slot) =
                    index_of.entry(handle.index())
                {
                    let idx = boundary_len + orig_i;
                    if vertices.len() <= idx {
                        vertices.resize(idx + 1, Point2::new(0.0, 0.0));
                    }
                    vertices[idx] = Point2::new(x, y);
                    slot.insert(idx);
                }
            }
        }

        // Collect all inner CDT faces in strict CCW order with canonical rotation
        // and sorted triangle order.
        let mut inner_tris: Vec<[usize; 3]> = Vec::new();
        for face in cdt.inner_faces() {
            let corners = face.vertices();
            let mut indices = [0usize; 3];
            for (slot, corner) in corners.iter().enumerate() {
                indices[slot] = *index_of
                    .get(&corner.fix().index())
                    .ok_or(SliceExit::MeshTopologyInvalid)?;
            }
            let [a, b, c] = indices;
            if a == b || b == c || a == c {
                if strict_errors {
                    return Err(SliceExit::MeshTopologyInvalid);
                }
                continue;
            }
            let (pa, pb, pc) = (vertices[a], vertices[b], vertices[c]);
            let orient = robust::orient2d(
                robust::Coord { x: pa.x, y: pa.y },
                robust::Coord { x: pb.x, y: pb.y },
                robust::Coord { x: pc.x, y: pc.y },
            );
            if orient == 0.0 || !orient.is_finite() {
                if strict_errors {
                    return Err(SliceExit::MeshGeometryInvalid);
                }
                continue;
            }
            let ccw = if orient > 0.0 { [a, b, c] } else { [a, c, b] };
            inner_tris.push(canonical_ccw_tri(ccw));
        }
        inner_tris.sort_unstable();
        Ok(inner_tris)
    })?;

    Ok((inner_tris, material_dir, nonmaterial_dir))
}

fn run_triangulation_with_holes_cdt(
    certificate: &PlanarRegionWithHolesCertificate,
) -> SliceResult<(TriangulatedRegion, BoundaryComponentMap)> {
    // Flatten every component's cycle into one vertex table. Indices are never
    // merged by proximity: pairwise disjointness and per-loop simplicity have
    // already proved every vertex distinct.
    let mut vertices: Vec<Point2> = Vec::new();
    let mut component: Vec<usize> = Vec::new();
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let loops: Vec<&BoundaryLoop> = std::iter::once(&certificate.outer)
        .chain(certificate.holes.iter())
        .collect();
    for (index, boundary) in loops.iter().enumerate() {
        let start = vertices.len();
        for point in boundary.cycle() {
            vertices.push(*point);
            component.push(index);
        }
        ranges.push((start, vertices.len()));
    }

    let (inner_tris, material_dir, nonmaterial_dir) =
        run_canonical_spade_cdt(&mut vertices, &ranges, &loops, &[], true)?;

    let mut label: Vec<Option<bool>> = vec![None; inner_tris.len()];
    let mut unconstrained: std::collections::BTreeMap<(usize, usize), Vec<usize>> =
        std::collections::BTreeMap::new();
    let mut queue: std::collections::VecDeque<usize> = std::collections::VecDeque::new();

    for (fi, &[a, b, c]) in inner_tris.iter().enumerate() {
        for (u, v) in [(a, b), (b, c), (c, a)] {
            if material_dir.contains(&(u, v)) {
                match label[fi] {
                    None => {
                        label[fi] = Some(true);
                        queue.push_back(fi);
                    }
                    Some(true) => {}
                    Some(false) => return Err(SliceExit::MeshTopologyInvalid),
                }
            } else if nonmaterial_dir.contains(&(u, v)) {
                match label[fi] {
                    None => {
                        label[fi] = Some(false);
                        queue.push_back(fi);
                    }
                    Some(false) => {}
                    Some(true) => return Err(SliceExit::MeshTopologyInvalid),
                }
            } else {
                unconstrained
                    .entry((u.min(v), u.max(v)))
                    .or_default()
                    .push(fi);
            }
        }
    }

    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); inner_tris.len()];
    for faces_on_edge in unconstrained.values() {
        if faces_on_edge.len() == 2 {
            let (f0, f1) = (faces_on_edge[0], faces_on_edge[1]);
            adj[f0].push(f1);
            adj[f1].push(f0);
        }
    }
    while let Some(fi) = queue.pop_front() {
        let Some(cur_label) = label[fi] else {
            continue;
        };
        for &nb in &adj[fi] {
            match label[nb] {
                None => {
                    label[nb] = Some(cur_label);
                    queue.push_back(nb);
                }
                Some(existing) if existing == cur_label => {}
                Some(_) => return Err(SliceExit::MeshTopologyInvalid),
            }
        }
    }

    let mut triangles: Vec<[usize; 3]> = Vec::new();
    for (fi, &tri) in inner_tris.iter().enumerate() {
        let material = match label[fi] {
            Some(m) => m,
            None => {
                // Fallback for any isolated pocket not touching a constraint.
                let [a, b, c] = tri;
                let (pa, pb, pc) = (vertices[a], vertices[b], vertices[c]);
                let mut m = match triangle_strictly_inside_loop(pa, pb, pc, &certificate.outer) {
                    Some(inside) => inside,
                    None => return Err(SliceExit::ContainmentUndecided),
                };
                for hole in &certificate.holes {
                    match triangle_strictly_inside_loop(pa, pb, pc, hole) {
                        Some(true) => m = false,
                        Some(false) => {}
                        None => return Err(SliceExit::ContainmentUndecided),
                    }
                }
                m
            }
        };
        if material {
            triangles.push(tri);
        }
    }
    if triangles.is_empty() {
        return Err(SliceExit::TriangulationDidNotComplete);
    }

    Ok((
        TriangulatedRegion {
            vertices,
            triangles,
        },
        BoundaryComponentMap { component, ranges },
    ))
}

// ---------------------------------------------------------------------------
// Final validity, with holes
// ---------------------------------------------------------------------------

/// The result of the multi-boundary final validity battery.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HoleFinalValidityReport {
    /// Triangles retained.
    pub triangles: usize,
    /// Vertices in the complex.
    pub vertices: usize,
    /// Distinct undirected edges.
    pub edges: usize,
    /// Boundary edges: exactly one incident triangle.
    pub boundary_edges: usize,
    /// Internal edges: exactly two.
    pub internal_edges: usize,
    /// Boundary cycles found. Must be `holes + 1`.
    pub boundary_cycles: usize,
    /// `V - E + T`. Must be `1 - holes`.
    pub euler_characteristic: isize,
    /// `|sum of triangle areas - material area|`.
    pub area_residual: f64,
}

/// The final validity battery for a polygon-with-holes complex.
///
/// Every predicate is a check on the emitted complex. None reads how it was
/// produced, and the coverage claim is *not* carried by area alone: the
/// boundary-edge set, the boundary-cycle decomposition and the Euler count are
/// each established independently, and area closes the remaining gap only once
/// they have.
pub fn final_validity_with_holes(
    mesh: &TriangulatedRegion,
    map: &BoundaryComponentMap,
    certificate: &PlanarRegionWithHolesCertificate,
) -> SliceResult<HoleFinalValidityReport> {
    use std::collections::{BTreeMap, BTreeSet};

    let n = mesh.vertices.len();
    let holes = certificate.holes.len();

    // 1. No degenerate or repeated triangle.
    for [a, b, c] in &mesh.triangles {
        if a == b || b == c || a == c {
            return Err(SliceExit::MeshTopologyInvalid);
        }
        let orientation = robust::orient2d(
            robust::Coord {
                x: mesh.vertices[*a].x,
                y: mesh.vertices[*a].y,
            },
            robust::Coord {
                x: mesh.vertices[*b].x,
                y: mesh.vertices[*b].y,
            },
            robust::Coord {
                x: mesh.vertices[*c].x,
                y: mesh.vertices[*c].y,
            },
        );
        if orientation == 0.0 || !orientation.is_finite() {
            return Err(SliceExit::MeshGeometryInvalid);
        }
    }
    let mut sorted: Vec<[usize; 3]> = mesh
        .triangles
        .iter()
        .map(|[a, b, c]| {
            let mut t = [*a, *b, *c];
            t.sort_unstable();
            t
        })
        .collect();
    sorted.sort_unstable();
    if sorted.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(SliceExit::MeshTopologyInvalid);
    }

    // 2. Every source polygon vertex is represented.
    let mut seen = vec![false; n];
    for triangle in &mesh.triangles {
        for index in triangle {
            seen[*index] = true;
        }
    }
    if seen.iter().any(|present| !present) {
        return Err(SliceExit::MeshTopologyInvalid);
    }

    // 3. Edge incidence. Three incident triangles is a nonmanifold complex.
    let mut incidence: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for [a, b, c] in &mesh.triangles {
        for (p, q) in [(*a, *b), (*b, *c), (*c, *a)] {
            *incidence.entry((p.min(q), p.max(q))).or_insert(0) += 1;
        }
    }
    if incidence.values().any(|count| *count > 2) {
        return Err(SliceExit::MeshTopologyInvalid);
    }
    let boundary_edges: BTreeSet<(usize, usize)> = incidence
        .iter()
        .filter(|(_, count)| **count == 1)
        .map(|(edge, _)| *edge)
        .collect();
    let internal_edges = incidence.values().filter(|count| **count == 2).count();

    // 4. The mesh boundary is exactly the union of the component cycles. This
    //    is what establishes both "every boundary segment is represented" and
    //    "no boundary segment the source did not declare was invented".
    let mut expected: BTreeSet<(usize, usize)> = BTreeSet::new();
    for (start, end) in &map.ranges {
        let count = end - start;
        for k in 0..count {
            let (i, j) = (start + k, start + (k + 1) % count);
            expected.insert((i.min(j), i.max(j)));
        }
    }
    if boundary_edges != expected {
        return Err(SliceExit::MeshBoundaryMismatch);
    }

    // 5. No triangle edge crosses a boundary constraint. Every constraint is
    //    itself a mesh edge by (4), so this rules out a retained triangle
    //    straddling a component — the fact that licensed the representative
    //    point test, re-derived here from the complex rather than trusted.
    let constraint_boxes: Vec<SegBox> = expected
        .iter()
        .enumerate()
        .map(|(idx, (i, j))| SegBox::new(idx, mesh.vertices[*i], mesh.vertices[*j]))
        .collect();
    let mesh_edge_boxes: Vec<SegBox> = incidence
        .keys()
        .enumerate()
        .map(|(idx, edge)| SegBox::new(idx, mesh.vertices[edge.0], mesh.vertices[edge.1]))
        .collect();
    let mut crossing_err: Option<SliceExit> = None;
    sweep_two_segment_sets(mesh_edge_boxes, constraint_boxes, |em, ec| {
        let (p, q) = (em.p0, em.p1);
        let (a, b) = (ec.p0, ec.p1);
        match classify_segments(p, q, a, b) {
            SegmentIntersection::Empty => true,
            SegmentIntersection::Point(point) => {
                let endpoint = point == p || point == q;
                let on_constraint = point == a || point == b;
                if !(endpoint && on_constraint) {
                    crossing_err = Some(SliceExit::TriangleCrossesBoundaryConstraint);
                    return false;
                }
                true
            }
            SegmentIntersection::Overlap => {
                let same = (p == a && q == b) || (p == b && q == a);
                if !same {
                    crossing_err = Some(SliceExit::TriangleCrossesBoundaryConstraint);
                    return false;
                }
                true
            }
        }
    });
    if let Some(err) = crossing_err {
        return Err(err);
    }

    // 6. Connected, across internal edges.
    if !dual_graph_is_connected(mesh, &incidence) {
        return Err(SliceExit::MeshTopologyInvalid);
    }

    // 7. Exactly `h + 1` boundary cycles, each the complete vertex set of one
    //    declared component.
    let cycles = boundary_cycle_partition(&boundary_edges)?;
    if cycles.len() != holes + 1 {
        return Err(SliceExit::BoundaryCycleCountMismatch);
    }
    let mut matched = vec![false; map.ranges.len()];
    for cycle in &cycles {
        let component = map.component[cycle[0]];
        if cycle.iter().any(|v| map.component[*v] != component) {
            return Err(SliceExit::BoundaryCycleCountMismatch);
        }
        let (start, end) = map.ranges[component];
        if cycle.len() != end - start {
            return Err(SliceExit::BoundaryCycleCountMismatch);
        }
        if matched[component] {
            return Err(SliceExit::BoundaryCycleCountMismatch);
        }
        matched[component] = true;
    }
    if matched.iter().any(|hit| !hit) {
        return Err(SliceExit::BoundaryCycleCountMismatch);
    }

    // 8. Euler characteristic of a disk with `h` holes.
    let edges = incidence.len();
    let euler = n as isize - edges as isize + mesh.triangles.len() as isize;
    if euler != 1 - holes as isize {
        return Err(SliceExit::MeshTopologyInvalid);
    }

    // 9. No retained triangle lies outside `outer` or inside any `hole`,
    //    re-derived independently of the selection that produced the complex.
    //    By Steps (4), (5), and (6) the open mesh interior is connected and no
    //    mesh edge crosses any boundary curve, so the entire connected complex
    //    lies on one side of `outer`: verifying the largest-area triangle
    //    (falling back through remaining triangles if undecided) settles
    //    `outer` in O(n). For each hole, only triangles whose bounding box
    //    overlaps the hole's bounding box can lie inside it.
    if !mesh.triangles.is_empty() {
        let mut by_area: Vec<(f64, usize)> = mesh
            .triangles
            .iter()
            .enumerate()
            .map(|(idx, [a, b, c])| {
                let (pa, pb, pc) = (mesh.vertices[*a], mesh.vertices[*b], mesh.vertices[*c]);
                let area2 = ((pb.x - pa.x) * (pc.y - pa.y) - (pc.x - pa.x) * (pb.y - pa.y)).abs();
                (area2, idx)
            })
            .collect();
        by_area.sort_by(|u, v| v.0.total_cmp(&u.0));
        let mut outer_decided = false;
        for &(_, idx) in &by_area {
            let [a, b, c] = mesh.triangles[idx];
            let (pa, pb, pc) = (mesh.vertices[a], mesh.vertices[b], mesh.vertices[c]);
            match triangle_strictly_inside_loop(pa, pb, pc, &certificate.outer) {
                Some(true) => {
                    outer_decided = true;
                    break;
                }
                Some(false) => return Err(SliceExit::MeshGeometryInvalid),
                None => {}
            }
        }
        if !outer_decided {
            return Err(SliceExit::ContainmentUndecided);
        }
    }
    if !certificate.holes.is_empty() {
        let hole_boxes: Vec<(f64, f64, f64, f64)> = certificate
            .holes
            .iter()
            .map(|hole| {
                let mut min_x = f64::INFINITY;
                let mut max_x = f64::NEG_INFINITY;
                let mut min_y = f64::INFINITY;
                let mut max_y = f64::NEG_INFINITY;
                for p in hole.cycle() {
                    min_x = min_x.min(p.x);
                    max_x = max_x.max(p.x);
                    min_y = min_y.min(p.y);
                    max_y = max_y.max(p.y);
                }
                (min_x, max_x, min_y, max_y)
            })
            .collect();
        for [a, b, c] in &mesh.triangles {
            let (pa, pb, pc) = (mesh.vertices[*a], mesh.vertices[*b], mesh.vertices[*c]);
            let t_min_x = pa.x.min(pb.x).min(pc.x);
            let t_max_x = pa.x.max(pb.x).max(pc.x);
            let t_min_y = pa.y.min(pb.y).min(pc.y);
            let t_max_y = pa.y.max(pb.y).max(pc.y);
            for (hole, &(h_min_x, h_max_x, h_min_y, h_max_y)) in
                certificate.holes.iter().zip(hole_boxes.iter())
            {
                if t_max_x < h_min_x || h_max_x < t_min_x || t_max_y < h_min_y || h_max_y < t_min_y
                {
                    continue;
                }
                match triangle_strictly_inside_loop(pa, pb, pc, hole) {
                    Some(false) => {}
                    Some(true) => return Err(SliceExit::MeshGeometryInvalid),
                    None => return Err(SliceExit::ContainmentUndecided),
                }
            }
        }
    }

    // 10. Coverage. With the boundary set, the cycle decomposition, the Euler
    //     count and connectivity already established, the area identity closes
    //     the remaining possibility: a complex satisfying all of them cannot
    //     overlap itself without leaving a gap, nor leave a gap without a
    //     boundary edge (4) would have rejected.
    let mesh_area: f64 = mesh
        .triangles
        .iter()
        .map(|[a, b, c]| {
            let (a, b, c) = (mesh.vertices[*a], mesh.vertices[*b], mesh.vertices[*c]);
            ((b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y)).abs() / 2.0
        })
        .sum();
    let area_residual = (mesh_area - certificate.material_area).abs();
    if !(area_residual <= certificate.material_area * 1e-9) {
        return Err(SliceExit::MeshGeometryInvalid);
    }

    Ok(HoleFinalValidityReport {
        triangles: mesh.triangles.len(),
        vertices: n,
        edges,
        boundary_edges: boundary_edges.len(),
        internal_edges,
        boundary_cycles: cycles.len(),
        euler_characteristic: euler,
        area_residual,
    })
}

/// Decompose a boundary edge set into vertex cycles.
///
/// Every vertex must have degree exactly two in the boundary graph; anything
/// else is a pinched or branching boundary and is refused rather than walked
/// past.
fn boundary_cycle_partition(
    boundary_edges: &std::collections::BTreeSet<(usize, usize)>,
) -> SliceResult<Vec<Vec<usize>>> {
    use std::collections::{BTreeMap, BTreeSet};
    let mut adjacency: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (a, b) in boundary_edges {
        adjacency.entry(*a).or_default().push(*b);
        adjacency.entry(*b).or_default().push(*a);
    }
    if adjacency.values().any(|neighbours| neighbours.len() != 2) {
        return Err(SliceExit::BoundaryCycleCountMismatch);
    }
    let mut visited: BTreeSet<usize> = BTreeSet::new();
    let mut cycles = Vec::new();
    let starts: Vec<usize> = adjacency.keys().copied().collect();
    for start in starts {
        if visited.contains(&start) {
            continue;
        }
        let mut cycle = vec![start];
        visited.insert(start);
        let mut previous = start;
        let mut current = adjacency[&start][0];
        while current != start {
            if !visited.insert(current) {
                return Err(SliceExit::BoundaryCycleCountMismatch);
            }
            cycle.push(current);
            let neighbours = &adjacency[&current];
            let next = match neighbours[0] == previous {
                true => neighbours[1],
                false => neighbours[0],
            };
            previous = current;
            current = next;
        }
        cycles.push(cycle);
    }
    Ok(cycles)
}

fn dual_graph_is_connected(
    mesh: &TriangulatedRegion,
    incidence: &std::collections::BTreeMap<(usize, usize), usize>,
) -> bool {
    use std::collections::BTreeMap;
    if mesh.triangles.is_empty() {
        return false;
    }
    let mut by_edge: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (index, [a, b, c]) in mesh.triangles.iter().enumerate() {
        for (p, q) in [(*a, *b), (*b, *c), (*c, *a)] {
            by_edge.entry((p.min(q), p.max(q))).or_default().push(index);
        }
    }
    let mut visited = vec![false; mesh.triangles.len()];
    let mut stack = vec![0usize];
    visited[0] = true;
    while let Some(current) = stack.pop() {
        let [a, b, c] = mesh.triangles[current];
        for (p, q) in [(a, b), (b, c), (c, a)] {
            let key = (p.min(q), p.max(q));
            if incidence.get(&key) != Some(&2) {
                continue;
            }
            for neighbour in by_edge.get(&key).into_iter().flatten() {
                if !visited[*neighbour] {
                    visited[*neighbour] = true;
                    stack.push(*neighbour);
                }
            }
        }
    }
    visited.into_iter().all(|seen| seen)
}

// ---------------------------------------------------------------------------
// Orchestration
// ---------------------------------------------------------------------------

/// Everything one face's run of the holes slice established.
#[derive(Debug, Clone)]
pub struct HoleSliceRecord {
    /// The furthest stage reached.
    pub stage: SliceStage,
    /// The semantic category of the result.
    pub category: SliceCategory,
    /// The exact exit reason, when the face did not complete.
    pub exit: Option<SliceExit>,
    /// Whether the face delegated to the hole-free slice.
    pub delegated: bool,
    /// How many bounds the face declared.
    pub bound_count: usize,
    /// How many of them are inner bounds under the authoritative outer one.
    pub inner_bound_count: usize,
    /// Edge uses per bound, outer first, when traversal resolved.
    pub edge_uses_per_bound: Vec<usize>,
    /// Polygon vertices per bound, outer first, when the loops were certified.
    pub polygon_vertices_per_bound: Vec<usize>,
    /// The curve representations met, as tags, deduplicated.
    pub curve_representations: Vec<&'static str>,
    /// Which bound the obstruction was found on, when it is attributable to
    /// one. `None` for face-level obstructions and for a completed face.
    pub obstruction_bound: Option<BoundRole>,
    /// The final validity report, when the face completed.
    pub validity: Option<HoleFinalValidityReport>,
    /// The 3D triangles, when the face completed. The recovery gate's payload.
    pub mesh: Option<PlanarMesh>,
}

impl HoleSliceRecord {
    fn new(bound_count: usize) -> Self {
        Self {
            stage: SliceStage::NotAttempted,
            category: SliceCategory::Unresolved,
            exit: None,
            delegated: false,
            bound_count,
            inner_bound_count: 0,
            edge_uses_per_bound: Vec::new(),
            polygon_vertices_per_bound: Vec::new(),
            curve_representations: Vec::new(),
            obstruction_bound: None,
            validity: None,
            mesh: None,
        }
    }

    fn exited(mut self, stage: SliceStage, exit: SliceExit) -> Self {
        self.stage = stage;
        self.category = exit.category();
        self.exit = Some(exit);
        self
    }
}

/// Run the complete planar-holes slice for one face.
///
/// A face with no inner bounds returns `delegated`, having attempted nothing:
/// it belongs to [`super::planar_slice`], and running both paths on it would
/// make two modules answerable for one population.
#[allow(clippy::too_many_arguments)]
pub fn run_planar_holes_slice(
    input: &SourceFaceInput,
    plane: &PlaneSchema,
    lattice: &CertifiedAmbientLattice,
    outer_bound: OuterBoundStanding,
    curve_of: &mut impl FnMut(usize) -> CurveSchema,
    vertex_position: &impl Fn(super::super::source_evidence::SourceVertexKey) -> Option<Point3>,
    tolerance: f64,
) -> HoleSliceRecord {
    let mut record = HoleSliceRecord::new(input.bounds.len());

    if !matches!(lattice, CertifiedAmbientLattice::Rank0(_)) {
        return record.exited(SliceStage::NotAttempted, SliceExit::NotRank0);
    }
    record.stage = SliceStage::AmbientRank0;

    // Read before Step 2H, for the reason [`super::planar_slice::run_planar_slice`]
    // gives: a face refused for its curve family must be able to say which
    // family, and the traversal it would have read them from does not exist.
    for edge_use in input.edge_uses() {
        let tag = curve_of(edge_use.source_edge_index).tag();
        if !record.curve_representations.contains(&tag) {
            record.curve_representations.push(tag);
        }
    }

    let bounds = match classify_bounds(input, outer_bound) {
        Ok(MultiBoundEntry::DelegateToHoleFreeSlice) => {
            record.delegated = true;
            return record;
        }
        Ok(MultiBoundEntry::MultiBound(bounds)) => bounds,
        Err(exit) => return record.exited(SliceStage::AmbientRank0, exit),
    };
    record.inner_bound_count = bounds.inners.len();

    // Step 2H.
    let traversal = match regular_planar_multibound_traversal(&bounds, curve_of) {
        Ok(traversal) => traversal,
        Err((exit, role)) => {
            record.obstruction_bound = Some(role);
            return record.exited(SliceStage::AmbientRank0, exit);
        }
    };
    let all_traversals: Vec<&planar_slice::RegularClosedTraversal> =
        std::iter::once(&traversal.outer)
            .chain(traversal.inners.iter())
            .collect();
    for one in &all_traversals {
        record.edge_uses_per_bound.push(one.occurrences.len());
        for occurrence in &one.occurrences {
            let tag = occurrence.curve.tag();
            if !record.curve_representations.contains(&tag) {
                record.curve_representations.push(tag);
            }
        }
    }
    record.stage = SliceStage::RegularTraversal;

    // Steps 3H to 7H, per loop. Every loop runs the identical hole-free
    // machinery; the multi-bound obligations come after.
    let mut loops: Vec<BoundaryLoop> = Vec::with_capacity(all_traversals.len());
    for (position, one) in all_traversals.iter().enumerate() {
        let role = match position {
            0 => BoundRole::Outer,
            other => BoundRole::Inner(other - 1),
        };
        record.obstruction_bound = Some(role);
        let planar =
            match planar_slice::certified_planar_curves(one, plane, vertex_position, tolerance) {
                Ok(planar) => planar,
                Err(exit) => return record.exited(SliceStage::RegularTraversal, exit),
            };
        let developed = match planar_slice::rank0_lift(lattice, planar) {
            Ok(developed) => developed,
            Err(exit) => return record.exited(SliceStage::PlanarCurves, exit),
        };
        if let Err(exit) = planar_slice::trivial_deck_solution(&developed) {
            return record.exited(SliceStage::DevelopedBoundary, exit);
        }
        if let Err(exit) = planar_slice::one_copy_working_cover(&developed) {
            return record.exited(SliceStage::DeckSolution, exit);
        }
        // Step 8AH's certificate, taken per loop before any pairwise claim: the
        // polygon may stand in for the source boundary only where the
        // approximation error is exactly zero.
        if !developed.approximation_is_exact() {
            return record.exited(
                SliceStage::WorkingCover,
                SliceExit::PolygonalizationCertificateUnavailable,
            );
        }
        let arrangement = match jordan_arrangement_of(&developed.occurrences) {
            Ok(arrangement) => arrangement,
            Err(exit) => return record.exited(SliceStage::WorkingCover, exit),
        };
        let signed_area = signed_area(&arrangement.cycle);
        if !signed_area.is_finite() || signed_area == 0.0 {
            return record.exited(SliceStage::WorkingCover, SliceExit::MeshGeometryInvalid);
        }
        record
            .polygon_vertices_per_bound
            .push(arrangement.cycle.len());
        loops.push(BoundaryLoop {
            bound: one.bound,
            arrangement,
            signed_area,
        });
    }
    record.stage = SliceStage::JordanArrangement;

    // Step 7H's multi-bound obligations.
    let outer_loop = loops.remove(0);
    let outer_clockwise = outer_loop.signed_area < 0.0;
    let certificate = match certify_region_with_holes(outer_loop, loops) {
        Ok(certificate) => certificate,
        Err(exit) => return record.exited(SliceStage::JordanArrangement, exit),
    };
    // Material selection and Step 8A's certificate are settled together here:
    // the region is the outer disk minus the closed hole disks, and the
    // per-loop exactness guard above already discharged the polygonalization
    // obligation for every component.
    record.stage = SliceStage::PolygonalRegion;

    // Step 8BH.
    let (mesh, map) = match triangulate_with_holes(&certificate) {
        Ok(product) => product,
        Err(exit) => return record.exited(SliceStage::PolygonalRegion, exit),
    };
    record.stage = SliceStage::Triangulation;

    let validity = match final_validity_with_holes(&mesh, &map, &certificate) {
        Ok(validity) => validity,
        Err(exit) => return record.exited(SliceStage::Triangulation, exit),
    };
    let positions = match lift_to_3d(&mesh, plane) {
        Ok(positions) => positions,
        Err(exit) => return record.exited(SliceStage::Triangulation, exit),
    };
    record.validity = Some(validity);

    // Restore the source traversal's handedness, as the hole-free slice does.
    // The CDT emits counter-clockwise triangles; a face whose declared outer
    // loop runs clockwise in the plane's chart must not be silently
    // reoriented. Winding and normal flip together, so they stay consistent.
    let triangles = match outer_clockwise {
        false => mesh.triangles,
        true => mesh
            .triangles
            .into_iter()
            .map(|[a, b, c]| [c, b, a])
            .collect(),
    };
    let chart_normal = {
        let normal = plane.u_axis().cross(plane.v_axis()).normalize();
        match outer_clockwise {
            false => normal,
            true => -normal,
        }
    };
    record.mesh = Some(PlanarMesh {
        positions,
        triangles,
        chart_normal,
    });
    record.stage = SliceStage::FinalValidity;
    record.category = SliceCategory::Resolved;
    record
}

/// Exact containment predicate for a non-degenerate triangle `(pa, pb, pc)`
/// whose boundary is already proved not to cross `boundary.cycle()`.
///
/// First tests the triangle centroid ONLY after verifying with exact
/// `robust::orient2d` that the rounded f64 centroid actually lies strictly
/// inside `(pa, pb, pc)`. For near-collinear slivers where the f64 centroid
/// rounds onto or outside an edge, decides containment purely via exact
/// Shewchuk `robust::orient2d` predicates (an off-boundary vertex, a shared
/// boundary edge's third vertex, or the exact interior angular sector at a
/// shared vertex along a chord).
fn triangle_strictly_inside_loop(
    pa: Point2,
    pb: Point2,
    pc: Point2,
    boundary: &BoundaryLoop,
) -> Option<bool> {
    let orient = |u: Point2, v: Point2, w: Point2| {
        robust::orient2d(
            robust::Coord { x: u.x, y: u.y },
            robust::Coord { x: v.x, y: v.y },
            robust::Coord { x: w.x, y: w.y },
        )
    };
    let tri_orient = orient(pa, pb, pc);
    if tri_orient == 0.0 || !tri_orient.is_finite() {
        return None;
    }

    let cycle = boundary.cycle();
    let centroid = Point2::new((pa.x + pb.x + pc.x) / 3.0, (pa.y + pb.y + pc.y) / 3.0);
    if centroid.x.is_finite()
        && centroid.y.is_finite()
        && orient(pa, pb, centroid) * tri_orient > 0.0
        && orient(pb, pc, centroid) * tri_orient > 0.0
        && orient(pc, pa, centroid) * tri_orient > 0.0
    {
        if let Some(ans) = point_strictly_inside(centroid, cycle) {
            return Some(ans);
        }
    }

    // Any triangle vertex strictly off `cycle` shares the triangle interior's side
    // because the triangle does not cross `cycle`.
    for v in [pa, pb, pc] {
        if let Some(ans) = point_strictly_inside(v, cycle) {
            return Some(ans);
        }
    }

    // All three vertices lie on `cycle`: locate their exact cycle indices.
    let n = cycle.len();
    let ia = cycle.iter().position(|&p| p == pa)?;
    let ib = cycle.iter().position(|&p| p == pb)?;
    let ic = cycle.iter().position(|&p| p == pc)?;

    // If the triangle shares a cycle edge `(u -> v)`, its third vertex `w`
    // decides interior vs exterior with zero division.
    for (u_idx, v_idx, w) in [(ia, ib, pc), (ib, ic, pa), (ic, ia, pb)] {
        if (u_idx + 1) % n == v_idx {
            let side = orient(cycle[u_idx], cycle[v_idx], w);
            if side != 0.0 && side.is_finite() {
                return Some(side * boundary.signed_area > 0.0);
            }
        } else if (v_idx + 1) % n == u_idx {
            let side = orient(cycle[v_idx], cycle[u_idx], w);
            if side != 0.0 && side.is_finite() {
                return Some(side * boundary.signed_area > 0.0);
            }
        }
    }

    // Pure chord triangle: all three vertices are non-adjacent vertices of `cycle`.
    // Test whether the chord `cycle[ia] -> pb` enters the interior angular sector
    // of the CCW-oriented boundary at `cycle[ia]`.
    let (prev, next) = if boundary.signed_area > 0.0 {
        (cycle[(ia + n - 1) % n], cycle[(ia + 1) % n])
    } else {
        (cycle[(ia + 1) % n], cycle[(ia + n - 1) % n])
    };
    let curr = cycle[ia];
    let turn = orient(prev, curr, next);
    let left_in = orient(prev, curr, pb) > 0.0;
    let left_out = orient(curr, next, pb) > 0.0;
    if turn >= 0.0 {
        Some(left_in && left_out)
    } else {
        Some(left_in || left_out)
    }
}

/// Twice the signed area of a closed polygon, halved. Shoelace.
fn signed_area(cycle: &[Point2]) -> f64 {
    let n = cycle.len();
    let mut total = 0.0;
    for i in 0..n {
        let p = cycle[i];
        let q = cycle[(i + 1) % n];
        total += p.x * q.y - q.x * p.y;
    }
    total / 2.0
}

// ---------------------------------------------------------------------------
// Pure 2D multi-loop CDT entry point (shared with truck-shapeops / truck123d)
// ---------------------------------------------------------------------------

/// Result of [`triangulate_polygon_with_holes_2d`].
///
/// Triangle vertex indices refer to the flattened vertex array
/// `[outer[0..], holes[0][0..], holes[1][0..], ...]` and preserve the input
/// winding of `outer`.
#[derive(Debug, Clone)]
pub struct PolygonWithHoles2d {
    /// Emitted triangles in `outer`'s traversal winding.
    pub triangles: Vec<[usize; 3]>,
    /// Independent validity report (`euler_characteristic == 1 - holes.len()`).
    pub validity: HoleFinalValidityReport,
}

/// Proves a raw 2D vertex cycle is a simple closed Jordan polygon without
/// duplicates, zero-length edges, self-crossings, or self-overlaps.
fn build_boundary_loop_2d(bound_id: usize, raw: &[[f64; 2]]) -> SliceResult<BoundaryLoop> {
    let n = raw.len();
    if n < 3 {
        return Err(SliceExit::DegenerateTraversal);
    }
    let mut cycle = Vec::with_capacity(n);
    for &[x, y] in raw {
        if !(x.is_finite() && y.is_finite()) {
            return Err(SliceExit::MeshGeometryInvalid);
        }
        cycle.push(Point2::new(x, y));
    }
    let mut segs: Vec<SegBox> = Vec::with_capacity(n);
    for i in 0..n {
        let a = cycle[i];
        let b = cycle[(i + 1) % n];
        if a == b {
            return Err(SliceExit::DegenerateTraversal);
        }
        segs.push(SegBox::new(i, a, b));
    }
    if prefer_y_sweep(&segs, &[]) {
        for s in &mut segs {
            *s = s.swapped_axes();
        }
    }
    segs.sort_by(|u, v| u.min_x.total_cmp(&v.min_x));
    let mut active: Vec<usize> = Vec::new();
    for cur_idx in 0..n {
        let cur = segs[cur_idx];
        active.retain(|&prev_idx| segs[prev_idx].max_x >= cur.min_x);
        for &prev_idx in &active {
            let prev = segs[prev_idx];
            if !cur.y_overlaps(prev) {
                continue;
            }
            let (i, j) = (prev.id.min(cur.id), prev.id.max(cur.id));
            let adjacent = j == i + 1 || (i == 0 && j + 1 == n);
            let (a, b) = (cycle[i], cycle[(i + 1) % n]);
            let (c, d) = (cycle[j], cycle[(j + 1) % n]);
            match classify_segments(a, b, c, d) {
                SegmentIntersection::Empty => {}
                SegmentIntersection::Overlap => {
                    return Err(SliceExit::BoundaryComponentsOverlap);
                }
                SegmentIntersection::Point(pt) => {
                    if adjacent {
                        let shared = if j == i + 1 { b } else { a };
                        if pt != shared {
                            return Err(SliceExit::BoundaryComponentsCross);
                        }
                    } else {
                        return Err(SliceExit::BoundaryComponentsCross);
                    }
                }
            }
        }
        active.push(cur_idx);
    }
    let area = signed_area(&cycle);
    if !area.is_finite() || area == 0.0 {
        return Err(SliceExit::MeshGeometryInvalid);
    }
    Ok(BoundaryLoop {
        bound: BoundId(bound_id),
        arrangement: SimpleJordanArrangement {
            cycle,
            segment_origin: Vec::new(),
        },
        signed_area: area,
    })
}

/// Certifies a 2D simple polygon with zero or more disjoint interior holes,
/// triangulates it with `spade` CDT, and validates the emitted complex via
/// [`final_validity_with_holes`] (including `chi = 1 - holes.len()`).
///
/// The returned triangle vertex indices reference the flattened vertex order
/// `[outer..., hole_0..., hole_1...]` and preserve `outer`'s traversal winding.
pub fn triangulate_polygon_with_holes_2d(
    outer: &[[f64; 2]],
    holes: &[&[[f64; 2]]],
) -> SliceResult<PolygonWithHoles2d> {
    let outer_loop = build_boundary_loop_2d(0, outer)?;
    let outer_clockwise = outer_loop.signed_area < 0.0;
    let mut hole_loops = Vec::with_capacity(holes.len());
    for (idx, hole) in holes.iter().enumerate() {
        hole_loops.push(build_boundary_loop_2d(idx + 1, hole)?);
    }
    let certificate = certify_region_with_holes(outer_loop, hole_loops)?;
    let (mesh, map) = triangulate_with_holes(&certificate)?;
    let validity = final_validity_with_holes(&mesh, &map, &certificate)?;
    let triangles = match outer_clockwise {
        false => mesh.triangles,
        true => mesh
            .triangles
            .into_iter()
            .map(|[a, b, c]| [c, b, a])
            .collect(),
    };
    Ok(PolygonWithHoles2d {
        triangles,
        validity,
    })
}

/// Constrained Delaunay triangulation of a 2D polygon with optional holes and
/// extra interior Steiner points (`[outer..., hole_0..., ..., interior...]`).
///
/// Every boundary edge stays an intact CDT constraint; any interior point that
/// would land on a constrained boundary edge, duplicate an existing vertex, or
/// fall outside the certified region is safely skipped so shared topological
/// boundaries across adjacent faces remain crack-free.
pub fn triangulate_polygon_with_holes_and_points_2d(
    outer: &[[f64; 2]],
    holes: &[&[[f64; 2]]],
    interior: &[[f64; 2]],
) -> SliceResult<Vec<[usize; 3]>> {
    if interior.is_empty() {
        return triangulate_polygon_with_holes_2d(outer, holes).map(|r| r.triangles);
    }

    let outer_loop = build_boundary_loop_2d(0, outer)?;
    let outer_clockwise = outer_loop.signed_area < 0.0;
    let mut hole_loops = Vec::with_capacity(holes.len());
    for (idx, hole) in holes.iter().enumerate() {
        hole_loops.push(build_boundary_loop_2d(idx + 1, hole)?);
    }
    let certificate = certify_region_with_holes(outer_loop, hole_loops)?;

    let mut vertices: Vec<Point2> = Vec::new();
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let loops: Vec<&BoundaryLoop> = std::iter::once(&certificate.outer)
        .chain(certificate.holes.iter())
        .collect();
    for boundary in &loops {
        let start = vertices.len();
        for point in boundary.cycle() {
            vertices.push(*point);
        }
        ranges.push((start, vertices.len()));
    }

    let (inner_tris, material_dir, nonmaterial_dir) =
        run_canonical_spade_cdt(&mut vertices, &ranges, &loops, interior, false)?;

    let mut label: Vec<Option<bool>> = vec![None; inner_tris.len()];
    let mut unconstrained: std::collections::BTreeMap<(usize, usize), Vec<usize>> =
        std::collections::BTreeMap::new();
    let mut queue: std::collections::VecDeque<usize> = std::collections::VecDeque::new();

    for (fi, &[a, b, c]) in inner_tris.iter().enumerate() {
        for (u, v) in [(a, b), (b, c), (c, a)] {
            if material_dir.contains(&(u, v)) {
                if label[fi].is_none() {
                    label[fi] = Some(true);
                    queue.push_back(fi);
                }
            } else if nonmaterial_dir.contains(&(u, v)) {
                if label[fi].is_none() {
                    label[fi] = Some(false);
                    queue.push_back(fi);
                }
            } else {
                let key = if u < v { (u, v) } else { (v, u) };
                unconstrained.entry(key).or_default().push(fi);
            }
        }
    }
    while let Some(fi) = queue.pop_front() {
        let Some(flag) = label[fi] else {
            continue;
        };
        let [a, b, c] = inner_tris[fi];
        for (u, v) in [(a, b), (b, c), (c, a)] {
            if material_dir.contains(&(u, v)) || nonmaterial_dir.contains(&(u, v)) {
                continue;
            }
            let key = if u < v { (u, v) } else { (v, u) };
            if let Some(adj) = unconstrained.get(&key) {
                for &nbr in adj {
                    if label[nbr].is_none() {
                        label[nbr] = Some(flag);
                        queue.push_back(nbr);
                    }
                }
            }
        }
    }

    let mut out = Vec::new();
    for (fi, tri) in inner_tris.into_iter().enumerate() {
        if label[fi] == Some(true) {
            out.push(if outer_clockwise {
                [tri[2], tri[1], tri[0]]
            } else {
                tri
            });
        }
    }
    if out.is_empty() {
        return Err(SliceExit::TriangulationDidNotComplete);
    }
    Ok(out)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod n3_spade_tests {
    use super::*;

    fn canonical_triangle_coords(pts: &[[f64; 2]], tris: &[[usize; 3]]) -> Vec<[[u64; 2]; 3]> {
        let mut out: Vec<[[u64; 2]; 3]> = tris
            .iter()
            .map(|&[a, b, c]| {
                let tri = [
                    [pts[a][0].to_bits(), pts[a][1].to_bits()],
                    [pts[b][0].to_bits(), pts[b][1].to_bits()],
                    [pts[c][0].to_bits(), pts[c][1].to_bits()],
                ];
                let min_pos = if tri[1] < tri[0] && tri[1] < tri[2] {
                    1
                } else if tri[2] < tri[0] && tri[2] < tri[1] {
                    2
                } else {
                    0
                };
                [tri[min_pos], tri[(min_pos + 1) % 3], tri[(min_pos + 2) % 3]]
            })
            .collect();
        out.sort_unstable();
        out
    }

    #[test]
    fn spade_panic_shield_returns_typed_error_instead_of_unwinding() {
        let res: SliceResult<Vec<[usize; 3]>> = run_spade_cdt_shielded(|| {
            panic!("simulated spade CDT panic");
        });
        assert_eq!(res, Err(SliceExit::TriangulationDidNotComplete));
    }

    #[test]
    fn n3_canonical_spade_cdt_is_invariant_under_loop_rotation_and_permutation() {
        let outer = [
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, 10.0],
            [5.0, 10.0],
            [0.0, 10.0],
        ];
        let hole_a = [[2.0, 2.0], [2.0, 4.0], [4.0, 4.0], [4.0, 2.0]];
        let hole_b = [[6.0, 6.0], [6.0, 8.0], [8.0, 8.0], [8.0, 6.0]];
        let interior = [[1.0, 5.0], [5.0, 5.0], [9.0, 2.0], [3.0, 7.0]];

        let base_holes =
            triangulate_polygon_with_holes_2d(&outer, &[&hole_a, &hole_b]).expect("base holes");
        let base_pts: Vec<[f64; 2]> = outer
            .iter()
            .chain(hole_a.iter())
            .chain(hole_b.iter())
            .copied()
            .collect();
        let base_tris = canonical_triangle_coords(&base_pts, &base_holes.triangles);

        let mut rot_outer = outer.to_vec();
        rot_outer.rotate_left(2);
        let mut rot_a = hole_a.to_vec();
        rot_a.rotate_left(1);
        let mut rot_b = hole_b.to_vec();
        rot_b.rotate_left(3);
        let perm_holes = triangulate_polygon_with_holes_2d(&rot_outer, &[&rot_b, &rot_a])
            .expect("permuted holes");
        let perm_pts: Vec<[f64; 2]> = rot_outer
            .iter()
            .chain(rot_b.iter())
            .chain(rot_a.iter())
            .copied()
            .collect();
        let perm_tris = canonical_triangle_coords(&perm_pts, &perm_holes.triangles);
        assert_eq!(base_tris, perm_tris);

        let base_steiner =
            triangulate_polygon_with_holes_and_points_2d(&outer, &[&hole_a, &hole_b], &interior)
                .expect("base steiner");
        let base_steiner_pts: Vec<[f64; 2]> =
            base_pts.iter().chain(interior.iter()).copied().collect();
        let base_steiner_tris = canonical_triangle_coords(&base_steiner_pts, &base_steiner);

        let rev_interior = [interior[3], interior[1], interior[2], interior[0]];
        let perm_steiner = triangulate_polygon_with_holes_and_points_2d(
            &rot_outer,
            &[&rot_b, &rot_a],
            &rev_interior,
        )
        .expect("permuted steiner");
        let perm_steiner_pts: Vec<[f64; 2]> = perm_pts
            .iter()
            .chain(rev_interior.iter())
            .copied()
            .collect();
        let perm_steiner_tris = canonical_triangle_coords(&perm_steiner_pts, &perm_steiner);
        assert_eq!(base_steiner_tris, perm_steiner_tris);
    }
}
