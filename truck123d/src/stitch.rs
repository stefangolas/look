//! BO-030 — the operand stitcher (S3): `SolidSpec` patch rows → truck-topology
//! solids.
//!
//! The extractor (`bd_bridge::extract_local_patches`) produces the exact,
//! closed tensor-Bernstein 2-cycle of every mono carrier, plus the sewing-grade
//! provenance vocabulary (`BoundaryRowProvenance` / `BoundaryEdgeId`). This
//! module is the L2..L6 chain that turns those rows into a real canonical
//! `Solid`:
//!
//! - **L2** each row net is dehomogenized and lifted to its exact clamped
//!   homogeneous B-spline (`BSplineSurface<Point3>`, the tensor Bernstein form
//!   is a single Bézier patch);
//! - **L3** the four boundary curves of each patch are interned: vertices by
//!   the D4 column tolerance `τ_col = 0.1 mm`, edges by their (interned) vertex
//!   pair, so two patches that share a native seam share one `Edge` handle
//!   (the `Vertex::id`/`Edge::id` Arc-identity rule);
//! - **L4** a `Face` is built per patch; its orientation is DERIVED from the
//!   patch surface normal against the solid centre (the rows' `orientation`
//!   field is nominal `+1` and is never trusted);
//! - **L5** the shell must certify [`ShellCondition::Closed`];
//! - **L6** `Solid::try_new` accepts, then the BO-020 [`StitchedSolid`]
//!   constructor re-checks the closed gate.
//!
//! A degenerate boundary curve (the collapsed apex edge of a cap fan) is a
//! self-loop: it is dropped from the wire, leaving the shared apex vertex to
//! close the loop. This is the `interior_loop` self-loop hazard handled at the
//! stitch boundary rather than written into the topology.
//!
//! House rule H-1 (`clippy::unwrap_used` denied). Every float comparison
//! carries `// H-3` on the same line.

#![deny(clippy::unwrap_used)]

use std::collections::HashMap;

use truck_base::cgmath64::Point3;
use truck_base::evidence::{Budget, Refusal};
use truck_geometry::base::{ParametricSurface, ParametricSurface3D};
use truck_geometry::canonical::{Curve, Surface};
use truck_geometry::nurbs::{BSplineCurve, BSplineSurface, KnotVec};
use truck_geometry::specifieds::Line;
use truck_shapeops::facade::{Mode, boolean_op};
use truck_topology::{Edge, Face, Shell, Solid, Vertex, Wire};

use crate::bd_bridge::{self, BoundaryAxis, LocalPatches, SolidSpec};
use crate::bo020_shim::{BoundaryEdgeId, StitchProvenance, StitchedSolid};

/// The D4 column tolerance (mm): two boundary points closer than this intern to
/// the same vertex.
pub const TAU_COL: f64 = 0.1;

/// Why a stitcher stage refused. The stage is the measurement instrument; the
/// cases are never collapsed.
#[derive(Debug, Clone, PartialEq)]
pub enum StitchRefusal {
    /// The extractor refused the carrier (carried through from `bd_bridge`).
    Extraction,
    /// The carrier extracted to zero rows.
    Empty,
    /// Patch `index`'s net is not a well-formed `>= 2 x >= 2` surface.
    Patch(usize),
    /// Patch `index`'s wire failed the face admission gate.
    Face(usize),
    /// `Solid::try_new` refused (shell not closed / not connected / singular).
    Solid,
    /// The BO-020 `StitchedSolid` closed-shell gate refused.
    Shell,
}

