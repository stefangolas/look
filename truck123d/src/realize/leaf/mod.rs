#![deny(dead_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! R1-leaf: build a closed, oriented leaf solid from a recipe and its folded
//! placement (`realize.yaml`).
//!
//! The leaf's topology `K` is AUTHORED, never inferred: every edge is
//! constructed once and referenced by both incident faces (D7 identity, not a
//! coordinate tolerance), and every family body returns that authored `K`
//! together with its Euler characteristic and a closed-form volume bracket.
//! [`check_leaf`] is the one independent postcondition checker for all
//! families: it rebuilds `K` from the recipe, verifies it is closed and
//! consistently oriented (each edge used exactly twice, once in each
//! direction), computes the Euler characteristic and the signed volume,
//! compares membership of authored probe points against the recipe's own
//! membership, and pins the built witness (the content digest of `K`) back to
//! the `LeafSolid` the producer returned.
//!
//! The families live in their own files (`analytic`, `lathe`, `prism`,
//! `member`, `fillet`); the shared edge/face representation, the profile
//! revolve/extrude carriers and the ear-clipping cap triangulator live here so
//! the family files carry only their authored adjacency. No file performs any
//! distance-based interning: edge identity is the unordered vertex-index pair.

use std::collections::HashMap;

use truck_epistemics::realize::{
    Backing, Cause, CauseInfo, ClaimVerdict, Evidence, Reason, RefusalKind, Violation,
};

use crate::csg::{Placement, Recipe};

mod analytic;
mod fillet;
pub mod guided_loft;
mod lathe;
pub(crate) use lathe::chord_fit_error as lathe_chord_fit_error;
pub(crate) use lathe::display_triangles as lathe_display_triangles;
mod loft;
mod member;
pub mod offset2d;
mod polyhedron;
mod prism;
mod reconcile;
mod tube;

pub use truck_shapeops::boolean::nary::LeafSolid;
use truck_shapeops::boolean::nary::carrier_bspline::RationalPatch;
use truck_shapeops::boolean::nary::{
    CarrierClass, CarrierId, CarrierProjection, LeafBoundary, LeafFaceInput, RationalNet,
};

/// A point in the part-local frame.
pub(crate) type P3 = [f64; 3];

/// The carrier class of one authored edge (kept as data; RZ-40 classifies the
/// rational/conic fallbacks later). Identity itself is the edge object, never
/// the carrier coordinates.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum EdgeGeom {
    /// A straight segment (`Line`).
    Line,
    /// A circle/arc of the revolve (a meridian or a ring).
    Circle,
    /// A conic section carried by the recorded rational data.
    Conic,
    /// An interpolating-spline profile edge (rational-fallback carrier data).
    Spline,
}

/// One authored edge: its two vertex ids and its carrier class.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AuthoredEdge {
    pub(crate) v0: usize,
    pub(crate) v1: usize,
    pub(crate) geom: EdgeGeom,
}

/// One directed use of an edge inside a face loop. `forward` is true when the
/// loop traverses the edge in its stored `v0 -> v1` direction.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HalfEdge {
    pub(crate) edge: usize,
    pub(crate) forward: bool,
}

/// One authored face: its id, its outer closed loop of half-edges, and any
/// interior hole loops (opposite orientation to `loop_`).
#[derive(Clone, Debug)]
pub(crate) struct Face {
    pub(crate) id: u32,
    pub(crate) loop_: Vec<HalfEdge>,
    pub(crate) holes: Vec<Vec<HalfEdge>>,
}

/// One split of a recorded profile run (RZ-37): the original run's index and
/// the parameter at which the run is divided. The split is a REFERENCED
/// parameter, never a materialized control point: the recorded run plus this
/// parameter is the complete authored identity of the refinement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SplitParameter {
    /// The recorded run index (edge order within the station).
    pub(crate) run: usize,
    /// The run-local parameter in `(0, 1)`, measured by the pre-registered
    /// parameter rule (polar angle for star-shaped closed sections, arc length
    /// otherwise).
    pub(crate) t: f64,
}

/// The recorded correspondence choices of one station (RZ-37): the cyclic
/// seam-origin shift and every referenced insertion. These are authored
/// identity data, not a second copy of the curve.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CorrespondenceRecord {
    /// The station index (station 0 is the reference and never shifts).
    pub(crate) station: usize,
    /// The chosen dense-point shift relative to the predecessor station.
    pub(crate) shift: usize,
    /// Every referenced run split applied to this station, in application order.
    pub(crate) insertions: Vec<SplitParameter>,
}

/// The authored boundary representation of one leaf. Vertices, edges and faces
/// are stored once; faces reference edges by index, so two faces that share an
/// edge share the SAME edge object (D7 identity).
#[derive(Clone, Debug, Default)]
pub(crate) struct AuthoredK {
    vertices: Vec<P3>,
    edges: Vec<AuthoredEdge>,
    faces: Vec<Face>,
    /// The authored rational control net of each face, aligned with `faces`.
    /// Only families whose recipe data determines a net fill these in (loft
    /// bands from exact line carriers); a spline recorded only as interpolation
    /// samples leaves `None`, and R2 names that missing field (D9).
    nets: Vec<Option<RationalNet>>,
    /// Optional smooth carrier strip tag `(carrier_id, projection)`
    /// aligned with `faces` (M1). Pure grouping metadata; excluded from `digest`
    /// so leaf identity hashes stay unchanged.
    carrier_tags: Vec<Option<(u32, CarrierProjection)>>,
    registry: HashMap<(usize, usize), usize>,
    next_face: u32,
    station_reversals: Vec<bool>,
    run_reversals: Vec<bool>,
    reconcile: bool,
    reconciliation_fired: bool,
    correspondence: Vec<CorrespondenceRecord>,
}

impl AuthoredK {
    /// Adds a vertex and returns its id.
    pub(crate) fn vertex(&mut self, p: P3) -> usize {
        self.vertices.push(p);
        self.vertices.len() - 1
    }

    pub(crate) fn vertex_count(&self) -> usize {
        self.vertices.len()
    }

    /// Interns an undirected edge by its unordered vertex-index pair. This is
    /// identity by construction, not a coordinate search: a shared edge is the
    /// same object regardless of how either face walks it.
    pub(crate) fn edge(&mut self, a: usize, b: usize, geom: EdgeGeom) -> usize {
        let key = if a <= b { (a, b) } else { (b, a) };
        if let Some(&e) = self.registry.get(&key) {
            return e;
        }
        let e = self.edges.len();
        self.edges.push(AuthoredEdge {
            v0: key.0,
            v1: key.1,
            geom,
        });
        self.registry.insert(key, e);
        e
    }

    /// Records the P-AuthoredIdentity flag of one station (RZ-35): `true` when
    /// the recipe-to-K authoring reversed that station's vertex order to match
    /// its predecessor. The flag is authored data, not a materialized curve;
    /// it is recorded in station order and read back by the evaluator.
    pub(crate) fn record_station_reversal(&mut self, reversed: bool) {
        self.station_reversals.push(reversed);
    }

    /// The recorded station flags, in station order.
    #[cfg(test)]
    pub(crate) fn station_reversals(&self) -> &[bool] {
        &self.station_reversals
    }

    /// Records the per-run reverse flags of one station ring (RZ-36): `true`
    /// when a recorded run's traversal was reversed so that it chains from the
    /// running ring end. Like the station flags these are authored identity
    /// data, not a materialized curve.
    pub(crate) fn record_run_reversals(&mut self, reversals: &[bool]) {
        self.run_reversals.extend_from_slice(reversals);
    }

    /// The recorded run flags, in station/run order.
    #[cfg(test)]
    pub(crate) fn run_reversals(&self) -> &[bool] {
        &self.run_reversals
    }

    /// Records the RZ-37 compatibility flag and whether reconciliation actually
    /// fired. `reconcile = false` is the author-declaration path: seams are
    /// honored verbatim and no correspondence record is authored.
    pub(crate) fn record_reconciliation(&mut self, reconcile: bool, fired: bool) {
        self.reconcile = reconcile;
        self.reconciliation_fired = fired;
    }

    /// Records one station's chosen seam shift and referenced insertions.
    pub(crate) fn record_correspondence(&mut self, record: CorrespondenceRecord) {
        self.correspondence.push(record);
    }

    /// The recorded compatibility flag (RZ-37).
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn reconcile_flag(&self) -> bool {
        self.reconcile
    }

    /// Whether RZ-37 reconciliation changed the authored correspondence.
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn reconciliation_fired(&self) -> bool {
        self.reconciliation_fired
    }

    /// The recorded correspondence choices, in station order.
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn correspondence(&self) -> &[CorrespondenceRecord] {
        &self.correspondence
    }

    /// Adds a face from a vertex-index loop and the carrier class of each loop
    /// edge (edge `i` runs from `verts[i]` to `verts[i+1]`). A loop shorter
    /// than three vertices, or one with a repeated consecutive vertex, is
    /// dropped (a degenerate face is not authored).
    pub(crate) fn face(&mut self, verts: &[usize], geoms: &[EdgeGeom]) {
        self.face_with_net(verts, geoms, None);
    }

    /// Adds a face together with its authored rational control net (RZ-39). The
    /// net rides beside the face's polygon loop; `None` records that the
    /// recipe data determines no net for this face. A dropped degenerate face
    /// records no net either, so the two lists stay aligned.
    pub(crate) fn face_with_net(
        &mut self,
        verts: &[usize],
        geoms: &[EdgeGeom],
        net: Option<RationalNet>,
    ) {
        self.face_with_net_and_carrier(verts, geoms, net, None);
    }

    /// Adds a face with its authored rational control net and optional smooth
    /// carrier strip tag `(carrier_id, projection)`.
    pub(crate) fn face_with_net_and_carrier(
        &mut self,
        verts: &[usize],
        geoms: &[EdgeGeom],
        net: Option<RationalNet>,
        carrier_tag: Option<(u32, CarrierProjection)>,
    ) {
        let Some(loop_) = self.build_loop(verts, geoms) else {
            return;
        };
        let id = self.next_face;
        self.next_face += 1;
        self.faces.push(Face {
            id,
            loop_,
            holes: Vec::new(),
        });
        self.nets.push(net);
        self.carrier_tags.push(carrier_tag);
    }

    /// Adds a planar face with an outer loop and zero or more interior hole
    /// loops (each hole loop oriented opposite to the outer loop).
    pub(crate) fn face_with_holes(
        &mut self,
        outer: &[usize],
        outer_geoms: &[EdgeGeom],
        holes: &[Vec<usize>],
        hole_geoms: &[Vec<EdgeGeom>],
    ) {
        if holes.len() != hole_geoms.len() {
            return;
        }
        let Some(loop_) = self.build_loop(outer, outer_geoms) else {
            return;
        };
        let mut hole_loops = Vec::with_capacity(holes.len());
        for (hv, hg) in holes.iter().zip(hole_geoms.iter()) {
            let Some(hl) = self.build_loop(hv, hg) else {
                return;
            };
            hole_loops.push(hl);
        }
        let id = self.next_face;
        self.next_face += 1;
        self.faces.push(Face {
            id,
            loop_,
            holes: hole_loops,
        });
        self.nets.push(None);
        self.carrier_tags.push(None);
    }

    fn build_loop(&mut self, verts: &[usize], geoms: &[EdgeGeom]) -> Option<Vec<HalfEdge>> {
        let n = verts.len();
        if n < 3 || geoms.len() != n {
            return None;
        }
        let mut loop_ = Vec::with_capacity(n);
        for i in 0..n {
            let a = verts[i];
            let b = verts[(i + 1) % n];
            if a == b {
                return None;
            }
            let e = self.edge(a, b, geoms[i]);
            loop_.push(HalfEdge {
                edge: e,
                forward: a <= b,
            });
        }
        Some(loop_)
    }

    /// The vertex loop of a face, in loop order.
    fn face_vertices(&self, f: &Face) -> Vec<usize> {
        self.loop_vertices(&f.loop_)
    }

    fn loop_vertices(&self, lp: &[HalfEdge]) -> Vec<usize> {
        let mut out = Vec::with_capacity(lp.len());
        for h in lp {
            let Some(ed) = self.edges.get(h.edge) else {
                continue;
            };
            out.push(if h.forward { ed.v0 } else { ed.v1 });
        }
        out
    }

    fn face_hole_vertices(&self, f: &Face) -> Vec<Vec<usize>> {
        f.holes.iter().map(|h| self.loop_vertices(h)).collect()
    }

    fn loop_carriers(&self, lp: &[HalfEdge]) -> Vec<CarrierClass> {
        lp.iter()
            .map(|h| match self.edges.get(h.edge) {
                Some(edge) => match edge.geom {
                    EdgeGeom::Line => CarrierClass::Line,
                    EdgeGeom::Circle => CarrierClass::Circle,
                    EdgeGeom::Conic => CarrierClass::Conic,
                    EdgeGeom::Spline => CarrierClass::Spline,
                },
                None => CarrierClass::Line,
            })
            .collect()
    }

    /// Reverses one face loop and keeps its net's `loop_uv` on the same
    /// vertices (I-LC, G-8). The half-edge list is reversed and every
    /// `forward` flips, so the vertex loop becomes `(v_0, v_{n-1}, ..., v_1)`;
    /// the authored `loop_uv` is permuted with that same index map
    /// `[p_0, p_{n-1}, ..., p_1]`. Knots, control points and weights are
    /// unchanged: only the parameter of each loop vertex moves.
    fn reverse_face(&mut self, fi: usize) {
        let Some(f) = self.faces.get_mut(fi) else {
            return;
        };
        f.loop_.reverse();
        for h in f.loop_.iter_mut() {
            h.forward = !h.forward;
        }
        for hole in f.holes.iter_mut() {
            hole.reverse();
            for h in hole.iter_mut() {
                h.forward = !h.forward;
            }
        }
        let Some(slot) = self.nets.get_mut(fi) else {
            return;
        };
        let Some(net) = slot.as_ref() else {
            return;
        };
        let rebuilt = net
            .reversed_loop(true)
            .expect("the reversed loop_uv of an admitted net is admitted");
        *slot = Some(rebuilt);
    }

    /// Reverses every face loop (used for a negative-determinant placement and
    /// to orient a hole carrier inward).
    fn reverse(&mut self) {
        for fi in 0..self.faces.len() {
            self.reverse_face(fi);
        }
    }

    /// Reverses every face loop (the public entry to the orientation flip).
    pub(crate) fn flipped(mut self) -> Self {
        self.reverse();
        self
    }

    /// Maps every vertex and authored control-net point through a rigid
    /// orientation-preserving transform (used by `analytic::orient_axis`).
    pub(crate) fn map_geometry(&mut self, map: impl Fn(P3) -> P3) {
        for v in self.vertices.iter_mut() {
            *v = map(*v);
        }
        for slot in self.nets.iter_mut() {
            if let Some(net) = slot.as_ref() {
                if let Some(mapped) = net.map_points(&map) {
                    *slot = Some(mapped);
                }
            }
        }
    }