/// RZ-00: the operand-stitch refusal detail the emit leg carried ERASED before
/// this packet. `StitchRefusal` has Debug only (the packet forbids adding
/// `Display`, a public-surface change), so the variant is rendered with the
/// explicit `StitchRefusal::` name and paired with the refused operand's
/// fingerprint -- its `SolidSpec` variant plus local bbox extent -- because the
/// n-ary fold's operand index is not reachable from the depth-1 stitch site
/// (the caller carries only the operand node). The result is truncated to 300
/// chars. Behind `LOOK_FIXTURE_DUMP` it also dumps the `SolidSpec` as a leaf
/// fixture (RZ-00 task 2).
pub fn operand_stitch_refusal_detail(solid: &SolidSpec, stitch_err: &StitchRefusal) -> String {
    let kind = solid_variant_name(solid);
    let extent = match crate::bd_bridge::solid_local_bbox(solid) {
        Ok([lo, hi]) => format!(
            "[{:.3},{:.3},{:.3}]",
            hi[0] - lo[0],
            hi[1] - lo[1],
            hi[2] - lo[2]
        ),
        Err(_) => "unknown".to_string(),
    };
    let detail = format!(
        "operand stitch refused: StitchRefusal::{stitch_err:?} operand={kind} bbox={extent}"
    );
    dump_leaf_fixture(solid, kind);
    truncate_refusal_detail(detail)
}

/// RZ-00: truncates a refusal detail to the packet's 300-char budget on a char
/// boundary.
pub fn truncate_refusal_detail(mut detail: String) -> String {
    const LIMIT: usize = 300;
    if detail.len() > LIMIT {
        let mut end = LIMIT;
        while end > 0 && !detail.is_char_boundary(end) {
            end -= 1;
        }
        detail.truncate(end);
    }
    detail
}

/// RZ-00: the `SolidSpec` variant name (the operand fingerprint's kind).
fn solid_variant_name(solid: &SolidSpec) -> &'static str {
    match solid {
        SolidSpec::Box { .. } => "Box",
        SolidSpec::Cylinder { .. } => "Cylinder",
        SolidSpec::Cone { .. } => "Cone",
        SolidSpec::Sphere { .. } => "Sphere",
        SolidSpec::Torus { .. } => "Torus",
        SolidSpec::Lathe { .. } => "Lathe",
        SolidSpec::SectionLathe { .. } => "SectionLathe",
        SolidSpec::Prism { .. } => "Prism",
        SolidSpec::SectionPrism { .. } => "SectionPrism",
        SolidSpec::TrimPrism { .. } => "TrimPrism",
        SolidSpec::Loft { .. } => "Loft",
        SolidSpec::Member { .. } => "Member",
        SolidSpec::ScrewSweep { .. } => "ScrewSweep",
        SolidSpec::Polyhedron { .. } => "Polyhedron",
        SolidSpec::Tube { .. } => "Tube",
    }
}

/// RZ-00 task 2: behind `LOOK_FIXTURE_DUMP=<dir>`, ONE serde write of the
/// refused operand's `SolidSpec` to `<dir>/leaf/<fingerprint>.json`. With the
/// variable unset this returns before touching the filesystem, so the
/// production path is byte-identical (the LOOK_TRACE pattern). No new
/// dependency. The n-ary fold's operand index is not reachable from the
/// depth-1 stitch site, so the file is named by the `SolidSpec` variant plus a
/// stable digest of its serialization rather than the packet's `<n>`.
fn dump_leaf_fixture(solid: &SolidSpec, kind: &str) {
    let Some(root) = std::env::var_os("LOOK_FIXTURE_DUMP") else {
        return;
    };
    let leaf = std::path::PathBuf::from(root).join("leaf");
    if std::fs::create_dir_all(&leaf).is_err() {
        return;
    }
    let Ok(json) = serde_json::to_string_pretty(solid) else {
        return;
    };
    let path = leaf.join(format!("{}.json", leaf_fixture_tag(kind, &json)));
    let _ = std::fs::write(path, json);
}

/// RZ-00: the fixture file-name fingerprint (variant + a stable digest of the
/// serialized `SolidSpec`).
fn leaf_fixture_tag(kind: &str, json: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    json.hash(&mut hasher);
    format!("{kind}_{:016x}", hasher.finish())
}

/// One boundary curve of a patch: the canonical carrier plus its two endpoint
/// points (the shared-vertex candidates).
#[derive(Clone)]
struct BoundaryCurve {
    start: Point3,
    end: Point3,
    curve: Curve,
}

/// The stitcher's interning table: the point/vertex pool and the shared edges.
struct Stitcher {
    points: Vec<Point3>,
    vertices: Vec<Vertex<Point3>>,
    edges: HashMap<(usize, usize), Edge<Point3, Curve>>,
}

impl Stitcher {
    fn new() -> Self {
        Self {
            points: Vec::new(),
            vertices: Vec::new(),
            edges: HashMap::new(),
        }
    }

    /// Interns `p` to the first pooled point within `τ_col` (the pointer-
    /// identity rule applied to real geometry), creating a fresh vertex
    /// otherwise. Returns the vertex index.
    fn intern_vertex(&mut self, p: Point3) -> usize {
        for (index, q) in self.points.iter().enumerate() {
            let d = [q.x - p.x, q.y - p.y, q.z - p.z];
            let dist2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
            if dist2 <= TAU_COL * TAU_COL {
                // H-3: the D4 column tolerance is a dimensionless length class
                return index;
            }
        }
        let index = self.points.len();
        self.points.push(p);
        self.vertices.push(Vertex::new(p));
        index
    }

    /// The shared edge between two interned vertices, built canonically from
    /// the lower vertex index to the higher (so its orientation is stable).
    fn intern_edge(&mut self, a: usize, b: usize, curve: Curve) -> Edge<Point3, Curve> {
        let key = if a <= b { (a, b) } else { (b, a) };
        if let Some(edge) = self.edges.get(&key) {
            return edge.clone();
        }
        let edge = Edge::new_unchecked(&self.vertices[key.0], &self.vertices[key.1], curve);
        self.edges.insert(key, edge.clone());
        edge
    }

    /// The edge oriented along the traversal `a → b`.
    fn oriented_edge(&mut self, a: usize, b: usize, curve: Curve) -> Edge<Point3, Curve> {
        let canonical = self.intern_edge(a, b, curve);
        if a <= b {
            canonical
        } else {
            canonical.inverse()
        }
    }
}

/// The exact boundary curves of one patch in the CCW parameter traversal order
/// `[v0, u1, v1, u0]`, each directed along the traversal (so the walk is a
/// closed loop). `None` when the net is malformed.
fn patch_boundary(surface: &BSplineSurface<Point3>) -> Option<[BoundaryCurve; 4]> {
    let net = surface.control_points();
    let rows = net.len();
    if rows < 2 {
        return None;
    }
    let cols = net.first()?.len();
    if cols < 2 {
        return None;
    }
    let uknot = KnotVec::bezier_knot(rows - 1);
    let vknot = KnotVec::bezier_knot(cols - 1);

    let row0 = net.first()?.clone();
    let row_last = net.last()?.clone();
    let col0: Vec<Point3> = net
        .iter()
        .map(|row| row.first().copied())
        .collect::<Option<_>>()?;
    let col_last: Vec<Point3> = net
        .iter()
        .map(|row| row.last().copied())
        .collect::<Option<_>>()?;

    let p00 = *row0.first()?;
    let p0_last = *row0.last()?;
    let p_last0 = *row_last.first()?;
    let p_last_last = *row_last.last()?;

    // u = 0 / u = 1 boundaries run along v (knot `vknot`); v = 0 / v = 1
    // boundaries run along u (knot `uknot`).
    let u0 = boundary_curve(vknot.clone(), row0)?;
    let u1 = boundary_curve(vknot, row_last)?;
    let v0 = boundary_curve(uknot.clone(), col0)?;
    let v1 = boundary_curve(uknot, col_last)?;

    Some([
        BoundaryCurve {
            start: p00,
            end: p_last0,
            curve: v0,
        },
        BoundaryCurve {
            start: p_last0,
            end: p_last_last,
            curve: u1,
        },
        BoundaryCurve {
            start: p_last_last,
            end: p0_last,
            curve: v1,
        },
        BoundaryCurve {
            start: p0_last,
            end: p00,
            curve: u0,
        },
    ])
}