    /// Appends another authored `K` into this one, offsetting indices. The two
    /// `K`s are disjoint by construction (distinct vertex sets), so no edge is
    /// merged across the seam.
    pub(crate) fn merge(&mut self, other: &AuthoredK) {
        let voff = self.vertices.len();
        let eoff = self.edges.len();
        for v in &other.vertices {
            self.vertices.push(*v);
        }
        for e in &other.edges {
            self.edges.push(AuthoredEdge {
                v0: e.v0 + voff,
                v1: e.v1 + voff,
                geom: e.geom,
            });
        }
        for f in &other.faces {
            let id = self.next_face;
            self.next_face += 1;
            let loop_ = f
                .loop_
                .iter()
                .map(|h| HalfEdge {
                    edge: h.edge + eoff,
                    forward: h.forward,
                })
                .collect();
            let holes = f
                .holes
                .iter()
                .map(|hl| {
                    hl.iter()
                        .map(|h| HalfEdge {
                            edge: h.edge + eoff,
                            forward: h.forward,
                        })
                        .collect()
                })
                .collect();
            self.faces.push(Face { id, loop_, holes });
        }
        for (key, &e) in &other.registry {
            self.registry.insert((key.0 + voff, key.1 + voff), e + eoff);
        }
        self.nets.extend(other.nets.iter().cloned());
        let cid_offset = self
            .carrier_tags
            .iter()
            .filter_map(|tag| tag.map(|(id, _)| id + 1))
            .max()
            .unwrap_or(0);
        self.carrier_tags.extend(
            other
                .carrier_tags
                .iter()
                .map(|tag| tag.map(|(id, dom)| (id + cid_offset, dom))),
        );
        self.station_reversals
            .extend_from_slice(&other.station_reversals);
        self.run_reversals.extend_from_slice(&other.run_reversals);
        self.correspondence.extend_from_slice(&other.correspondence);
        self.reconciliation_fired |= other.reconciliation_fired;
    }

    /// The authored Euler characteristic `V - E + sum(1 - holes.len())`.
    pub(crate) fn euler(&self) -> i64 {
        let face_euler: i64 = self.faces.iter().map(|f| 1 - f.holes.len() as i64).sum();
        self.vertices.len() as i64 - self.edges.len() as i64 + face_euler
    }

    /// The boundary-closure / orientation certificate: every edge is used
    /// exactly twice and exactly once in each direction. A failure names the
    /// offending edge and its vertices (the packet's "the failure names the
    /// edge").
    pub(crate) fn validate(&self) -> Result<(), String> {
        let mut uses = vec![0u32; self.edges.len()];
        let mut fwd = vec![0u32; self.edges.len()];
        for f in &self.faces {
            for lp in std::iter::once(&f.loop_).chain(f.holes.iter()) {
                if lp.len() < 3 {
                    return Err(format!("face {} has fewer than three half-edges", f.id));
                }
                for h in lp {
                    let Some(u) = uses.get_mut(h.edge) else {
                        return Err(format!("face {} references unknown edge {}", f.id, h.edge));
                    };
                    *u += 1;
                    if h.forward {
                        if let Some(x) = fwd.get_mut(h.edge) {
                            *x += 1;
                        }
                    }
                }
            }
        }
        for (e, ed) in self.edges.iter().enumerate() {
            match (uses.get(e).copied(), fwd.get(e).copied()) {
                (Some(2), Some(1)) => {
                    if ed.v0 == ed.v1 {
                        return Err(format!("edge {e} is degenerate"));
                    }
                }
                (Some(count), Some(f)) => {
                    return Err(format!(
                        "edge {e} ({}-{}) is not oriented once each way \
                         (uses {count}, forward {f})",
                        ed.v0, ed.v1
                    ));
                }
                (Some(count), _) => {
                    return Err(format!(
                        "edge {e} ({}-{}) referenced {count} times, not exactly twice",
                        ed.v0, ed.v1
                    ));
                }
                (None, _) => return Err(format!("edge {e} is not addressable")),
            }
        }
        Ok(())
    }

    /// The signed volume of the closed polyhedral boundary (divergence
    /// theorem over a valid triangulation of every face).
    pub(crate) fn signed_volume(&self) -> f64 {
        let mut six_v = 0.0;
        for (fi, f) in self.faces.iter().enumerate() {
            let vs = self.face_vertices(f);
            if vs.len() < 3 {
                continue;
            }
            if !f.holes.is_empty() {
                let hole_vs = self.face_hole_vertices(f);
                for [i0, i1, i2] in truck_shapeops::boolean::nassemble::triangulate_face(
                    &self.vertices,
                    &vs,
                    &hole_vs,
                ) {
                    let p0 = self.vertices[i0];
                    let p1 = self.vertices[i1];
                    let p2 = self.vertices[i2];
                    six_v += dot(p0, cross(p1, p2));
                }
                continue;
            }
            if let Some(tris) = self.uv_strip_triangles(fi, &vs) {
                for [i0, i1, i2] in tris {
                    let p0 = self.vertices[i0];
                    let p1 = self.vertices[i1];
                    let p2 = self.vertices[i2];
                    six_v += dot(p0, cross(p1, p2));
                }
                continue;
            }
            let p0 = self.vertices[vs[0]];
            for k in 1..vs.len() - 1 {
                let p1 = self.vertices[vs[k]];
                let p2 = self.vertices[vs[k + 1]];
                six_v += dot(p0, cross(p1, p2));
            }
        }
        six_v / 6.0
    }

    /// Point membership by a single ray cast against the boundary. Planar
    /// n-gons use exact ray-plane + 2-D even-odd membership (handling
    /// non-convex polygons cleanly); UV-strip curved faces triangulate along
    /// their `(u, v)` strip rather than cutting chords across the interior.
    pub(crate) fn point_inside(&self, p: P3) -> bool {
        let dir = [1.0, 0.000_976_562_5, 0.000_244_140_625];
        let mut hits = 0i64;
        for (fi, f) in self.faces.iter().enumerate() {
            let vs = self.face_vertices(f);
            if vs.len() < 3 {
                continue;
            }
            if !f.holes.is_empty() {
                let hole_vs = self.face_hole_vertices(f);
                for [i0, i1, i2] in truck_shapeops::boolean::nassemble::triangulate_face(
                    &self.vertices,
                    &vs,
                    &hole_vs,
                ) {
                    if ray_hits_triangle(
                        p,
                        dir,
                        self.vertices[i0],
                        self.vertices[i1],
                        self.vertices[i2],
                    ) {
                        hits += 1;
                    }
                }
                continue;
            }
            if vs.len() == 3 {
                if ray_hits_triangle(
                    p,
                    dir,
                    self.vertices[vs[0]],
                    self.vertices[vs[1]],
                    self.vertices[vs[2]],
                ) {
                    hits += 1;
                }
                continue;
            }
            if let Some(tris) = self.uv_strip_triangles(fi, &vs) {
                for [i0, i1, i2] in tris {
                    if ray_hits_triangle(
                        p,
                        dir,
                        self.vertices[i0],
                        self.vertices[i1],
                        self.vertices[i2],
                    ) {
                        hits += 1;
                    }
                }
                continue;
            }
            if let Some(hit) = ray_hits_planar_polygon(p, dir, &self.vertices, &vs) {
                if hit {
                    hits += 1;
                }
                continue;
            }
            let a = self.vertices[vs[0]];
            for k in 1..vs.len() - 1 {
                let b = self.vertices[vs[k]];
                let c = self.vertices[vs[k + 1]];
                if ray_hits_triangle(p, dir, a, b, c) {
                    hits += 1;
                }
            }
        }
        hits % 2 != 0
    }

    /// Triangulates a multi-vertex netted face whose `loop_uv` lies strictly on
    /// two opposite rails (`v in {0, 1}` or `u in {0, 1}`, e.g. a curved
    /// multi-vertex conic wall, cap wing, or multi-span loft strip) by
    /// zippering the two rails in monotone order, preserving the face loop's
    /// 3-D winding.
    fn uv_strip_triangles(&self, fi: usize, vs: &[usize]) -> Option<Vec<[usize; 3]>> {
        if vs.len() <= 4 {
            return None;
        }
        let net = self.nets.get(fi)?.as_ref()?;
        let uv = net.loop_uv();
        if uv.len() != vs.len() {
            return None;
        }
        const EPS: f64 = 1.0e-12;
        let rail_axis = if uv
            .iter()
            .all(|p| p[1].abs() <= EPS || (p[1] - 1.0).abs() <= EPS)
        {
            Some(1usize)
        } else if uv
            .iter()
            .all(|p| p[0].abs() <= EPS || (p[0] - 1.0).abs() <= EPS)
        {
            Some(0usize)
        } else {
            None
        };
        let Some(rail_axis) = rail_axis else {
            // General (u, v) boundary loop (e.g. a revolved curved meridian
            // patch with vertices on all four sides, with or without a pole):
            // triangulate the domain polygon in UV space and map back to `vs`.
            let poly_uv = net.trim_uv();
            let pos = net.trim_uv_positions();
            let poly2d: Vec<(f64, f64)> = poly_uv.iter().map(|p| (p[0], p[1])).collect();
            let tris = earclip_checked(&poly2d).ok()?;
            let ccw = signed_area_2d(&poly2d) >= 0.0;
            let mut out = Vec::with_capacity(tris.len());
            for [a, b, c] in tris {
                let (Some(&pa), Some(&pb), Some(&pc)) = (pos.get(a), pos.get(b), pos.get(c)) else {
                    continue;
                };
                if pa == pb || pb == pc || pa == pc {
                    continue;
                }
                let tri = [vs[pa], vs[pb], vs[pc]];
                out.push(if ccw { tri } else { [tri[0], tri[2], tri[1]] });
            }
            return (!out.is_empty()).then_some(out);
        };
        let run_axis = 1 - rail_axis;
        let mut bot: Vec<(f64, usize)> = Vec::new();
        let mut top: Vec<(f64, usize)> = Vec::new();
        for (&v_idx, &p) in vs.iter().zip(uv.iter()) {
            if p[rail_axis] <= 0.5 {
                bot.push((p[run_axis], v_idx));
            } else {
                top.push((p[run_axis], v_idx));
            }
        }
        if bot.len() < 2 || top.len() < 2 {
            return None;
        }
        bot.sort_by(|a, b| a.0.total_cmp(&b.0));
        top.sort_by(|a, b| a.0.total_cmp(&b.0));
        let uv_area: f64 = uv
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let b = uv[(i + 1) % uv.len()];
                a[0] * b[1] - b[0] * a[1]
            })
            .sum();
        // When `rail_axis == 1`, increasing `run_axis` (u) on `bot` (v=0) goes CCW
        // relative to `top` (v=1). When `rail_axis == 0`, increasing `run_axis` (v)
        // on `bot` (u=0) goes CW relative to `top` (u=1), so invert the sign.
        let ccw = (uv_area >= 0.0) ^ (rail_axis == 0);
        let mut tris = Vec::with_capacity(bot.len() + top.len() - 2);
        let (mut i, mut j) = (0usize, 0usize);
        while i + 1 < bot.len() || j + 1 < top.len() {
            let take_bot = if i + 1 >= bot.len() {
                false
            } else if j + 1 >= top.len() {
                true
            } else {
                bot[i + 1].0 <= top[j + 1].0
            };
            let tri = if take_bot {
                let t = [bot[i].1, bot[i + 1].1, top[j].1];
                i += 1;
                t
            } else {
                let t = [bot[i].1, top[j + 1].1, top[j].1];
                j += 1;
                t
            };
            tris.push(if ccw { tri } else { [tri[0], tri[2], tri[1]] });
        }
        Some(tris)
    }

    /// The certified boundary geometry of this authored `K` in the widened
    /// `LeafSolid` seam form (RZ-29): the vertices and the authored face loops
    /// with the carrier class of each loop edge. `None` when the boundary
    /// incidence audit refuses, so R1 never mints a boundary it has not
    /// certified.
    fn boundary(&self) -> Option<LeafBoundary> {
        let vertices: Vec<P3> = self.vertices.clone();
        let mut faces = Vec::with_capacity(self.faces.len());
        for (index, f) in self.faces.iter().enumerate() {
            let loop_ = self.face_vertices(f);
            let carriers = self.loop_carriers(&f.loop_);
            let holes = self.face_hole_vertices(f);
            let hole_carriers: Vec<Vec<CarrierClass>> =
                f.holes.iter().map(|hl| self.loop_carriers(hl)).collect();
            let authored_net = self.nets.get(index).and_then(|net| net.clone());
            let (net, outer_uv, hole_uvs) = if let Some(net) = authored_net {
                let outer_uv = if loop_.len() > 4 {
                    net.loop_uv().to_vec()
                } else {
                    Vec::new()
                };
                (Some(net), outer_uv, Vec::new())
            } else if !holes.is_empty() {
                let (net, outer_uv, hole_uvs) =
                    planar_polygon_net_with_holes(&vertices, &loop_, &holes);
                (net, outer_uv, hole_uvs)
            } else {
                (
                    planar_polygon_net(&vertices, &loop_),
                    Vec::new(),
                    Vec::new(),
                )
            };
            let (carrier_id, span_uv_domain) = match self.carrier_tags.get(index).copied().flatten()
            {
                Some((id, domain)) => (Some(CarrierId(id)), Some(domain)),
                None => (None, None),
            };
            faces.push(LeafFaceInput {
                loop_,
                carriers,
                holes,
                hole_carriers,
                net,
                outer_uv,
                hole_uvs,
                carrier_id,
                span_uv_domain,
            });
        }
        LeafBoundary::from_face_inputs(vertices, faces)
    }

    /// The content digest of the authored `K` (FNV-1a over the exact bit
    /// patterns of the vertices and the authored edge/face incidence). Equal
    /// digests mean identical authored topology and geometry.
    pub(crate) fn digest(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let byte = |h: &mut u64, b: u8| {
            *h ^= b as u64;
            *h = h.wrapping_mul(0x0000_0100_0000_01b3);
        };
        for v in &self.vertices {
            for c in v {
                for b in c.to_bits().to_le_bytes() {
                    byte(&mut h, b);
                }
            }
        }
        for e in &self.edges {
            for b in e.v0.to_le_bytes() {
                byte(&mut h, b);
            }
            for b in e.v1.to_le_bytes() {
                byte(&mut h, b);
            }
            byte(&mut h, geom_tag(e.geom));
        }
        for f in &self.faces {
            for b in f.id.to_le_bytes() {
                byte(&mut h, b);
            }
            for he in &f.loop_ {
                for b in he.edge.to_le_bytes() {
                    byte(&mut h, b);
                }
                byte(&mut h, if he.forward { 1 } else { 0 });
            }
        }
        if self.faces.iter().any(|f| !f.holes.is_empty()) {
            for f in &self.faces {
                for b in f.holes.len().to_le_bytes() {
                    byte(&mut h, b);
                }
                for hole in &f.holes {
                    for b in hole.len().to_le_bytes() {
                        byte(&mut h, b);
                    }
                    for he in hole {
                        for b in he.edge.to_le_bytes() {
                            byte(&mut h, b);
                        }
                        byte(&mut h, if he.forward { 1 } else { 0 });
                    }
                }
            }
        }
        // RZ-35: the station flags are part of the authored identity only when
        // the authoring actually reversed a station, so an unreversed K keeps
        // its pre-RZ-35 digest exactly.
        if self.station_reversals.iter().any(|reversed| *reversed) {
            for reversed in &self.station_reversals {
                byte(&mut h, if *reversed { 1 } else { 0 });
            }
        }
        // RZ-36: a per-run reversal is authored identity too, but an
        // unreversed ring keeps its pre-RZ-36 digest exactly.
        if self.run_reversals.iter().any(|reversed| *reversed) {
            for reversed in &self.run_reversals {
                byte(&mut h, if *reversed { 1 } else { 0 });
            }
        }
        // RZ-39: the authored rational control nets are part of the identity
        // when R1 carried one, so a net change is a different leaf. A K with no
        // nets keeps its pre-RZ-39 digest exactly.
        if self.nets.iter().any(|net| net.is_some()) {
            for net in &self.nets {
                byte(&mut h, if net.is_some() { 1 } else { 0 });
                let Some(net) = net else {
                    continue;
                };
                let (degree_u, degree_v) = net.degrees();
                for word in [degree_u as u64, degree_v as u64] {
                    for b in word.to_le_bytes() {
                        byte(&mut h, b);
                    }
                }
                for knot in net.knots_u().iter().chain(net.knots_v().iter()) {
                    for b in knot.to_bits().to_le_bytes() {
                        byte(&mut h, b);
                    }
                }
                for point in net.points() {
                    for coordinate in point {
                        for b in coordinate.to_bits().to_le_bytes() {
                            byte(&mut h, b);
                        }
                    }
                }
                for weight in net.weights() {
                    for b in weight.to_bits().to_le_bytes() {
                        byte(&mut h, b);
                    }
                }
                for uv in net.loop_uv() {
                    for coordinate in uv {
                        for b in coordinate.to_bits().to_le_bytes() {
                            byte(&mut h, b);
                        }
                    }
                }
            }
        }
        // RZ-37: reconciliation records are identity only when a shift,
        // insertion or run reordering actually fired. A zero-fire row (and the
        // `reconcile = false` verbatim path) keeps its pre-RZ-37 digest.
        if self.reconciliation_fired {
            byte(&mut h, 1);
            for record in &self.correspondence {
                for b in record.station.to_le_bytes() {
                    byte(&mut h, b);
                }
                for b in record.shift.to_le_bytes() {
                    byte(&mut h, b);
                }
                for b in record.insertions.len().to_le_bytes() {
                    byte(&mut h, b);
                }
                for split in &record.insertions {
                    for b in split.run.to_le_bytes() {
                        byte(&mut h, b);
                    }
                    for b in split.t.to_bits().to_le_bytes() {
                        byte(&mut h, b);
                    }
                }
            }
        }
        h
    }
}