/// The boundary carrier of `points`: the exact canonical `Line` when the
/// control points are collinear (a straight boundary is exactly a line), else
/// the clamped `BSplineCurve` over the knot vector. `None` when the Bézier
/// admission refuses.
fn boundary_curve(knot: KnotVec, points: Vec<Point3>) -> Option<Curve> {
    if let (Some(first), Some(last)) = (points.first().copied(), points.last().copied()) {
        if is_straight(&points) {
            return Some(Curve::Line(Line(first, last)));
        }
    }
    BSplineCurve::try_new(knot, points)
        .ok()
        .map(Curve::BSplineCurve)
}

/// Whether the control points lie on the segment between the first and last
/// (the straight-boundary test; exact collinearity of a linear control net).
fn is_straight(points: &[Point3]) -> bool {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return false;
    };
    if points.len() < 2 {
        return false;
    }
    let dir = [last.x - first.x, last.y - first.y, last.z - first.z];
    let dir2 = dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2];
    if dir2 == 0.0 {
        return false;
    }
    for p in points {
        let d = [p.x - first.x, p.y - first.y, p.z - first.z];
        let cross = [
            dir[1] * d[2] - dir[2] * d[1],
            dir[2] * d[0] - dir[0] * d[2],
            dir[0] * d[1] - dir[1] * d[0],
        ];
        let cross2 = cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2];
        let d2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
        // H-3: relative collinearity guard
        if cross2 > 1.0e-18 * dir2 * (1.0 + d2) {
            return false;
        }
    }
    true
}

/// Dehomogenizes one row net to its point surface (the unit-weight tensor
/// Bernstein form is a single clamped Bézier patch).
fn surface_from_row(row: &crate::python::binding::VolumeRow) -> Option<BSplineSurface<Point3>> {
    let rows = row.numerator.len();
    if rows < 2 {
        return None;
    }
    let cols = row.numerator.first()?.len();
    if cols < 2 || row.weights.len() != rows {
        return None;
    }
    let mut ctrl = Vec::with_capacity(rows);
    for (i, num_row) in row.numerator.iter().enumerate() {
        if num_row.len() != cols {
            return None;
        }
        let weights = row.weights.get(i)?;
        if weights.len() != cols {
            return None;
        }
        let mut ctrl_row = Vec::with_capacity(cols);
        for (j, a) in num_row.iter().enumerate() {
            let w = *weights.get(j)?;
            if !w.is_finite() || w == 0.0 {
                return None;
            }
            ctrl_row.push(Point3::new(a[0] / w, a[1] / w, a[2] / w));
        }
        ctrl.push(ctrl_row);
    }
    BSplineSurface::try_new(
        (
            KnotVec::bezier_knot(rows - 1),
            KnotVec::bezier_knot(cols - 1),
        ),
        ctrl,
    )
    .ok()
}

/// The bd_bridge edge id mapped onto the BO-020 tuple mirror.
fn mirror_edge_id(id: bd_bridge::BoundaryEdgeId) -> BoundaryEdgeId {
    let axis = match id.axis {
        BoundaryAxis::Station => 0u8,
        BoundaryAxis::Section => 1u8,
        BoundaryAxis::Degenerate => 2u8,
    };
    (id.loft, axis, id.station, id.section_span)
}

/// Stitches the extracted local rows of one carrier into a closed
/// [`StitchedSolid`].
fn stitch_local(local: &LocalPatches) -> Result<StitchedSolid, StitchRefusal> {
    if local.rows.is_empty() {
        return Err(StitchRefusal::Empty);
    }
    let mut surfaces = Vec::with_capacity(local.rows.len());
    for (index, row) in local.rows.iter().enumerate() {
        surfaces.push(surface_from_row(row).ok_or(StitchRefusal::Patch(index))?);
    }

    // The reference point for the derived orientation: the mean patch centre.
    let mut center = [0.0f64; 3];
    for surface in &surfaces {
        let c = surface.subs(0.5, 0.5);
        center[0] += c.x;
        center[1] += c.y;
        center[2] += c.z;
    }
    let count = surfaces.len() as f64;
    center[0] /= count;
    center[1] /= count;
    center[2] /= count;

    let mut stitcher = Stitcher::new();
    let mut faces = Vec::with_capacity(surfaces.len());
    let mut orientation_decisions = Vec::with_capacity(surfaces.len());

    for (index, surface) in surfaces.iter().enumerate() {
        let boundary = patch_boundary(surface).ok_or(StitchRefusal::Patch(index))?;

        // L4: derive the orientation from the loop winding (the nominal row
        // orientation is never trusted). `P_u x P_v` is the surface normal;
        // it is outward iff it points away from the solid centre.
        let c = surface.subs(0.5, 0.5);
        let n = surface.normal(0.5, 0.5);
        let d = [c.x - center[0], c.y - center[1], c.z - center[2]];
        let outward = n.x * d[0] + n.y * d[1] + n.z * d[2];
        let flip = outward < 0.0; // H-3: sign of the outward-projection
        orientation_decisions.push((index, flip));

        let mut wire = Wire::new();
        for edge in boundary {
            let gap = [
                edge.start.x - edge.end.x,
                edge.start.y - edge.end.y,
                edge.start.z - edge.end.z,
            ];
            let gap2 = gap[0] * gap[0] + gap[1] * gap[1] + gap[2] * gap[2];
            if gap2 <= TAU_COL * TAU_COL {
                // A collapsed boundary edge (a cap-fan apex) is a self-loop;
                // drop it and let the shared apex vertex close the wire.
                // H-3: D4 column tolerance
                continue;
            }
            let a = stitcher.intern_vertex(edge.start);
            let b = stitcher.intern_vertex(edge.end);
            let oriented = stitcher.oriented_edge(a, b, edge.curve);
            wire.push_back(oriented);
        }

        let mut face = Face::try_new(vec![wire], Surface::BSplineSurface(surface.clone()))
            .map_err(|_| StitchRefusal::Face(index))?;
        if flip {
            face.invert();
        }
        faces.push(face);
    }

    let shell: Shell<Point3, Curve, Surface> = faces.into();
    let solid = Solid::try_new(vec![shell]).map_err(|_| StitchRefusal::Solid)?;

    let consumed_edges = local
        .provenance
        .iter()
        .flat_map(|row| row.edges.iter().map(|edge| mirror_edge_id(edge.id)))
        .collect();
    let provenance = StitchProvenance {
        consumed_edges,
        orientation_decisions,
    };
    StitchedSolid::try_new(solid, provenance).map_err(|_| StitchRefusal::Shell)
}

/// Stitches one construction `SolidSpec` into its closed [`StitchedSolid`].
pub fn stitch_solid_spec(solid: &SolidSpec) -> Result<StitchedSolid, StitchRefusal> {
    let local = bd_bridge::extract_local_patches(solid).map_err(|_| StitchRefusal::Extraction)?;
    stitch_local(&local)
}

/// The first `boolean_op` call on a stitched pair (BO-030 task 3): the
/// stitcher's solids enter `truck_shapeops::facade::boolean_op` and the outcome
/// (a result solid or the typed, located refusal) is returned verbatim.
pub fn boolean_op_stitched(
    a: &StitchedSolid,
    mode: Mode,
    b: &StitchedSolid,
    budget: &mut Budget,
) -> Result<Solid<Point3, Curve, Surface>, Refusal> {
    boolean_op(&a.solid, mode, &b.solid, budget).map(|certified| certified.value)
}