fn geom_tag(g: EdgeGeom) -> u8 {
    match g {
        EdgeGeom::Line => 0,
        EdgeGeom::Circle => 1,
        EdgeGeom::Conic => 2,
        EdgeGeom::Spline => 3,
    }
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn ray_hits_triangle(o: P3, d: P3, a: P3, b: P3, c: P3) -> bool {
    let e1 = sub(b, a);
    let e2 = sub(c, a);
    let p = cross(d, e2);
    let det = dot(e1, p);
    if det.abs() <= f64::MIN_POSITIVE {
        return false;
    }
    let inv = 1.0 / det;
    let t = sub(o, a);
    let u = dot(t, p) * inv;
    if u < 0.0 || u > 1.0 {
        return false;
    }
    let q = cross(t, e1);
    let v = dot(d, q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    let dist = dot(e2, q) * inv;
    dist > 0.0
}

/// Ray intersection against a planar simple polygon (`vs.len() >= 4`). Returns
/// `None` if the vertices are not coplanar within `1e-7 * scale`, so callers
/// fall back to triangulated testing on warped non-planar faces.
fn ray_hits_planar_polygon(o: P3, d: P3, vertices: &[P3], vs: &[usize]) -> Option<bool> {
    let n = vs.len();
    if n < 3 {
        return Some(false);
    }
    let mut normal = [0.0; 3];
    for i in 0..n {
        let a = vertices[vs[i]];
        let b = vertices[vs[(i + 1) % n]];
        normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
        normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
        normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let len = dot(normal, normal).sqrt();
    if !(len > 0.0) {
        return None;
    }
    let normal = normal.map(|c| c / len);
    let origin = vertices[vs[0]];
    let mut scale = 1.0_f64;
    for &vi in vs {
        let delta = sub(vertices[vi], origin);
        scale = scale.max(dot(delta, delta).sqrt());
    }
    if vs
        .iter()
        .any(|&vi| dot(sub(vertices[vi], origin), normal).abs() > 1.0e-7 * scale)
    {
        return None;
    }
    let denom = dot(d, normal);
    if denom.abs() <= f64::MIN_POSITIVE {
        return Some(false);
    }
    let t = dot(sub(origin, o), normal) / denom;
    if !(t > 0.0) {
        return Some(false);
    }
    let hit = [o[0] + t * d[0], o[1] + t * d[1], o[2] + t * d[2]];
    let seed = if normal[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let e1_raw = cross(normal, seed);
    let e1_len = dot(e1_raw, e1_raw).sqrt();
    if !(e1_len > 0.0) {
        return None;
    }
    let e1 = e1_raw.map(|c| c / e1_len);
    let e2 = cross(normal, e1);
    let proj = |pt: P3| -> (f64, f64) {
        let rel = sub(pt, origin);
        (dot(rel, e1), dot(rel, e2))
    };
    let hp = proj(hit);
    let mut inside = false;
    let mut prev = proj(vertices[vs[n - 1]]);
    for &vi in vs {
        let cur = proj(vertices[vi]);
        if (cur.1 > hp.1) != (prev.1 > hp.1) {
            let x_int = (prev.0 - cur.0) * (hp.1 - cur.1) / (prev.1 - cur.1) + cur.0;
            if hp.0 < x_int {
                inside = !inside;
            }
        }
        prev = cur;
    }
    Some(inside)
}

/// One family's authored output before placement: its `K`, the authored Euler
/// characteristic, a closed-form volume bracket and the probe points (part
/// local) at which membership is checked against the recipe's own predicate.
#[derive(Clone, Debug)]
pub(crate) struct LeafBuilt {
    pub(crate) k: AuthoredK,
    pub(crate) chi: i64,
    pub(crate) volume: [f64; 2],
    pub(crate) probes: Vec<P3>,
}

/// The number of angular steps a full revolution is authored with.
pub(crate) const RING_SEGMENTS: usize = 32;

// ---------------------------------------------------------------------------
// Authored carriers shared by the family files.
// ---------------------------------------------------------------------------

/// Signed area of a closed 2-D loop (shoelace); positive for counter-clockwise.
pub(crate) fn signed_area_2d(poly: &[(f64, f64)]) -> f64 {
    let mut a = 0.0;
    let n = poly.len();
    for i in 0..n {
        let (x0, y0) = poly[i];
        let (x1, y1) = poly[(i + 1) % n];
        a += x0 * y1 - x1 * y0;
    }
    a * 0.5
}

fn point_in_triangle_2d(p: (f64, f64), a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> bool {
    let d1 = (p.0 - b.0) * (a.1 - b.1) - (a.0 - b.0) * (p.1 - b.1);
    let d2 = (p.0 - c.0) * (b.1 - c.1) - (b.0 - c.0) * (p.1 - c.1);
    let d3 = (p.0 - a.0) * (c.1 - a.1) - (c.0 - a.0) * (p.1 - a.1);
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(neg && pos)
}

/// Whether a closed 2-D loop is a simple polygon: no repeated consecutive or
/// non-consecutive vertex and no proper crossing of non-adjacent edges.
pub(crate) fn is_simple_2d(poly: &[(f64, f64)]) -> bool {
    let n = poly.len();
    for i in 0..n {
        if poly[i] == poly[(i + 1) % n] {
            return false;
        }
    }
    for i in 0..n {
        let ni = (i + 1) % n;
        for j in (i + 1)..n {
            let nj = (j + 1) % n;
            if j == ni || nj == i {
                continue;
            }
            if poly[i] == poly[j] {
                return false;
            }
            if segments_properly_intersect(poly[i], poly[ni], poly[j], poly[nj]) {
                return false;
            }
        }
    }
    true
}

/// A pair of non-adjacent edges `(i, j)` of the closed polygon `poly` that
/// touch: a vertex of one lies on the other (including two edges running
/// along each other). [`is_simple_2d`] admits these, as they do not cross,
/// but such a ring bounds a region pinched to zero thickness there.
pub(crate) fn touching_edges_2d(poly: &[(f64, f64)]) -> Option<(usize, usize)> {
    let n = poly.len();
    let scale = poly
        .iter()
        .fold(1.0_f64, |m, p| m.max(p.0.abs()).max(p.1.abs()));
    let on = |p: (f64, f64), a: (f64, f64), b: (f64, f64)| {
        let length2 = (b.0 - a.0).powi(2) + (b.1 - a.1).powi(2);
        if !(length2 > 0.0) || orient2(a, b, p).abs() > 1.0e-12 * scale * length2.sqrt() {
            return false;
        }
        let t = ((p.0 - a.0) * (b.0 - a.0) + (p.1 - a.1) * (b.1 - a.1)) / length2;
        t > 0.0 && t < 1.0
    };
    for i in 0..n {
        let ni = (i + 1) % n;
        for j in (i + 1)..n {
            let nj = (j + 1) % n;
            if j == ni || nj == i {
                continue;
            }
            if on(poly[j], poly[i], poly[ni])
                || on(poly[nj], poly[i], poly[ni])
                || on(poly[i], poly[j], poly[nj])
                || on(poly[ni], poly[j], poly[nj])
            {
                return Some((i, j));
            }
        }
    }
    None
}

fn orient2(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> f64 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

fn segments_properly_intersect(a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64)) -> bool {
    let o1 = orient2(a, b, c);
    let o2 = orient2(a, b, d);
    let o3 = orient2(c, d, a);
    let o4 = orient2(c, d, b);
    o1 * o2 < 0.0 && o3 * o4 < 0.0
}

/// Ear-clipping triangulation of a simple closed 2-D polygon, returning index
/// triples into `poly`. Non-convex caps (lathe/prism profiles) are handled.
///
/// A ring that is not a simple polygon, or one on which no valid ear exists,
/// refuses typed (`Inconclusive`): the certifier cannot triangulate this cap.
/// A boundary vertex is NEVER silently dropped -- that corruption class turns
/// an authoring defect into a misleading unpaired-edge certificate.
///
/// The `Vec` form is the compatibility door for the member family; the cap
/// authors in this module and the loft/prism caps call [`earclip_checked`] so
/// the typed refusal is propagated rather than discarded.
pub(crate) fn earclip(poly: &[(f64, f64)]) -> Vec<[usize; 3]> {
    earclip_checked(poly).unwrap_or_default()
}

/// The checked ear-clipping triangulation: see [`earclip`].
pub fn earclip_checked(poly: &[(f64, f64)]) -> Result<Vec<[usize; 3]>, Cause> {
    let n = poly.len();
    if n < 3 {
        return Err(inconclusive(
            RefusalKind::Conditioning,
            "cap triangulation needs at least three vertices",
        ));
    }
    if !is_simple_2d(poly) {
        return Err(inconclusive(
            RefusalKind::Conditioning,
            "cap ring is not a simple polygon; the certifier cannot triangulate it",
        ));
    }
    let ccw = signed_area_2d(poly) >= 0.0;
    let mut idx: Vec<usize> = (0..n).collect();
    if !ccw {
        idx.reverse();
    }
    let mut out = Vec::with_capacity(n.saturating_sub(2));
    let mut guard = 0usize;
    while idx.len() > 3 {
        guard += 1;
        if guard > n * n + 16 {
            return Err(inconclusive(
                RefusalKind::Conditioning,
                "cap triangulation exhausted its ear search; no valid ear exists",
            ));
        }
        let m = idx.len();
        let mut clipped = false;
        for i in 0..m {
            let ia = idx[(i + m - 1) % m];
            let ib = idx[i];
            let ic = idx[(i + 1) % m];
            let a = poly[ia];
            let b = poly[ib];
            let c = poly[ic];
            let crossv = orient2(a, b, c);
            if crossv <= 0.0 {
                continue;
            }
            let mut empty = true;
            for &j in &idx {
                if j == ia || j == ib || j == ic {
                    continue;
                }
                if point_in_triangle_2d(poly[j], a, b, c) {
                    empty = false;
                    break;
                }
            }
            if empty {
                out.push([ia, ib, ic]);
                idx.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            return Err(inconclusive(
                RefusalKind::Conditioning,
                "cap triangulation found no valid ear; the certifier cannot \
                 triangulate this ring",
            ));
        }
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    Ok(out)
}

/// The balanced ear-clipping triangulation of a simple closed 2-D polygon.
///
/// Same input and the same typed refusals as [`earclip_checked`], but at every
/// step it clips, among ALL valid ears, the one whose triangle has the largest
/// minimum interior angle (ties go to the lowest ring index). A fan from one
/// boundary vertex has a minimum-angle ear at every other step; choosing the
/// widest ear instead spreads the triangles out and keeps the largest vertex
/// valence of the resulting cap small without moving any boundary vertex.
pub fn earclip_balanced(poly: &[(f64, f64)]) -> Result<Vec<[usize; 3]>, Cause> {
    let n = poly.len();
    if n < 3 {
        return Err(inconclusive(
            RefusalKind::Conditioning,
            "cap triangulation needs at least three vertices",
        ));
    }
    if !is_simple_2d(poly) {
        return Err(inconclusive(
            RefusalKind::Conditioning,
            "cap ring is not a simple polygon; the certifier cannot triangulate it",
        ));
    }
    let ccw = signed_area_2d(poly) >= 0.0;
    let mut idx: Vec<usize> = (0..n).collect();
    if !ccw {
        idx.reverse();
    }
    let mut out = Vec::with_capacity(n.saturating_sub(2));
    let mut guard = 0usize;
    while idx.len() > 3 {
        guard += 1;
        if guard > n * n + 16 {
            return Err(inconclusive(
                RefusalKind::Conditioning,
                "cap triangulation exhausted its ear search; no valid ear exists",
            ));
        }
        let m = idx.len();
        let mut best: Option<(usize, f64)> = None;
        for i in 0..m {
            let ia = idx[(i + m - 1) % m];
            let ib = idx[i];
            let ic = idx[(i + 1) % m];
            let a = poly[ia];
            let b = poly[ib];
            let c = poly[ic];
            let crossv = orient2(a, b, c);
            if crossv <= 0.0 {
                continue;
            }
            let mut empty = true;
            for &j in &idx {
                if j == ia || j == ib || j == ic {
                    continue;
                }
                if point_in_triangle_2d(poly[j], a, b, c) {
                    empty = false;
                    break;
                }
            }
            if !empty {
                continue;
            }
            let quality = triangle_min_angle(a, b, c);
            if best.map(|(_, q)| quality > q).unwrap_or(true) {
                best = Some((i, quality));
            }
        }
        match best {
            Some((i, _)) => {
                let ia = idx[(i + m - 1) % m];
                let ib = idx[i];
                let ic = idx[(i + 1) % m];
                out.push([ia, ib, ic]);
                idx.remove(i);
            }
            None => {
                return Err(inconclusive(
                    RefusalKind::Conditioning,
                    "cap triangulation found no valid ear; the certifier cannot \
                     triangulate this ring",
                ));
            }
        }
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    Ok(out)
}

/// The smallest interior angle of a triangle, in radians. Used only to rank
/// valid ears; a degenerate triangle (a repeated side) ranks as zero.
fn triangle_min_angle(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> f64 {
    let square = |p: (f64, f64), q: (f64, f64)| {
        let dx = q.0 - p.0;
        let dy = q.1 - p.1;
        dx * dx + dy * dy
    };
    let la = square(b, c);
    let lb = square(c, a);
    let lc = square(a, b);
    let angle = |opposite: f64, left: f64, right: f64| {
        if !(left > 0.0 && right > 0.0) {
            return 0.0;
        }
        let cosine = ((left + right - opposite) / (2.0 * (left * right).sqrt())).clamp(-1.0, 1.0);
        cosine.acos()
    };
    angle(la, lb, lc)
        .min(angle(lb, lc, la))
        .min(angle(lc, la, lb))
}

/// Exact rational quadratic parameter `u in [0, 1]` on a circular/elliptical
/// arc spanning `[theta_a, theta_b]` (with `0 < |theta_b - theta_a| <= pi/2`)
/// such that the rational quadratic Bezier evaluates to the exact point at
/// angle `theta`.
pub(crate) fn conic_arc_u(theta: f64, theta_a: f64, theta_b: f64) -> f64 {
    let delta = theta_b - theta_a;
    let alpha = 0.5 * delta;
    let tan_half_alpha = (0.5 * alpha).tan();
    if !(tan_half_alpha.abs() > f64::MIN_POSITIVE) {
        return 0.0;
    }
    let theta_m = 0.5 * (theta_a + theta_b);
    let phi = theta - theta_m;
    let t = (0.5 * phi).tan() / tan_half_alpha;
    (0.5 * (1.0 + t)).clamp(0.0, 1.0)
}

/// Evaluates an elliptical point `center + rx*cos(theta)*ax + ry*sin(theta)*ay`.
fn ellipse_pt(center: P3, ax: P3, ay: P3, rx: f64, ry: f64, theta: f64) -> P3 {
    let (s, c) = theta.sin_cos();
    [
        center[0] + rx * c * ax[0] + ry * s * ay[0],
        center[1] + rx * c * ax[1] + ry * s * ay[1],
        center[2] + rx * c * ax[2] + ry * s * ay[2],
    ]
}

/// Exact single-span degree-`(2, 1)` rational Bezier net ruled between two
/// co-phased circular/elliptical arcs over `[theta_a, theta_b]`
/// (`0 < |theta_b - theta_a| <= pi/2 + 1e-9`).
///
/// Row `v = 0` is `(c0, rx0, ry0)`; row `v = 1` is `(c1, rx1, ry1)`.
/// `u_params` are the exact `u` parameters of the `n_sub + 1` rim vertices
/// along `[theta_a, theta_b]`. The returned `loop_uv` follows the closed loop
/// `[bot_0..=bot_n, top_n..=top_0]`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn conic_ruled_arc_net(
    c0: P3,
    rx0: f64,
    ry0: f64,
    c1: P3,
    rx1: f64,
    ry1: f64,
    ax: P3,
    ay: P3,
    theta_a: f64,
    theta_b: f64,
    u_params: &[f64],
) -> Option<RationalNet> {
    let delta = theta_b - theta_a;
    let alpha = 0.5 * delta;
    let w_mid = alpha.cos();
    if !(w_mid > 0.1 && w_mid.is_finite()) || u_params.len() < 2 {
        return None;
    }
    let theta_m = 0.5 * (theta_a + theta_b);
    let p0_0 = ellipse_pt(c0, ax, ay, rx0, ry0, theta_a);
    let p0_1 = ellipse_pt(c0, ax, ay, rx0 / w_mid, ry0 / w_mid, theta_m);
    let p0_2 = ellipse_pt(c0, ax, ay, rx0, ry0, theta_b);
    let p1_0 = ellipse_pt(c1, ax, ay, rx1, ry1, theta_a);
    let p1_1 = ellipse_pt(c1, ax, ay, rx1 / w_mid, ry1 / w_mid, theta_m);
    let p1_2 = ellipse_pt(c1, ax, ay, rx1, ry1, theta_b);

    let mut loop_uv = Vec::with_capacity(2 * u_params.len());
    for &u in u_params {
        loop_uv.push([u, 0.0]);
    }
    for &u in u_params.iter().rev() {
        loop_uv.push([u, 1.0]);
    }
    RationalNet::from_parts(
        2,
        1,
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        vec![0.0, 0.0, 1.0, 1.0],
        vec![p0_0, p0_1, p0_2, p1_0, p1_1, p1_2],
        vec![1.0, w_mid, 1.0, 1.0, w_mid, 1.0],
        loop_uv,
    )
}

/// Exact single-span degree-`(2, 1)` rational Bezier net for a conic segment
/// with one end collapsed to the revolution axis (`r = 0`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn conic_ruled_arc_pole_net(
    z_pole: f64,
    z_rim: f64,
    r_rim: f64,
    pole_at_v0: bool,
    ax: P3,
    ay: P3,
    theta_a: f64,
    theta_b: f64,
    u_params: &[f64],
) -> Option<RationalNet> {
    let delta = theta_b - theta_a;
    let alpha = 0.5 * delta;
    let w_mid = alpha.cos();
    if !(w_mid > 0.1 && w_mid.is_finite()) || u_params.len() < 2 {
        return None;
    }
    let theta_m = 0.5 * (theta_a + theta_b);
    let pole = [0.0, 0.0, z_pole];
    let c_rim = [0.0, 0.0, z_rim];
    let r0 = ellipse_pt(c_rim, ax, ay, r_rim, r_rim, theta_a);
    let r1 = ellipse_pt(c_rim, ax, ay, r_rim / w_mid, r_rim / w_mid, theta_m);
    let r2 = ellipse_pt(c_rim, ax, ay, r_rim, r_rim, theta_b);
    let (points, loop_uv, depart) = if pole_at_v0 {
        let mut luv = Vec::with_capacity(u_params.len() + 1);
        luv.push([0.0, 0.0]);
        for &u in u_params.iter().rev() {
            luv.push([u, 1.0]);
        }
        (vec![pole, pole, pole, r0, r1, r2], luv, [1.0, 0.0])
    } else {
        let mut luv = Vec::with_capacity(u_params.len() + 1);
        luv.push([1.0, 1.0]);
        for &u in u_params {
            luv.push([u, 0.0]);
        }
        (vec![r0, r1, r2, pole, pole, pole], luv, [0.0, 1.0])
    };
    RationalNet::from_parts_with_pole(
        2,
        1,
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        vec![0.0, 0.0, 1.0, 1.0],
        points,
        vec![1.0, w_mid, 1.0, 1.0, w_mid, 1.0],
        loop_uv,
        0,
        depart,
    )
}
/// diamond + 4 exact 90-degree degree-`(2,1)` rational wings) onto `k` for a
/// full 360-degree circular/elliptical rim `rim_verts` (`len = 4 * q_steps`).
///
/// Every shared edge between the rim walls, wings, and center diamond carries
/// identical rational control points and weights, giving zero shared-edge side
/// gap and strictly non-singular Jacobian everywhere.
#[allow(clippy::too_many_arguments)]
pub(crate) fn emit_conic_disk_cap_ogrid(
    k: &mut AuthoredK,
    center: P3,
    ax: P3,
    ay: P3,
    rx: f64,
    ry: f64,
    rim_verts: &[usize],
    start_theta: f64,
    rim_geom: EdgeGeom,
    flip_winding: bool,
) -> bool {
    let n = rim_verts.len();
    if n < 4 || n % 4 != 0 {
        return false;
    }
    let qs = n / 4;
    let w1 = std::f64::consts::FRAC_1_SQRT_2;
    let d_pts: [P3; 4] = std::array::from_fn(|q| {
        let th = start_theta + (q as f64) * std::f64::consts::FRAC_PI_2;
        ellipse_pt(center, ax, ay, 0.5 * rx, 0.5 * ry, th)
    });
    let d_ids: [usize; 4] = std::array::from_fn(|q| k.vertex(d_pts[q]));
    let mid = |a: P3, b: P3| {
        [
            0.5 * (a[0] + b[0]),
            0.5 * (a[1] + b[1]),
            0.5 * (a[2] + b[2]),
        ]
    };

    // Precompute exact u_params for a 90-degree quarter subdivided into `qs` equal angular steps.
    let u_params: Vec<f64> = (0..=qs)
        .map(|s| {
            let th = (s as f64) * std::f64::consts::FRAC_PI_2 / (qs as f64);
            conic_arc_u(th, 0.0, std::f64::consts::FRAC_PI_2)
        })
        .collect();

    // 4 outer wings: v = 0 on outer exact 90-degree arc, v = 1 on inner straight diamond edge.
    for q in 0..4 {
        let th_a = start_theta + (q as f64) * std::f64::consts::FRAC_PI_2;
        let th_b = th_a + std::f64::consts::FRAC_PI_2;
        let th_m = 0.5 * (th_a + th_b);
        let p0_0 = ellipse_pt(center, ax, ay, rx, ry, th_a);
        let p0_1 = ellipse_pt(center, ax, ay, rx / w1, ry / w1, th_m);
        let p0_2 = ellipse_pt(center, ax, ay, rx, ry, th_b);
        let qn = (q + 1) % 4;
        let p1_0 = d_pts[q];
        let p1_1 = mid(d_pts[q], d_pts[qn]);
        let p1_2 = d_pts[qn];

        // CCW loop: rim[q*qs ..= (q+1)*qs] along v=0, then d[qn], d[q] along v=1.
        let mut verts = Vec::with_capacity(qs + 3);
        let mut geoms = Vec::with_capacity(qs + 3);
        let mut loop_uv = Vec::with_capacity(qs + 3);
        for s in 0..=qs {
            verts.push(rim_verts[(q * qs + s) % n]);
            if s < qs {
                geoms.push(rim_geom);
            } else {
                geoms.push(EdgeGeom::Line);
            }
            loop_uv.push([u_params[s], 0.0]);
        }
        verts.push(d_ids[qn]);
        geoms.push(EdgeGeom::Line);
        loop_uv.push([1.0, 1.0]);
        verts.push(d_ids[q]);
        geoms.push(EdgeGeom::Line);
        loop_uv.push([0.0, 1.0]);

        let Some(net) = RationalNet::from_parts(
            2,
            1,
            vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            vec![0.0, 0.0, 1.0, 1.0],
            vec![p0_0, p0_1, p0_2, p1_0, p1_1, p1_2],
            vec![1.0, w1, 1.0, 1.0, w1, 1.0],
            loop_uv,
        ) else {
            return false;
        };
        let fi = k.faces.len();
        k.face_with_net(&verts, &geoms, Some(net));
        if flip_winding {
            k.reverse_face(fi);
        }
    }

    // Center diamond: degree (2, 2) rational tensor-product with weights [1, w1, 1] x [1, w1, 1]
    // so every side matches its incident wing's v = 1 edge identically.
    let diamond_pts = vec![
        d_pts[0],
        mid(d_pts[0], d_pts[1]),
        d_pts[1],
        mid(d_pts[0], d_pts[3]),
        center,
        mid(d_pts[1], d_pts[2]),
        d_pts[3],
        mid(d_pts[3], d_pts[2]),
        d_pts[2],
    ];
    let diamond_weights = vec![1.0, w1, 1.0, w1, 0.5, w1, 1.0, w1, 1.0];
    let Some(diamond_net) = RationalNet::from_parts(
        2,
        2,
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        diamond_pts,
        diamond_weights,
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    ) else {
        return false;
    };
    let fi = k.faces.len();
    k.face_with_net(&d_ids, &[EdgeGeom::Line; 4], Some(diamond_net));
    if flip_winding {
        k.reverse_face(fi);
    }
    true
}

/// Whether profile edge `i -> j` of a full revolution sweeps a flat disk cap:
/// one end on the axis, both at one height.
fn flat_disk_cap(profile: &[(f64, f64)], full: bool, i: usize, j: usize) -> bool {
    if !full || std::env::var_os("LOOK_EARCLIP_CAPS").is_some() {
        return false;
    }
    let (xi, zi) = profile[i];
    let (xj, zj) = profile[j];
    ((xi == 0.0) ^ (xj == 0.0)) && zi == zj
}

/// The number of exact rational quadratic chunks (1, 2 or 4, each at most 90
/// degrees) [`revolve_profile`] builds this revolution from, or `None` when
/// it builds the faceted ring of `segments` steps instead. The exact path
/// applies whenever `segments` divides evenly into the chunks.
pub(crate) fn exact_revolution_chunks(
    profile: &[(f64, f64)],
    arc_deg: f64,
    segments: usize,
) -> Option<usize> {
    let _ = profile;
    let full = (arc_deg - 360.0).abs() <= f64::MIN_POSITIVE;
    const DEG_EPS: f64 = 1.0e-9; // H-3: dimensionless angular degree guard
    let n_chunks = if full {
        4usize
    } else if arc_deg <= 90.0 + DEG_EPS {
        1usize
    } else if arc_deg <= 180.0 + DEG_EPS {
        2usize
    } else {
        4usize
    };
    // A faceted ring is a different solid from the revolution: its facet
    // edges meet other parts where the revolution's surface would not.
    (std::env::var_os("LOOK_EARCLIP_CAPS").is_none()
        && segments % n_chunks == 0
        && (arc_deg / (n_chunks as f64)) <= 90.0 + DEG_EPS)
        .then_some(n_chunks)
}

/// Revolves a closed profile in the `(x, z)` half-plane (`x >= 0`) about the
/// local z axis over `arc_deg` degrees starting at `start_deg`, with `segments`
/// angular steps. `geoms[i]` is the carrier class of the profile edge from
/// `profile[i]` to `profile[i + 1]`. A profile vertex on the axis (`x == 0`)
/// is one shared vertex across every station: a segment touching the axis
/// sweeps a disk cap, never a welded seam (D3).
pub(crate) fn revolve_profile(
    profile: &[(f64, f64)],
    geoms: &[EdgeGeom],
    arc_deg: f64,
    start_deg: f64,
    segments: usize,
) -> AuthoredK {
    let mut k = AuthoredK::default();
    let m = profile.len();
    if m < 3 || geoms.len() != m || segments < 3 {
        return k;
    }
    let full = (arc_deg - 360.0).abs() <= f64::MIN_POSITIVE;
    let steps = segments;
    let n_stations = if full { steps } else { steps + 1 };

    let flat_disk_cap = |i: usize, j: usize| flat_disk_cap(profile, full, i, j);

    if let Some(n_chunks) = exact_revolution_chunks(profile, arc_deg, segments) {
        return revolve_profile_conic(profile, geoms, arc_deg, start_deg, steps, full, n_chunks);
    }

    // Axis vertices: only allocate for on-axis profile indices that belong to
    // at least one non-flat segment (e.g. a cone apex or sphere pole); a full
    // flat disk cap is emitted as a single planar polygon around the rim.
    let mut axis_needed = vec![false; m];
    for i in 0..m {
        let j = (i + 1) % m;
        let (xi, _) = profile[i];
        let (xj, _) = profile[j];
        if xi == 0.0 && xj == 0.0 {
            continue;
        }
        if !flat_disk_cap(i, j) {
            if xi == 0.0 {
                axis_needed[i] = true;
            }
            if xj == 0.0 {
                axis_needed[j] = true;
            }
        }
    }
    let mut axis: Vec<Option<usize>> = vec![None; m];
    for (i, &(x, z)) in profile.iter().enumerate() {
        if x == 0.0 && axis_needed[i] {
            axis[i] = Some(k.vertex([0.0, 0.0, z]));
        }
    }

    let mut vid = vec![vec![0usize; m]; n_stations];
    for (st, row) in vid.iter_mut().enumerate() {
        let kk = if full { st % steps } else { st };
        let theta = (start_deg + arc_deg * (kk as f64) / (steps as f64)).to_radians();
        let (s, c) = theta.sin_cos();
        for (i, &(x, z)) in profile.iter().enumerate() {
            row[i] = if x == 0.0 {
                axis[i].unwrap_or(0)
            } else {
                k.vertex([x * c, x * s, z])
            };
        }
    }

    let wrap = |st: usize| -> usize { if full { st % steps } else { st } };

    for i in 0..m {
        let j = (i + 1) % m;
        let (xi, _zi) = profile[i];
        let (xj, _zj) = profile[j];
        if xi == 0.0 && xj == 0.0 {
            continue;
        }
        if flat_disk_cap(i, j) {
            let cap: Vec<usize> = if xi == 0.0 {
                (0..steps).rev().map(|st| vid[st][j]).collect()
            } else {
                (0..steps).map(|st| vid[st][i]).collect()
            };
            k.face(&cap, &vec![EdgeGeom::Circle; steps]);
            continue;
        }
        for st in 0..steps {
            let k0 = wrap(st);
            let k1 = wrap(st + 1);
            let a = vid[k0][i];
            let b = vid[k1][i];
            let c = vid[k1][j];
            let d = vid[k0][j];
            if xi == 0.0 {
                k.face(&[a, c, d], &[geoms[i], EdgeGeom::Circle, geoms[i]]);
            } else if xj == 0.0 {
                k.face(&[a, b, c], &[EdgeGeom::Circle, geoms[i], geoms[i]]);
            } else {
                k.face(
                    &[a, b, c, d],
                    &[EdgeGeom::Circle, geoms[i], EdgeGeom::Circle, geoms[i]],
                );
            }
        }
    }

    if !full {
        let cap0: Vec<usize> = (0..m).map(|i| vid[0][i]).collect();
        let capn: Vec<usize> = (0..m).map(|i| vid[n_stations - 1][i]).collect();
        meridian_caps(&mut k, &cap0, &capn, profile, geoms);
    }

    orient_outward(&mut k);
    k
}

/// Exact rational quadratic conic builder for [`revolve_profile`]: replaces the
/// 32-slice angular facet strip with `n_chunks` (`1, 2, or 4`) exact single-span
/// degree-`(2, 1)` rational Bezier wall bands and exact 5-face O-grid flat disk
/// caps (or single-polygon planar meridian caps for partial wedges).
fn revolve_profile_conic(
    profile: &[(f64, f64)],
    geoms: &[EdgeGeom],
    arc_deg: f64,
    start_deg: f64,
    steps: usize,
    full: bool,
    n_chunks: usize,
) -> AuthoredK {
    let mut k = AuthoredK::default();
    let m = profile.len();
    let chunk_deg = arc_deg / (n_chunks as f64);
    let chunk_rad = chunk_deg.to_radians();
    // Station angles. A full revolution keeps its uniform stations. A
    // partial one takes its chunk ends plus every multiple of the full
    // revolution's step inside each chunk, so two coaxial revolutions that
    // share a circle share the vertices on it (a sector standing on a ring).
    let uniform = full;
    // The coarsest step of the nested lattice 360 / (steps 2^j) no wider
    // than the uniform spacing the arc had: a small arc keeps its station
    // density, and every coarser lattice (a full ring's) is a subset of it.
    let mut lattice = 360.0 / (steps as f64);
    while lattice > arc_deg / (steps as f64) * (1.0 + 1.0e-12) && lattice > 1.0e-6 {
        lattice *= 0.5;
    }
    let mut station_deg: Vec<f64> = Vec::new();
    let mut chunk_bounds: Vec<usize> = vec![0];
    if uniform {
        let per = steps / n_chunks;
        for st in 0..=steps {
            station_deg.push(start_deg + arc_deg * (st as f64) / (steps as f64));
        }
        for q in 1..=n_chunks {
            chunk_bounds.push(q * per);
        }
    } else {
        station_deg.push(start_deg);
        for q in 0..n_chunks {
            let a = start_deg + (q as f64) * chunk_deg;
            let b = a + chunk_deg;
            let margin = 1.0e-6 * lattice;
            let mut t = ((a + margin) / lattice).ceil() * lattice;
            while t < b - margin {
                station_deg.push(t);
                t += lattice;
            }
            station_deg.push(b);
            chunk_bounds.push(station_deg.len() - 1);
        }
    }
    let n_stations = if full { steps } else { station_deg.len() };

    let flat_disk_cap = |i: usize, j: usize| -> bool {
        if !full {
            return false;
        }
        let (xi, zi) = profile[i];
        let (xj, zj) = profile[j];
        ((xi == 0.0) ^ (xj == 0.0)) && zi == zj
    };

    // Allocate shared axis vertices for every on-axis profile vertex that
    // belongs to at least one non-flat segment (both full cones/poles and
    // partial wedges touching `x == 0`).
    let mut axis_needed = vec![false; m];
    for i in 0..m {
        let j = (i + 1) % m;
        let (xi, _) = profile[i];
        let (xj, _) = profile[j];
        if xi == 0.0 && xj == 0.0 {
            continue;
        }
        if !flat_disk_cap(i, j) {
            if xi == 0.0 {
                axis_needed[i] = true;
            }
            if xj == 0.0 {
                axis_needed[j] = true;
            }
        }
    }
    let mut axis: Vec<Option<usize>> = vec![None; m];
    for (i, &(x, z)) in profile.iter().enumerate() {
        if x == 0.0 && axis_needed[i] {
            axis[i] = Some(k.vertex([0.0, 0.0, z]));
        }
    }

    let mut vid = vec![vec![0usize; m]; n_stations];
    for (st, row) in vid.iter_mut().enumerate() {
        let kk = if full { st % steps } else { st };
        let theta = station_deg[kk].to_radians();
        let (s, c) = theta.sin_cos();
        for (i, &(x, z)) in profile.iter().enumerate() {
            row[i] = if x == 0.0 {
                axis[i].unwrap_or(0)
            } else {
                k.vertex([x * c, x * s, z])
            };
        }
    }

    let wrap = |st: usize| -> usize { if full { st % steps } else { st } };
    // The u parameter of each station of chunk `q` along its arc.
    let chunk_u = |q: usize| -> Vec<f64> {
        let a = station_deg[chunk_bounds[q]];
        (chunk_bounds[q]..=chunk_bounds[q + 1])
            .map(|st| conic_arc_u((station_deg[st] - a).to_radians(), 0.0, chunk_rad))
            .collect()
    };
    let ax = [1.0, 0.0, 0.0];
    let ay = [0.0, 1.0, 0.0];
    let start_rad = start_deg.to_radians();
    let mut next_cid = 0u32;

    for i in 0..m {
        let j = (i + 1) % m;
        let (xi, zi) = profile[i];
        let (xj, zj) = profile[j];
        if xi == 0.0 && xj == 0.0 {
            continue;
        }
        if flat_disk_cap(i, j) {
            let (r, z, rim_idx, flip) = if xi == 0.0 {
                (xj, zj, j, true)
            } else {
                (xi, zi, i, false)
            };
            let rim: Vec<usize> = (0..steps).map(|st| vid[st][rim_idx]).collect();
            let ok = emit_conic_disk_cap_ogrid(
                &mut k,
                [0.0, 0.0, z],
                ax,
                ay,
                r,
                r,
                &rim,
                start_rad,
                EdgeGeom::Circle,
                flip,
            );
            if !ok {
                let cap: Vec<usize> = if flip {
                    rim.into_iter().rev().collect()
                } else {
                    rim
                };
                k.face(&cap, &vec![EdgeGeom::Circle; steps]);
            }
            continue;
        }
        let raw_h = (xj - xi).hypot(zj - zi);
        let raw_arc = 0.5 * (xi + xj) * chunk_rad;
        let span_ref = raw_h.max(raw_arc).max(f64::MIN_POSITIVE);
        let band_h = raw_h.max(1.0e-12 * span_ref); // H-3: scaled to patch span
        let arc_len = raw_arc.max(1.0e-12 * span_ref); // H-3: scaled to patch span
        for q in 0..n_chunks {
            let st0 = chunk_bounds[q];
            let chunk_steps = chunk_bounds[q + 1] - st0;
            let u_params = chunk_u(q);
            let th_a = start_rad + (q as f64) * chunk_rad;
            let th_b = th_a + chunk_rad;
            let (net, verts, fgeoms) = if xi == 0.0 {
                let axis_v = axis[i].unwrap_or(0);
                let net = conic_ruled_arc_pole_net(zi, zj, xj, true, ax, ay, th_a, th_b, &u_params);
                let mut verts = Vec::with_capacity(chunk_steps + 2);
                let mut fgeoms = Vec::with_capacity(chunk_steps + 2);
                verts.push(axis_v);
                fgeoms.push(geoms[i]);
                for s in (0..=chunk_steps).rev() {
                    verts.push(vid[wrap(st0 + s)][j]);
                    if s > 0 {
                        fgeoms.push(EdgeGeom::Circle);
                    } else {
                        fgeoms.push(geoms[i]);
                    }
                }
                (net, verts, fgeoms)
            } else if xj == 0.0 {
                let axis_v = axis[j].unwrap_or(0);
                let net =
                    conic_ruled_arc_pole_net(zj, zi, xi, false, ax, ay, th_a, th_b, &u_params);
                let mut verts = Vec::with_capacity(chunk_steps + 2);
                let mut fgeoms = Vec::with_capacity(chunk_steps + 2);
                verts.push(axis_v);
                fgeoms.push(geoms[i]);
                for s in 0..=chunk_steps {
                    verts.push(vid[wrap(st0 + s)][i]);
                    if s < chunk_steps {
                        fgeoms.push(EdgeGeom::Circle);
                    } else {
                        fgeoms.push(geoms[i]);
                    }
                }
                (net, verts, fgeoms)
            } else {
                let net = conic_ruled_arc_net(
                    [0.0, 0.0, zi],
                    xi,
                    xi,
                    [0.0, 0.0, zj],
                    xj,
                    xj,
                    ax,
                    ay,
                    th_a,
                    th_b,
                    &u_params,
                );
                let mut verts = Vec::with_capacity(2 * (chunk_steps + 1));
                let mut fgeoms = Vec::with_capacity(2 * (chunk_steps + 1));
                for s in 0..=chunk_steps {
                    verts.push(vid[wrap(st0 + s)][i]);
                    if s < chunk_steps {
                        fgeoms.push(EdgeGeom::Circle);
                    } else {
                        fgeoms.push(geoms[i]);
                    }
                }
                for s in (0..=chunk_steps).rev() {
                    verts.push(vid[wrap(st0 + s)][j]);
                    if s > 0 {
                        fgeoms.push(EdgeGeom::Circle);
                    } else {
                        fgeoms.push(geoms[i]);
                    }
                }
                (net, verts, fgeoms)
            };
            let cid = next_cid;
            next_cid += 1;
            let tag = Some((
                cid,
                CarrierProjection::SpanUv {
                    lo: [0.0, 0.0],
                    hi: [arc_len, band_h],
                },
            ));
            k.face_with_net_and_carrier(&verts, &fgeoms, net, tag);
        }
    }

    if !full {
        let cap0: Vec<usize> = (0..m).map(|i| vid[0][i]).collect();
        let capn: Vec<usize> = (0..m).map(|i| vid[n_stations - 1][i]).collect();
        meridian_caps(&mut k, &cap0, &capn, profile, geoms);
    }

    orient_outward(&mut k);
    k
}

/// Adds the ear-clipped cap triangles for a planar profile loop whose 3-D
/// vertex ids are `ring` and whose 2-D coordinates are `poly` (same order).
/// The two meridian caps of a partial revolution: one planar polygon each
/// when the profile is a simple polygon (a convex one for a quad), so a cap
/// carries no internal diagonals another face could take for boundary;
/// otherwise ear-clipped triangles (`LOOK_EARCLIP_CAPS=1` forces those).
pub(crate) fn meridian_caps(
    k: &mut AuthoredK,
    cap0: &[usize],
    capn: &[usize],
    profile: &[(f64, f64)],
    geoms: &[EdgeGeom],
) {
    let m = profile.len();
    let simple = is_simple_2d(profile);
    let quad_ok = m != 4 || {
        let mut sign = 0.0_f64;
        let mut ok = true;
        for i in 0..4 {
            let a = profile[i];
            let b = profile[(i + 1) % 4];
            let c = profile[(i + 2) % 4];
            let z = (b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0);
            if z.abs() <= f64::MIN_POSITIVE || (sign != 0.0 && sign * z < 0.0) {
                ok = false;
                break;
            }
            if sign == 0.0 {
                sign = z;
            }
        }
        ok
    };
    if std::env::var_os("LOOK_EARCLIP_CAPS").is_none() && simple && quad_ok {
        let cap_geoms = geoms.to_vec();
        k.face(cap0, &cap_geoms);
        let mut capn_rev = capn.to_vec();
        capn_rev.reverse();
        // Edge i of the reversed loop is old edge (2m - 2 - i) mod m.
        let rev_geoms: Vec<EdgeGeom> = (0..m).map(|i| cap_geoms[(2 * m - 2 - i) % m]).collect();
        k.face(&capn_rev, &rev_geoms);
    } else {
        // The revolve carrier has no Result channel (the lathe family consumes
        // it directly); a cap that cannot be triangulated therefore authors no
        // triangles and is caught by the boundary audit instead of dropping a
        // vertex. The loft/prism caps propagate the typed refusal directly.
        let _ = triangulate_cap(k, cap0, profile);
        let _ = triangulate_cap(k, capn, profile);
    }
}

pub(crate) fn triangulate_cap(
    k: &mut AuthoredK,
    ring: &[usize],
    poly: &[(f64, f64)],
) -> Result<(), Cause> {
    if ring.len() != poly.len() {
        return Err(inconclusive(
            RefusalKind::Conditioning,
            "cap ring and its 2-D polygon have different vertex counts",
        ));
    }
    for tri in earclip_checked(poly)? {
        let v = [ring[tri[0]], ring[tri[1]], ring[tri[2]]];
        k.face(&v, &[EdgeGeom::Line, EdgeGeom::Line, EdgeGeom::Line]);
    }
    Ok(())
}

/// Makes the authored `K` consistently oriented and then outward (positive
/// signed volume). The face windings an author writes are a construction
/// choice, not a claim; this pass propagates each face's orientation across
/// its shared edges so the two faces of every edge traverse it opposite ways,
/// then flips the whole surface if it bounds a negative volume. A surface that
/// is not consistently orientable keeps its authored windings and is caught by
/// [`AuthoredK::validate`].
pub(crate) fn orient_outward(k: &mut AuthoredK) {
    let nf = k.faces.len();
    let mut incidence: std::collections::BTreeMap<usize, Vec<(usize, bool)>> =
        std::collections::BTreeMap::new();
    for (fi, f) in k.faces.iter().enumerate() {
        for lp in std::iter::once(&f.loop_).chain(f.holes.iter()) {
            for h in lp {
                incidence.entry(h.edge).or_default().push((fi, h.forward));
            }
        }
    }
    let mut flipped = vec![false; nf];
    let mut visited = vec![false; nf];
    for start in 0..nf {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        let mut stack = vec![start];
        while let Some(fi) = stack.pop() {
            let half: Vec<(usize, bool)> = match k.faces.get(fi) {
                Some(f) => std::iter::once(&f.loop_)
                    .chain(f.holes.iter())
                    .flat_map(|lp| lp.iter())
                    .map(|h| (h.edge, h.forward))
                    .collect(),
                None => continue,
            };
            for (e, fwd) in half {
                let uses = match incidence.get(&e) {
                    Some(u) if u.len() == 2 => u.clone(),
                    _ => continue,
                };
                let cur = fwd ^ flipped[fi];
                for (nj, nfwd) in uses {
                    if nj == fi {
                        continue;
                    }
                    if let Some(slot) = visited.get(nj).copied() {
                        let want = !cur;
                        let s = nfwd ^ want;
                        if !slot {
                            visited[nj] = true;
                            flipped[nj] = s;
                            stack.push(nj);
                        }
                    }
                }
            }
        }
    }
    for (fi, &flip) in flipped.iter().enumerate() {
        if flip {
            k.reverse_face(fi);
        }
    }
    if k.signed_volume() < 0.0 {
        k.reverse();
    }
}

/// Applies a folded placement to a part-local point (T1).
pub(crate) fn place_point(place: &Placement, p: P3) -> P3 {
    let r = place.matrix().rows();
    [
        r[0][0] * p[0] + r[0][1] * p[1] + r[0][2] * p[2] + r[0][3],
        r[1][0] * p[0] + r[1][1] * p[1] + r[1][2] * p[2] + r[1][3],
        r[2][0] * p[0] + r[2][1] * p[1] + r[2][2] * p[2] + r[2][3],
    ]
}

// ---------------------------------------------------------------------------
// Dispatch and the recipe's own membership.
// ---------------------------------------------------------------------------

/// Builds the authored `K` for one recipe in its part-local frame.
pub(crate) fn build_local(recipe: &Recipe) -> Result<LeafBuilt, Cause> {
    match recipe {
        Recipe::Solid(spec) => {
            use crate::bd_bridge::SolidSpec;
            match spec {
                SolidSpec::Box { .. }
                | SolidSpec::Cylinder { .. }
                | SolidSpec::Cone { .. }
                | SolidSpec::Sphere { .. }
                | SolidSpec::Torus { .. } => analytic::build(spec),
                SolidSpec::Lathe { .. } | SolidSpec::SectionLathe { .. } => lathe::build(spec),
                SolidSpec::Prism { .. }
                | SolidSpec::SectionPrism { .. }
                | SolidSpec::TrimPrism { .. } => prism::build(spec),
                SolidSpec::Member { .. } => member::build(spec),
                SolidSpec::Loft { .. } => loft::build(spec),
                SolidSpec::ScrewSweep { .. } => loft::build_screw(spec),
                SolidSpec::Polyhedron { .. } => polyhedron::build(spec),
                SolidSpec::Tube { .. } => tube::build(spec),
            }
        }
        Recipe::Filleted { base, edges, r } => fillet::build(base, edges, *r),
        Recipe::BlendRewrite { .. } | Recipe::ShellRewrite { .. } => Err(refuse(
            RefusalKind::ProfileCollapse,
            "BlendRewrite/ShellRewrite is built directly by build_leaf",
        )),
    }
}

/// Builds the authored `K` for one recipe and applies the folded placement (the
/// det-sign-aware transform: a negative determinant reverses every face
/// orientation).
pub(crate) fn build_authored(recipe: &Recipe, place: &Placement) -> Result<LeafBuilt, Cause> {
    let mut built = super::materialize::get_or_build_local_leaf(recipe, || build_local(recipe))?;
    let r = place.matrix().rows();
    let finite = r.iter().all(|row| row.iter().all(|c| c.is_finite()));
    if !finite {
        return Err(refuse(
            RefusalKind::NonFinite,
            "placement matrix is not finite",
        ));
    }
    let det = place.matrix().linear_det();
    if !(det.abs() > 0.0) {
        return Err(refuse(
            RefusalKind::FrameSingular,
            "placement has a singular linear part",
        ));
    }
    for v in built.k.vertices.iter_mut() {
        *v = place_point(place, *v);
    }
    // The authored control nets are part-local geometry: fold the same
    // placement into every control point (the net is not a vertex list).
    for slot in built.k.nets.iter_mut() {
        if let Some(net) = slot {
            let Some(mapped) = net.map_points(|p| place_point(place, p)) else {
                return Err(refuse(
                    RefusalKind::NonFinite,
                    "placement maps an authored control net to a non-finite point",
                ));
            };
            *slot = Some(mapped);
        }
    }
    if place.det_sign() < 0 {
        built.k.reverse();
    }
    // A placement scales the authored volume bracket by |det| (rigid
    // placements are the unit case).
    let s = det.abs();
    built.volume = [built.volume[0] * s, built.volume[1] * s];
    Ok(built)
}

/// Whether the recipe's own analytic membership predicate contains the
/// part-local point `p`. `None` when the point is unsupported for the family.
pub(crate) fn recipe_contains(recipe: &Recipe, p: P3) -> Option<bool> {
    match recipe {
        Recipe::Solid(spec) => solid_contains(spec, p),
        // A fillet rounds the base's selected edges: the authored blend's own
        // membership when the blend is representable, the base's otherwise.
        Recipe::Filleted { base, edges, r } => fillet::contains(base, edges, *r, p),
        Recipe::BlendRewrite { .. } | Recipe::ShellRewrite { .. } => None,
    }
}

fn solid_contains(spec: &crate::bd_bridge::SolidSpec, p: P3) -> Option<bool> {
    use crate::bd_bridge::SolidSpec;
    let contained = match spec {
        SolidSpec::Box {
            length,
            width,
            height,
        } => p[0].abs() <= length * 0.5 && p[1].abs() <= width * 0.5 && p[2].abs() <= height * 0.5,
        SolidSpec::Cylinder {
            radius,
            height,
            axis,
        } => {
            let (along, radial) = axial(p, axis.as_str());
            along.abs() <= height * 0.5 && radial <= *radius
        }
        SolidSpec::Cone {
            bottom_radius,
            top_radius,
            height,
        } => cone_contains(*bottom_radius, *top_radius, *height, p),
        SolidSpec::Sphere { radius } => dot(p, p) <= radius * radius,
        SolidSpec::Torus { major, minor } => {
            let r = (p[0] * p[0] + p[1] * p[1]).sqrt();
            let d = r - major;
            d * d + p[2] * p[2] <= minor * minor
        }
        SolidSpec::Lathe { .. } | SolidSpec::SectionLathe { .. } => lathe::contains(spec, p)?,
        SolidSpec::Prism { .. } | SolidSpec::SectionPrism { .. } | SolidSpec::TrimPrism { .. } => {
            prism::contains(spec, p)?
        }
        SolidSpec::Member { .. } => member::contains(spec, p)?,
        SolidSpec::Loft { .. } => loft::contains(spec, p)?,
        SolidSpec::ScrewSweep { .. } => loft::contains_screw(spec, p)?,
        // The recorded boundary is the solid: no independent predicate.
        SolidSpec::Polyhedron { .. } | SolidSpec::Tube { .. } => return None,
    };
    Some(contained)
}

/// `(along-axis, radial)` coordinates of `p` in the recorded cylinder axis.
fn axial(p: P3, axis: &str) -> (f64, f64) {
    match axis {
        "x" => (p[0], (p[1] * p[1] + p[2] * p[2]).sqrt()),
        "y" => (p[1], (p[0] * p[0] + p[2] * p[2]).sqrt()),
        _ => (p[2], (p[0] * p[0] + p[1] * p[1]).sqrt()),
    }
}

fn cone_contains(bottom_radius: f64, top_radius: f64, height: f64, p: P3) -> bool {
    if p[2].abs() > height * 0.5 {
        return false;
    }
    // radius as a linear function of z from the bottom to the top.
    let t = (p[2] + height * 0.5) / height;
    let r_at = bottom_radius + (top_radius - bottom_radius) * t;
    let radial = (p[0] * p[0] + p[1] * p[1]).sqrt();
    radial <= r_at
}

// ---------------------------------------------------------------------------
// Refusal and verdict helpers.
// ---------------------------------------------------------------------------

/// A Disproven refusal: the recipe is provably not realizable as authored.
pub(crate) fn refuse(kind: RefusalKind, detail: &str) -> Cause {
    Cause::Local {
        backing: Backing::Disproven,
        kind,
        leaves: Vec::new(),
        evidence: Evidence {
            predicate: Some(detail.to_string()),
            ..Evidence::default()
        },
        partial: None,
    }
}

/// An Inconclusive refusal: a certificate could not be established (the input
/// is not provably good or bad).
pub(crate) fn inconclusive(kind: RefusalKind, detail: &str) -> Cause {
    Cause::Local {
        backing: Backing::Inconclusive,
        kind,
        leaves: Vec::new(),
        evidence: Evidence {
            predicate: Some(detail.to_string()),
            ..Evidence::default()
        },
        partial: None,
    }
}

/// An honest NotBuilt refusal naming the owning map link.
pub(crate) fn refuse_not_built(detail: &str) -> Cause {
    Cause::Local {
        backing: Backing::NotBuilt,
        kind: RefusalKind::Budget,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(detail.to_string()),
            ..Evidence::default()
        },
        partial: None,
    }
}

/// Builds one leaf solid (T0/T1). The `LeafSolid` witness is the content digest
/// of the authored `K`, so the checker can pin the produced object.
// @theorem T0,T1
pub(crate) fn build_leaf(recipe: &Recipe, place: &Placement) -> Result<LeafSolid, Cause> {
    if let Recipe::BlendRewrite {
        base,
        kind,
        handles,
    } = recipe
    {
        let table = super::eval_blend_rewrite(base, *kind, handles)?;
        return place_result_table_as_leaf(&table, place);
    }
    if let Recipe::ShellRewrite {
        base,
        thickness,
        opening_faces,
        mode,
    } = recipe
    {
        let table = super::eval_shell_rewrite(base, *thickness, opening_faces, *mode)?;
        return place_result_table_as_leaf(&table, place);
    }
    let built = build_authored(recipe, place)?;
    built.k.validate().map_err(|detail| {
        refuse(
            RefusalKind::WindingAuditFailed,
            &format!("authored leaf is not closed/oriented: {detail}"),
        )
    })?;
    let boundary = built.k.boundary().ok_or_else(|| {
        refuse(
            RefusalKind::WindingAuditFailed,
            "authored leaf boundary failed the RZ-29 incidence audit",
        )
    })?;
    Ok(LeafSolid::from_boundary(built.k.digest(), boundary))
}

/// Converts a rewritten [`truck_shapeops::boolean::result_table::ResultTable`]
/// into a placed [`LeafSolid`] carrying all exact rational nets and planar frames
/// so the rewritten result can re-enter a subsequent Boolean operation (P0e / M5-M7).
fn place_result_table_as_leaf(
    table: &truck_shapeops::boolean::result_table::ResultTable,
    place: &Placement,
) -> Result<LeafSolid, Cause> {
    let base_leaf = table.to_leaf_solid().ok_or_else(|| {
        refuse(
            RefusalKind::WindingAuditFailed,
            "rewritten boundary failed to convert into a LeafSolid",
        )
    })?;
    if is_identity_placement(place) {
        return Ok(base_leaf);
    }
    let src = base_leaf.boundary();
    let flip = place.det_sign() < 0;
    let vertices: Vec<[f64; 3]> = src
        .vertices()
        .iter()
        .map(|&p| place_point(place, p))
        .collect();
    let mut face_inputs = Vec::with_capacity(src.faces().len());
    for face in src.faces() {
        let mut outer = face.outer_loop().to_vec();
        let mut carriers = face.carriers().to_vec();
        let mut holes: Vec<Vec<usize>> = face.holes().to_vec();
        let mut hole_carriers: Vec<Vec<CarrierClass>> = face.hole_carriers().to_vec();
        let mut net = face
            .net()
            .and_then(|n| n.map_points(|p| place_point(place, p)));
        if flip {
            outer.reverse();
            carriers = reversed_edge_labels(&carriers);
            for h in &mut holes {
                h.reverse();
            }
            for hc in &mut hole_carriers {
                *hc = reversed_edge_labels(hc);
            }
            net = net.and_then(|n| n.reversed_loop(false));
        }
        let span_uv_domain = face.span_uv_domain().map(|proj| match proj {
            CarrierProjection::PlanarFrame { origin, e1, e2 } => {
                let o = place_point(place, origin);
                let p1 = place_point(
                    place,
                    [origin[0] + e1[0], origin[1] + e1[1], origin[2] + e1[2]],
                );
                let p2 = place_point(
                    place,
                    [origin[0] + e2[0], origin[1] + e2[1], origin[2] + e2[2]],
                );
                let mut ne1 = [p1[0] - o[0], p1[1] - o[1], p1[2] - o[2]];
                let mut ne2 = [p2[0] - o[0], p2[1] - o[1], p2[2] - o[2]];
                let l1 = (ne1[0] * ne1[0] + ne1[1] * ne1[1] + ne1[2] * ne1[2]).sqrt();
                let l2 = (ne2[0] * ne2[0] + ne2[1] * ne2[1] + ne2[2] * ne2[2]).sqrt();
                if l1 > 0.0 {
                    ne1 = [ne1[0] / l1, ne1[1] / l1, ne1[2] / l1];
                }
                if l2 > 0.0 {
                    ne2 = [ne2[0] / l2, ne2[1] / l2, ne2[2] / l2];
                }
                if flip {
                    std::mem::swap(&mut ne1, &mut ne2);
                }
                CarrierProjection::PlanarFrame {
                    origin: o,
                    e1: ne1,
                    e2: ne2,
                }
            }
            CarrierProjection::SpanUv { lo, hi } => CarrierProjection::SpanUv { lo, hi },
        });
        face_inputs.push(LeafFaceInput {
            loop_: outer,
            carriers,
            holes,
            hole_carriers,
            net,
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain,
        });
    }
    let boundary = LeafBoundary::from_face_inputs(vertices, face_inputs).ok_or_else(|| {
        refuse(
            RefusalKind::WindingAuditFailed,
            "placed rewritten boundary failed incidence audit",
        )
    })?;
    Ok(LeafSolid::from_boundary(
        placed_revision(table.revision(), place),
        boundary,
    ))
}

/// Per-edge labels of a loop after the loop's vertex order is reversed.
/// Edge `k` runs from vertex `k` to vertex `k + 1`; in the reversed loop it
/// runs from old vertex `n - 1 - k` to `n - 2 - k`, which is old edge
/// `n - 2 - k`, not `n - 1 - k`.
pub(crate) fn reversed_edge_labels<T: Copy>(labels: &[T]) -> Vec<T> {
    let n = labels.len();
    (0..n).map(|k| labels[(2 * n - 2 - k) % n]).collect()
}

/// The identity of a rewritten result placed by `place`: its content
/// revision together with the exact placement. Two placements of one rewrite
/// are different solids unless their matrices are bit-identical, so the
/// placement must be part of the key that interning compares.
fn placed_revision(revision: u64, place: &Placement) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    mix(&revision.to_le_bytes());
    for row in place.matrix().rows() {
        for c in row {
            mix(&c.to_bits().to_le_bytes());
        }
    }
    mix(&[place.det_sign() as u8]);
    h
}

pub(crate) fn is_identity_placement(place: &Placement) -> bool {
    let r = place.matrix().rows();
    let id = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    (0..4).all(|i| (0..4).all(|j| (r[i][j] - id[i][j]).abs() <= 1.0e-12))
}

/// RZ-29 seam probe: mint the widened `LeafSolid` for the analytic box fixture
/// exactly as R1 does, so an integration suite can drive the crate seam (the
/// boundary geometry is what R2's broadphase consumes). `#[doc(hidden)]`: the
/// production door is [`build_leaf`], reached from `realize_csg`.
#[doc(hidden)]
#[cfg(not(test))]
pub fn seam_analytic_box_leaf() -> Option<LeafSolid> {
    let recipe = Recipe::Solid(crate::bd_bridge::SolidSpec::Box {
        length: 2.0,
        width: 2.0,
        height: 2.0,
    });
    let value = serde_json::json!({
        "m": {
            "rows": [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ]
        },
        "det_sign": 1,
    });
    let place: Placement = serde_json::from_value(value).ok()?;
    build_leaf(&recipe, &place).ok()
}

/// One measured shared netted edge of the G-8 side-gap census.
#[derive(Clone, Debug, PartialEq)]
pub struct SideGapSample {
    /// The undirected authored edge, as sorted vertex indices.
    pub edge: (usize, usize),
    /// One incident netted face.
    pub face: usize,
    /// The other incident netted face.
    pub other_face: usize,
    /// The max model distance of the 9 sampled surface points.
    pub gap: f64,
}

/// The read-only G-8 shared-edge side-gap census of one produced leaf.
///
/// The census is measurement only: a gap above `tau_in` is recorded here and
/// never refuses the leaf (L2 decides).
#[derive(Clone, Debug, PartialEq)]
pub struct SideGapCensus {
    /// The number of shared edges measured.
    pub edges: usize,
    /// The largest measured side gap.
    pub max_gap: f64,
    /// The number of shared edges whose gap exceeds `tau_in`.
    pub over_tau: usize,
    /// The histogram over [`SIDE_GAP_BINS`].
    pub histogram: [usize; 6],
    /// Every measured edge, sorted by `(face, other_face, edge)`.
    pub samples: Vec<SideGapSample>,
}

/// The upper bounds of the side-gap histogram's bins; the last bin is open.
pub const SIDE_GAP_BINS: [&str; 6] = ["<1e-12", "<1e-9", "<1e-6", "<1e-3", "<1e-1", ">=1e-1"];

const SIDE_GAP_SAMPLES: usize = 9;

fn side_gap_bin(gap: f64) -> usize {
    if gap < 1.0e-12 {
        0
    } else if gap < 1.0e-9 {
        1
    } else if gap < 1.0e-6 {
        2
    } else if gap < 1.0e-3 {
        3
    } else if gap < 1.0e-1 {
        4
    } else {
        5
    }
}

/// The exact planar net of a flat polygon face that is not a quad (a cap
/// triangle of a revolved band, an n-gon cap): a degree-1 rectangle in the
/// face's own plane spanning the polygon, with the polygon as its trim
/// (`loop_uv`). A quad keeps the bilinear corner patch the cover builds for
/// it; a polygon that is not planar to 1e-9 of its size gets no net.
fn planar_polygon_net(vertices: &[P3], loop_: &[usize]) -> Option<RationalNet> {
    if loop_.len() < 3 || loop_.len() == 4 {
        return None;
    }
    planar_polygon_net_with_holes(vertices, loop_, &[]).0
}

fn planar_polygon_net_with_holes(
    vertices: &[P3],
    loop_: &[usize],
    holes: &[Vec<usize>],
) -> (Option<RationalNet>, Vec<[f64; 2]>, Vec<Vec<[f64; 2]>>) {
    let empty = || (None, Vec::new(), Vec::new());
    if loop_.len() < 3 {
        return empty();
    }
    let Some(points) = loop_
        .iter()
        .map(|&index| vertices.get(index).copied())
        .collect::<Option<Vec<P3>>>()
    else {
        return empty();
    };
    let mut hole_pts: Vec<Vec<P3>> = Vec::with_capacity(holes.len());
    for hole in holes {
        if hole.len() < 3 {
            return empty();
        }
        let Some(hp) = hole
            .iter()
            .map(|&index| vertices.get(index).copied())
            .collect::<Option<Vec<P3>>>()
        else {
            return empty();
        };
        hole_pts.push(hp);
    }
    let sub = |a: P3, b: P3| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: P3, b: P3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |a: P3, b: P3| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    // Newell normal: robust for any simple planar polygon.
    let mut normal = [0.0; 3];
    for (index, &a) in points.iter().enumerate() {
        let b = points[(index + 1) % points.len()];
        normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
        normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
        normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let length = dot(normal, normal).sqrt();
    if !(length > 0.0) {
        return empty();
    }
    let normal = normal.map(|c| c / length);
    let origin = points[0];
    let edge = sub(points[1], origin);
    let along = dot(edge, edge).sqrt();
    if !(along > 0.0) {
        return empty();
    }
    let e1 = edge.map(|c| c / along);
    let e2 = cross(normal, e1);
    let size = points
        .iter()
        .chain(hole_pts.iter().flatten())
        .map(|&p| dot(sub(p, origin), sub(p, origin)).sqrt())
        .fold(0.0_f64, f64::max)
        .max(f64::MIN_POSITIVE);
    let planar_tol = 1.0e-9 * size; // H-3: planarity check scaled by polygon extent `size`
    if points
        .iter()
        .chain(hole_pts.iter().flatten())
        .any(|&p| dot(sub(p, origin), normal).abs() > planar_tol)
    {
        return empty();
    }
    let local: Vec<[f64; 2]> = points
        .iter()
        .map(|&p| [dot(sub(p, origin), e1), dot(sub(p, origin), e2)])
        .collect();
    let local_holes: Vec<Vec<[f64; 2]>> = hole_pts
        .iter()
        .map(|hp| {
            hp.iter()
                .map(|&p| [dot(sub(p, origin), e1), dot(sub(p, origin), e2)])
                .collect()
        })
        .collect();
    let (mut s0, mut s1, mut t0, mut t1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for &[s, t] in local.iter().chain(local_holes.iter().flatten()) {
        s0 = s0.min(s);
        s1 = s1.max(s);
        t0 = t0.min(t);
        t1 = t1.max(t);
    }
    let (ds, dt) = (s1 - s0, t1 - t0);
    if !(ds > 0.0 && dt > 0.0) {
        return empty();
    }
    let corner = |s: f64, t: f64| -> P3 {
        [
            origin[0] + s * e1[0] + t * e2[0],
            origin[1] + s * e1[1] + t * e2[1],
            origin[2] + s * e1[2] + t * e2[2],
        ]
    };
    // Control points ordered `i + 2 * j` (u fastest).
    let control = vec![
        corner(s0, t0),
        corner(s1, t0),
        corner(s0, t1),
        corner(s1, t1),
    ];
    let to_uv = |&[s, t]: &[f64; 2]| {
        [
            ((s - s0) / ds).clamp(0.0, 1.0),
            ((t - t0) / dt).clamp(0.0, 1.0),
        ]
    };
    let loop_uv: Vec<[f64; 2]> = local.iter().map(to_uv).collect();
    let hole_uvs: Vec<Vec<[f64; 2]>> = local_holes
        .iter()
        .map(|lh| lh.iter().map(to_uv).collect())
        .collect();
    let Some(net) = RationalNet::from_parts(
        1,
        1,
        vec![0.0, 0.0, 1.0, 1.0],
        vec![0.0, 0.0, 1.0, 1.0],
        control,
        vec![1.0; 4],
        loop_uv.clone(),
    ) else {
        return empty();
    };
    truck_shapeops::boolean::witness::event("leaf", "planar_polygon_net"); // @witness(leaf.planar_polygon_net)
    (Some(net), loop_uv, hole_uvs)
}

fn net_patch(net: &RationalNet) -> Option<RationalPatch> {
    let (degree_u, degree_v) = net.degrees();
    RationalPatch::new(
        net.points().to_vec(),
        net.weights().to_vec(),
        degree_u,
        degree_v,
    )
    .ok()
}

fn model_distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// The corner gap `max_k |S(loop_uv[k]) - V[k]|` of every netted face, in face
/// order (G-8 T0(b)(a), spec §18.3). A face whose net cannot be evaluated is
/// omitted: only single-span Bezier nets are authored by the R1 builders.
pub fn g8_corner_gap_census(out: &LeafSolid) -> Vec<(usize, f64)> {
    let boundary = out.boundary();
    let mut out_gaps = Vec::new();
    for (fi, face) in boundary.faces().iter().enumerate() {
        let Some(net) = face.net() else {
            continue;
        };
        let Some(patch) = net_patch(net) else {
            continue;
        };
        let loop_ = face.loop_();
        let uv = net.loop_uv();
        if uv.len() != loop_.len() {
            out_gaps.push((fi, f64::INFINITY));
            continue;
        }
        let mut worst = 0.0f64;
        for (index, &vertex_index) in loop_.iter().enumerate() {
            let Some(vertex) = boundary.vertices().get(vertex_index) else {
                worst = f64::INFINITY;
                break;
            };
            let [u, v] = uv[index];
            let Ok(point) = patch.eval(u, v) else {
                worst = f64::INFINITY;
                break;
            };
            worst = worst.max(model_distance(point, *vertex));
        }
        out_gaps.push((fi, worst));
    }
    out_gaps
}

/// The read-only G-8 shared-edge side-gap census (G-8 T0(b)(b)).
///
/// For every edge used by two netted faces, the edge is evaluated on both
/// faces' exact surfaces along each face's own `loop_uv` segment at
/// [`SIDE_GAP_SAMPLES`] points, and the maximum model distance is recorded. The
/// straight chord between the two vertices is never used: that polygon proxy
/// carries the spline sagitta GM-3B measured at up to 0.335.
pub fn g8_shared_edge_side_gap_census(out: &LeafSolid) -> SideGapCensus {
    let boundary = out.boundary();
    let tau_in = truck_epistemics::Policy::default_construction().tau_in;
    let mut uses: std::collections::BTreeMap<(usize, usize), Vec<(usize, usize)>> =
        std::collections::BTreeMap::new();
    for (fi, face) in boundary.faces().iter().enumerate() {
        if face.net().is_none() {
            continue;
        }
        let loop_ = face.loop_();
        let count = loop_.len();
        for index in 0..count {
            let a = loop_[index];
            let b = loop_[(index + 1) % count];
            let key = if a <= b { (a, b) } else { (b, a) };
            uses.entry(key).or_default().push((fi, index));
        }
    }
    let mut samples = Vec::new();
    for (edge, incident) in uses {
        if incident.len() != 2 {
            continue;
        }
        let (face_a, pos_a) = incident[0];
        let (face_b, pos_b) = incident[1];
        if face_a == face_b {
            continue;
        }
        let (Some(left), Some(right)) =
            (boundary.faces().get(face_a), boundary.faces().get(face_b))
        else {
            continue;
        };
        let (Some(net_left), Some(net_right)) = (left.net(), right.net()) else {
            continue;
        };
        let (Some(patch_left), Some(patch_right)) = (net_patch(net_left), net_patch(net_right))
        else {
            continue;
        };
        let count_left = left.loop_().len();
        let count_right = right.loop_().len();
        if net_left.loop_uv().len() != count_left
            || net_right.loop_uv().len() != count_right
            || count_left == 0
            || count_right == 0
        {
            continue;
        }
        // Parameterize the shared edge from the canonical low vertex to the
        // high vertex on BOTH faces, using `side_start_uv` so a pole edge
        // leaves at its departure parameter rather than its arrival parameter.
        let left_uv = net_left.loop_uv();
        let right_uv = net_right.loop_uv();
        let left_start = net_left.side_start_uv(left_uv);
        let right_start = net_right.side_start_uv(right_uv);
        let left_next = (pos_a + 1) % count_left;
        let right_next = (pos_b + 1) % count_right;
        let (from_left, to_left) = if left.loop_()[pos_a] == edge.0 {
            (left_start[pos_a], left_uv[left_next])
        } else {
            (left_uv[left_next], left_start[pos_a])
        };
        let (from_right, to_right) = if right.loop_()[pos_b] == edge.0 {
            (right_start[pos_b], right_uv[right_next])
        } else {
            (right_uv[right_next], right_start[pos_b])
        };
        let mut gap = 0.0f64;
        for step in 0..SIDE_GAP_SAMPLES {
            let t = step as f64 / (SIDE_GAP_SAMPLES - 1) as f64;
            let uv_left = [
                from_left[0] + t * (to_left[0] - from_left[0]),
                from_left[1] + t * (to_left[1] - from_left[1]),
            ];
            let uv_right = [
                from_right[0] + t * (to_right[0] - from_right[0]),
                from_right[1] + t * (to_right[1] - from_right[1]),
            ];
            let (Ok(a), Ok(b)) = (
                patch_left.eval(uv_left[0], uv_left[1]),
                patch_right.eval(uv_right[0], uv_right[1]),
            ) else {
                gap = f64::INFINITY;
                break;
            };
            gap = gap.max(model_distance(a, b));
        }
        samples.push(SideGapSample {
            edge,
            face: face_a,
            other_face: face_b,
            gap,
        });
    }
    samples.sort_by(|a, b| (a.face, a.other_face, a.edge).cmp(&(b.face, b.other_face, b.edge)));
    let mut histogram = [0usize; 6];
    let mut max_gap = 0.0f64;
    let mut over_tau = 0usize;
    for sample in &samples {
        histogram[side_gap_bin(sample.gap)] += 1;
        max_gap = max_gap.max(sample.gap);
        if sample.gap > tau_in {
            over_tau += 1;
        }
    }
    SideGapCensus {
        edges: samples.len(),
        max_gap,
        over_tau,
        histogram,
        samples,
    }
}

/// G-8 probe: reverse one netted face twice and return the `K` digest before
/// and after. `#[doc(hidden)]`: an integration-test probe of the reversal
/// primitive's involution law, never a production door.
#[doc(hidden)]
#[cfg(feature = "test-internals")]
pub fn g8_reverse_twice_digest(recipe: &Recipe, place: &Placement) -> Option<(u64, u64)> {
    let mut built = build_authored(recipe, place).ok()?;
    let fi = built.k.nets.iter().position(|net| net.is_some())?;
    let before = built.k.digest();
    built.k.reverse_face(fi);
    built.k.reverse_face(fi);
    Some((before, built.k.digest()))
}

/// The R1 postcondition: closed, oriented, Euler characteristic = authored,
/// signed volume > 0, membership agrees with the recipe's own patches at the
/// authored probe points, and the witness pins the built `K`.
// @check check_leaf
pub fn check_leaf(
    out: &LeafSolid,
    input: (&Recipe, &Placement),
) -> ClaimVerdict<(), Violation, Reason> {
    let (recipe, place) = input;
    let built = match build_authored(recipe, place) {
        Ok(b) => b,
        Err(cause) => {
            return ClaimVerdict::Inconclusive(Reason {
                kind: cause.kind(),
                detail: format!("R1 input refused: {cause:?}"),
            });
        }
    };

    if built.k.digest() != out.witness() {
        return disprove(
            RefusalKind::ClaimRefuted,
            "LeafSolid witness is not the digest of the recipe's authored K",
        );
    }

    // The widened seam carries geometry, not only the digest: the certified
    // boundary must name exactly the authored K's vertices and faces.
    if out.boundary().faces().len() != built.k.faces.len()
        || out.boundary().vertices().len() != built.k.vertices.len()
    {
        return disprove(
            RefusalKind::ClaimRefuted,
            "LeafSolid boundary is not the recipe's authored K",
        );
    }

    if let Err(detail) = built.k.validate() {
        return disprove(RefusalKind::WindingAuditFailed, &detail);
    }

    if built.k.euler() != built.chi {
        return disprove(
            RefusalKind::ClaimRefuted,
            &format!(
                "Euler characteristic {} != authored {}",
                built.k.euler(),
                built.chi
            ),
        );
    }

    let vol = built.k.signed_volume();
    if !(vol > 0.0) {
        return disprove(
            RefusalKind::WindingAuditFailed,
            &format!("signed volume {vol} is not positive"),
        );
    }
    if vol < built.volume[0] || vol > built.volume[1] {
        return disprove(
            RefusalKind::ClaimRefuted,
            &format!(
                "signed volume {vol} outside authored bracket [{}, {}]",
                built.volume[0], built.volume[1]
            ),
        );
    }

    for (n, &local) in built.probes.iter().enumerate() {
        let Some(expected) = recipe_contains(recipe, local) else {
            continue;
        };
        let actual = built.k.point_inside(place_point(place, local));
        if expected != actual {
            return disprove(
                RefusalKind::ClaimRefuted,
                &format!(
                    "membership probe {n} at {local:?}: recipe says {expected}, K says {actual}"
                ),
            );
        }
    }

    // T0(b)(a): loop/chart consistency of the produced netted faces (G-8). The
    // authored net must name the same vertex each loop position names (I-LC).
    let tau_in = truck_epistemics::Policy::default_construction().tau_in;
    if let Some(&(face, gap)) = g8_corner_gap_census(out)
        .iter()
        .max_by(|left, right| left.1.total_cmp(&right.1))
    {
        if gap > tau_in {
            return disprove(
                RefusalKind::ClaimRefuted,
                &format!("loop/chart mismatch on face {face}: corner gap {gap}"),
            );
        }
    }

    // T0(b)(b), the shared netted edge side gap, is a record-only measurement
    // and is NOT run here: it evaluates every shared edge on both faces'
    // surfaces, and running it on every R1 check made the real-mono leaf
    // tests exceed the 40-min cargo queue limit (G-8 amendment, orchestrator).
    // It is read through `g8_shared_edge_side_gap_census` by the measurement
    // test and by geometry-map packets.

    ClaimVerdict::Proven(())
}

fn disprove(kind: RefusalKind, detail: &str) -> ClaimVerdict<(), Violation, Reason> {
    ClaimVerdict::Disproven(Violation {
        kind,
        detail: detail.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bd_bridge::{ProfileEdge, SolidSpec};
    use crate::csg::{Placement, Recipe};

    // `Placement`'s constructor is producer-only (G3), so tests reach the
    // recorded serde form the same way a normalized tree does.
    fn placement(rows: [[f64; 4]; 4], det_sign: i8) -> Placement {
        let value = serde_json::json!({ "m": { "rows": rows }, "det_sign": det_sign });
        serde_json::from_value(value).expect("a recorded placement deserializes")
    }

    #[test]
    fn a_partial_lathe_has_one_planar_face_per_meridian_cap() {
        // An L-shaped profile: its meridian caps are non-convex polygons. Each
        // is one face; no internal diagonal another face could imprint.
        let profile = [
            (20.0, 0.0),
            (30.0, 0.0),
            (30.0, -25.0),
            (32.0, -25.0),
            (32.0, -50.0),
            (20.0, -50.0),
        ];
        let geoms = vec![EdgeGeom::Line; profile.len()];
        let k = revolve_profile(&profile, &geoms, 180.0, 0.0, RING_SEGMENTS);
        let caps = k
            .faces
            .iter()
            .filter(|face| face.loop_.len() == profile.len())
            .count();
        assert_eq!(caps, 2, "two single-polygon meridian caps");
        assert!(
            k.faces
                .iter()
                .all(|face| face.loop_.len() >= 4 || face.loop_.len() == profile.len()),
            "no cap triangles"
        );
    }

    #[test]
    fn a_mirrored_rewrite_keeps_each_edge_carrier_on_its_own_edge() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("placed_fillet_copy.tree.json");
        let tree: crate::bd_bridge::TreeNode =
            serde_json::from_str(&std::fs::read_to_string(&path).expect("fixture")).expect("tree");
        let crate::bd_bridge::TreeNode::BlendRewrite { blend_rewrite } = tree else {
            panic!("the fixture is a blend rewrite");
        };
        assert_eq!(blend_rewrite.kind, "fillet");
        let recipe = Recipe::BlendRewrite {
            base: blend_rewrite.base.clone(),
            kind: crate::csg::BlendRewriteKind::Fillet {
                radius: blend_rewrite.size,
            },
            handles: blend_rewrite.handles.clone(),
        };
        let mirror = placement(
            [
                [-1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
            -1,
        );
        let plain = build_leaf(&recipe, &identity()).expect("the rewrite builds");
        let mirrored = build_leaf(&recipe, &mirror).expect("the mirrored rewrite builds");
        let key = |a: [f64; 3], b: [f64; 3]| {
            let q = |p: [f64; 3]| p.map(|c| (c * 1.0e6).round() as i64);
            let (a, b) = (q(a), q(b));
            if a <= b { (a, b) } else { (b, a) }
        };
        let flip = |p: [f64; 3]| [-p[0], p[1], p[2]];
        // Two faces may label their shared edge differently (a fillet's rim
        // is an arc on the fillet, a line on a planar neighbour's chord), so
        // each mirrored face is compared with its own source face.
        let (pv, mv) = (plain.boundary().vertices(), mirrored.boundary().vertices());
        assert_eq!(
            plain.boundary().faces().len(),
            mirrored.boundary().faces().len()
        );
        let mut curved = 0usize;
        for (source, image) in plain
            .boundary()
            .faces()
            .iter()
            .zip(mirrored.boundary().faces())
        {
            let mut expected = std::collections::HashMap::new();
            let lp = source.outer_loop();
            for (k, carrier) in source.carriers().iter().enumerate() {
                let (a, b) = (pv[lp[k]], pv[lp[(k + 1) % lp.len()]]);
                expected.insert(key(flip(a), flip(b)), *carrier);
                curved += usize::from(*carrier != CarrierClass::Line);
            }
            let lp = image.outer_loop();
            for (k, carrier) in image.carriers().iter().enumerate() {
                let (a, b) = (mv[lp[k]], mv[lp[(k + 1) % lp.len()]]);
                assert_eq!(
                    expected.get(&key(a, b)),
                    Some(carrier),
                    "edge {k} of a face"
                );
            }
        }
        assert!(curved > 0, "the fillet has curved edges");
    }

    fn identity() -> Placement {
        placement(
            [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
            1,
        )
    }

    fn box_recipe() -> Recipe {
        Recipe::Solid(SolidSpec::Box {
            length: 2.0,
            width: 2.0,
            height: 2.0,
        })
    }

    #[test]
    fn authored_box_is_closed_oriented_and_checked() {
        let built = build_authored(&box_recipe(), &identity()).expect("box builds");
        assert_eq!(built.k.euler(), 2);
        assert!(built.k.validate().is_ok());
        assert!((built.k.signed_volume() - 8.0).abs() < 1e-9);
        let leaf = build_leaf(&box_recipe(), &identity()).expect("leaf builds");
        let verdict = check_leaf(&leaf, (&box_recipe(), &identity()));
        assert!(matches!(verdict, ClaimVerdict::Proven(())));
    }

    #[test]
    fn a_negative_determinant_placement_stays_outward() {
        let mirror = placement(
            [
                [-1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
            -1,
        );
        let built = build_authored(&box_recipe(), &mirror).expect("box builds");
        assert!(built.k.signed_volume() > 0.0);
        assert_eq!(built.k.euler(), 2);
    }

    #[test]
    fn a_leaked_edge_is_named_by_the_validator() {
        let mut k = AuthoredK::default();
        let v0 = k.vertex([0.0, 0.0, 0.0]);
        let v1 = k.vertex([1.0, 0.0, 0.0]);
        let v2 = k.vertex([0.0, 1.0, 0.0]);
        let v3 = k.vertex([1.0, 1.0, 0.0]);
        // Two faces share the diagonal but fail to close the boundary: every
        // edge is used once, so the validator must name an edge.
        k.face(&[v0, v1, v2], &[EdgeGeom::Line; 3]);
        k.face(&[v1, v3, v2], &[EdgeGeom::Line; 3]);
        let err = k.validate().expect_err("open surface is invalid");
        assert!(err.contains("edge"), "validator names the edge: {err}");
    }

    #[test]
    fn earclip_triangulates_a_non_convex_hexagon_into_n_minus_two_triangles() {
        let poly = [
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 1.0),
            (1.0, 1.0),
            (1.0, 3.0),
            (0.0, 3.0),
        ];
        let tris = earclip_checked(&poly).expect("a simple hexagon triangulates");
        assert_eq!(tris.len(), 4);
    }

    #[test]
    fn earclip_refuses_a_self_intersecting_ring_without_dropping_a_vertex() {
        // The bowtie's diagonals cross: no ear-clipped cap exists. The
        // triangulator must refuse typed rather than drop a boundary vertex
        // (the corruption class that produced a misleading Disproven).
        let bowtie = [(0.0, 0.0), (2.0, 2.0), (2.0, 0.0), (0.0, 2.0)];
        match earclip_checked(&bowtie) {
            Err(Cause::Local { backing, kind, .. }) => {
                assert_eq!(backing, Backing::Inconclusive);
                assert_eq!(kind, RefusalKind::Conditioning);
            }
            other => panic!("a self-intersecting cap must refuse typed: {other:?}"),
        }
        // The compatibility door never invents a triangulation either.
        assert!(earclip(&bowtie).is_empty());
    }

    // RZ-37 reconciliation witnesses. These live here (not in `loft.rs`) so
    // the loft source stays under the G9 file cap while the tests still drive
    // the real recipe-to-K authoring door.
    fn square(z: f64, side: f64) -> Vec<ProfileEdge> {
        let h = side * 0.5;
        vec![
            ProfileEdge::Line {
                a: [-h, -h, z],
                b: [h, -h, z],
            },
            ProfileEdge::Line {
                a: [h, -h, z],
                b: [h, h, z],
            },
            ProfileEdge::Line {
                a: [h, h, z],
                b: [-h, h, z],
            },
            ProfileEdge::Line {
                a: [-h, h, z],
                b: [-h, -h, z],
            },
        ]
    }

    fn split_square(z: f64, side: f64) -> Vec<ProfileEdge> {
        let h = side * 0.5;
        vec![
            ProfileEdge::Line {
                a: [-h, -h, z],
                b: [0.0, -h, z],
            },
            ProfileEdge::Line {
                a: [0.0, -h, z],
                b: [h, -h, z],
            },
            ProfileEdge::Line {
                a: [h, -h, z],
                b: [h, h, z],
            },
            ProfileEdge::Line {
                a: [h, h, z],
                b: [-h, h, z],
            },
            ProfileEdge::Line {
                a: [-h, h, z],
                b: [-h, -h, z],
            },
        ]
    }

    fn spec_sections(spec: &SolidSpec) -> Vec<Vec<ProfileEdge>> {
        match spec {
            SolidSpec::Loft { sections, .. } => sections.clone(),
            _ => panic!("the fixture is a loft"),
        }
    }

    #[test]
    fn an_edge_count_mismatch_is_refined_by_a_referenced_split() {
        let spec = SolidSpec::Loft {
            sections: vec![square(0.0, 2.0), split_square(1.0, 2.0)],
            closed: false,
            reconcile: true,
        };
        let built = super::loft::build(&spec).expect("the edge-count mismatch is refined");
        assert!(built.k.validate().is_ok());
        assert_eq!(built.k.vertices.len(), 10, "five dense points per station");
        assert!(built.k.reconciliation_fired());
        let correspondence = built.k.correspondence();
        assert_eq!(correspondence.len(), 2);
        assert_eq!(correspondence[1].shift, 0);
        let insertions = &correspondence[0].insertions;
        assert_eq!(
            insertions.len(),
            1,
            "one referenced split equalizes the runs"
        );
        let split = insertions[0];
        assert_eq!(split.run, 0, "the split names the original recorded run");
        assert!(split.t > 0.0 && split.t < 1.0);
        assert_eq!(built.k.vertices[1], [0.0, -1.0, 0.0]);
        assert_eq!(built.k.vertices[2], [1.0, -1.0, 0.0]);
        let again = super::loft::build(&spec).expect("the second run builds");
        assert_eq!(again.k.digest(), built.k.digest());
        assert_eq!(again.k.correspondence(), built.k.correspondence());
    }

    #[test]
    fn reconcile_false_honors_the_declared_seams_verbatim() {
        let first = square(0.0, 2.0);
        let second = square(1.0, 2.0);
        let mut rotated = second[1..].to_vec();
        rotated.push(second[0].clone());
        let spec = SolidSpec::Loft {
            sections: vec![first, rotated],
            closed: false,
            reconcile: false,
        };
        let built = super::loft::build(&spec).expect("the verbatim path builds");
        assert!(!built.k.reconcile_flag());
        assert!(!built.k.reconciliation_fired());
        assert!(built.k.correspondence().is_empty());
        assert!(built.k.validate().is_ok());
        let again = super::loft::build(&spec).expect("the second verbatim run builds");
        assert_eq!(again.k.digest(), built.k.digest());
        let reconciled_spec = SolidSpec::Loft {
            sections: spec_sections(&spec),
            closed: false,
            reconcile: true,
        };
        let reconciled =
            super::loft::build(&reconciled_spec).expect("the reconciled build succeeds");
        assert_ne!(built.k.digest(), reconciled.k.digest());
    }

    #[test]
    fn a_cyclic_seam_origin_is_reconciled_and_recorded() {
        let first = square(0.0, 2.0);
        let second = square(1.0, 2.0);
        let mut rotated = second[1..].to_vec();
        rotated.push(second[0].clone());
        let spec = SolidSpec::Loft {
            sections: vec![first, rotated],
            closed: false,
            reconcile: true,
        };
        let built = super::loft::build(&spec).expect("a recorded seam shift reconciles");
        assert!(built.k.validate().is_ok());
        assert!(built.k.reconciliation_fired());
        let correspondence = built.k.correspondence();
        assert_eq!(correspondence.len(), 2);
        assert_eq!(correspondence[0].shift, 0);
        assert_eq!(correspondence[1].shift, 3);
        assert!(correspondence[1].insertions.is_empty());
        let recipe = Recipe::Solid(spec.clone());
        let leaf = build_leaf(&recipe, &identity()).expect("the reconciled leaf builds");
        let verdict = check_leaf(&leaf, (&recipe, &identity()));
        assert!(matches!(verdict, ClaimVerdict::Proven(())), "{verdict:?}");
        let again = super::loft::build(&spec).expect("the second run builds");
        assert_eq!(again.k.digest(), built.k.digest());
        assert_eq!(again.k.correspondence(), built.k.correspondence());
    }

    #[test]
    fn full_cone_revolve_emits_exact_pole_nets_across_scales() {
        let scales = [1.0e-3, 1.0, 1.0e3]; // H-3: test multi-scale ladder
        for scale in scales {
            let spec = SolidSpec::Cone {
                bottom_radius: 2.0 * scale,
                top_radius: 0.0,
                height: 3.0 * scale,
            };
            let recipe = Recipe::Solid(spec);
            let leaf = build_leaf(&recipe, &identity()).expect("full cone builds");
            let verdict = check_leaf(&leaf, (&recipe, &identity()));
            assert!(
                matches!(verdict, ClaimVerdict::Proven(())),
                "scale {scale}: {verdict:?}"
            );
            let pole_faces = leaf
                .boundary()
                .faces()
                .iter()
                .filter(|f| f.net().is_some_and(|n| n.pole().is_some()))
                .count();
            assert_eq!(
                pole_faces, 4,
                "four exact conic pole sectors at scale {scale}"
            );
            let gaps = g8_corner_gap_census(&leaf);
            let max_gap = gaps.iter().map(|&(_, g)| g).fold(0.0_f64, f64::max);
            assert!(
                max_gap <= 1.0e-12 * scale, // H-3: test gap scaled by cone scale
                "scale {scale} max_gap {max_gap}"
            );
        }
    }
}
