#![deny(clippy::unwrap_used)]

//! Step 3 P0d & P1: Realized facts (exact carrier-aware volume, area, bbox),
//! realized GLB emission, and read-only selection queries (`edges`, `faces`)
//! over the persistent [`ResultTable`].

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use truck_shapeops::boolean::nary::Realized;
use truck_shapeops::boolean::nassemble::{
    TessellationReport, tessellate_boundary_adaptive, triangulate_leaf_face,
};
use truck_shapeops::boolean::result_table::{
    EdgeCarrier, EdgeConvexity, EdgeHandle, EdgeId, FaceId, ResultTable,
};

use crate::bd_bridge::TreeNode;
use crate::glb_emit::{GlbMesh, GlbNodePayload, SrgbColor, emit_with_normals};

use super::SolidSet;

/// Measured facts computed directly from a realized [`SolidSet`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RealizedFacts {
    pub volume: f64,
    pub area: f64,
    pub bbox: [[f64; 3]; 2],
    pub faces: usize,
    pub logical_faces: usize,
    pub edges: usize,
    pub valid: bool,
    pub revision: u64,
    pub member_count: usize,
    #[serde(default)]
    pub shells: usize,
    #[serde(default)]
    pub components: usize,
    #[serde(default)]
    pub euler_characteristic: i64,
    #[serde(default)]
    pub normalized_euler_characteristic: i64,
    #[serde(default)]
    pub open_edges: usize,
    #[serde(default)]
    pub nonmanifold_edges: usize,
    #[serde(default)]
    pub pinch_vertices: usize,
    #[serde(default)]
    pub irregular_vertex_links: usize,
}

pub use crate::bd_bridge::BlendHandleRow as EdgeHandleRow;

/// Most recent realizations kept by [`realize_tree_cached`].
const REALIZE_CACHE_CAPACITY: usize = 16;

/// Most recently used facts kept by [`realize_facts_cached`]. An entry is a
/// handful of numbers, so it holds far more trees than the realization cache.
const FACTS_CACHE_CAPACITY: usize = 1024;

type CachedRealization = Result<std::sync::Arc<SolidSet>, truck_epistemics::realize::Refusal>;

static REALIZE_CACHE: std::sync::Mutex<std::collections::VecDeque<(String, CachedRealization)>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());

/// Realizes `tree`, reusing the realization of an identical recent tree.
///
/// The key is the exact construction-tree JSON, so a hit is the same input
/// and realization is deterministic for it: the facts, edge, face and GLB
/// queries of one part share one realization instead of each rebuilding it.
/// Refusals are cached too. `LOOK_NO_REALIZE_CACHE=1` turns the cache off.
pub fn realize_tree_cached(key: &str, tree: &crate::bd_bridge::TreeNode) -> CachedRealization {
    let enabled = std::env::var_os("LOOK_NO_REALIZE_CACHE").is_none();
    let key = &format!("{key}#ctx={:016x}", super::decision_context());
    if enabled {
        if let Ok(cache) = REALIZE_CACHE.lock() {
            if let Some((_, hit)) = cache.iter().find(|(k, _)| k == key) {
                return hit.clone();
            }
        }
    }
    let outcome = super::realize_tree(tree).map(std::sync::Arc::new);
    if enabled {
        if let Ok(mut cache) = REALIZE_CACHE.lock() {
            if !cache.iter().any(|(k, _)| k == key) {
                if cache.len() >= REALIZE_CACHE_CAPACITY {
                    cache.pop_front();
                }
                cache.push_back((key.to_string(), outcome.clone()));
            }
        }
    }
    outcome
}

static FACTS_CACHE: std::sync::Mutex<std::collections::VecDeque<(String, RealizedFacts)>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());

/// The facts of `tree`'s realization, reusing those of an identical recent
/// tree. Exact volume and area integrate every curved face, which costs far
/// more than a cached realization; soundness probes ask for the same facts
/// several times per shape. Keyed like [`realize_tree_cached`]; a hit moves to
/// the back, so the least recently used entry is evicted first.
pub fn realize_facts_cached(
    key: &str,
    tree: &crate::bd_bridge::TreeNode,
) -> Result<RealizedFacts, truck_epistemics::realize::Refusal> {
    let enabled = std::env::var_os("LOOK_NO_REALIZE_CACHE").is_none();
    let context_key = format!("{key}#ctx={:016x}", super::decision_context());
    if enabled {
        if let Ok(mut cache) = FACTS_CACHE.lock() {
            if let Some(i) = cache.iter().position(|(k, _)| *k == context_key) {
                let entry = cache.remove(i).expect("position is in range");
                let hit = entry.1.clone();
                cache.push_back(entry);
                return Ok(hit);
            }
        }
    }
    let set = realize_tree_cached(key, tree)?;
    let facts = solid_set_facts(&set);
    if enabled {
        if let Ok(mut cache) = FACTS_CACHE.lock() {
            if cache.len() >= FACTS_CACHE_CAPACITY {
                cache.pop_front();
            }
            cache.push_back((context_key, facts.clone()));
        }
    }
    Ok(facts)
}

fn edge_handle_to_row(h: EdgeHandle) -> EdgeHandleRow {
    EdgeHandleRow {
        face_a: h.face_a.0,
        face_b: h.face_b.0,
        restriction: h.restriction,
        id: h.id.0,
    }
}

pub fn row_to_edge_handle(r: EdgeHandleRow) -> EdgeHandle {
    EdgeHandle {
        face_a: FaceId(r.face_a),
        face_b: FaceId(r.face_b),
        restriction: r.restriction,
        id: EdgeId(r.id),
    }
}

/// Read-only edge descriptor emitted by `bd_realize_edges`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EdgeQueryRow {
    pub member: usize,
    pub id: u64,
    pub handle: EdgeHandleRow,
    pub geom_type: String,
    pub start: [f64; 3],
    pub end: [f64; 3],
    pub center: [f64; 3],
    pub length: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<[f64; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub axis: Option<[f64; 3]>,
    pub periodic: bool,
    pub convexity: String,
    pub dihedral: f64,
    pub face_ids: [u64; 2],
}

/// Read-only face descriptor emitted by `bd_realize_faces`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaceQueryRow {
    pub member: usize,
    pub id: u64,
    pub geom_type: String,
    pub center: [f64; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normal: Option<[f64; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub axis: Option<[f64; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    pub area: f64,
    pub edge_ids: Vec<u64>,
}

/// Computes exact carrier-aware facts for one [`Realized`] solid.
pub fn realized_member_facts(realized: &Realized) -> RealizedFacts {
    if let Some(table) = realized.result_table() {
        let (volume, area) = table.exact_volume_and_area();
        let bbox = table.bbox();
        let logical_faces = table.logical_faces().len();
        let edges = table.logical_edges().count();
        let topo = table.topology_summary();
        return RealizedFacts {
            volume,
            area,
            bbox,
            faces: table.faces().len(),
            logical_faces,
            edges,
            valid: true,
            revision: table.revision(),
            member_count: 1,
            shells: topo.shells,
            components: topo.components,
            euler_characteristic: topo.euler_characteristic,
            normalized_euler_characteristic: topo.normalized_euler_characteristic,
            open_edges: topo.open_edges,
            nonmanifold_edges: topo.nonmanifold_edges,
            pinch_vertices: topo.pinch_vertices,
            irregular_vertex_links: topo.irregular_vertex_links,
        };
    }
    // Fallback when a Realized has an assembled boundary without a ResultTable.
    if let Some(boundary) = realized.assembled() {
        let verts = boundary.vertices();
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for p in verts {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        if !lo[0].is_finite() {
            lo = [0.0; 3];
            hi = [0.0; 3];
        }
        let mut vol6 = 0.0;
        let mut area = 0.0;
        for face in boundary.faces() {
            for [i, j, k] in triangulate_leaf_face(verts, face) {
                let (a, b, c) = (verts[i], verts[j], verts[k]);
                vol6 += a[0] * (b[1] * c[2] - b[2] * c[1])
                    + a[1] * (b[2] * c[0] - b[0] * c[2])
                    + a[2] * (b[0] * c[1] - b[1] * c[0]);
                let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                let cr = [
                    u[1] * v[2] - u[2] * v[1],
                    u[2] * v[0] - u[0] * v[2],
                    u[0] * v[1] - u[1] * v[0],
                ];
                area += 0.5 * (cr[0] * cr[0] + cr[1] * cr[1] + cr[2] * cr[2]).sqrt();
            }
        }
        return RealizedFacts {
            volume: vol6 / 6.0,
            area,
            bbox: [lo, hi],
            faces: boundary.faces().len(),
            logical_faces: boundary.faces().len(),
            edges: 0,
            valid: true,
            revision: realized.witness(),
            member_count: 1,
            shells: 0,
            components: 0,
            euler_characteristic: 0,
            normalized_euler_characteristic: 0,
            open_edges: 0,
            nonmanifold_edges: 0,
            pinch_vertices: 0,
            irregular_vertex_links: 0,
        };
    }
    RealizedFacts {
        volume: 0.0,
        area: 0.0,
        bbox: [[0.0; 3], [0.0; 3]],
        faces: 0,
        logical_faces: 0,
        edges: 0,
        valid: false,
        revision: realized.witness(),
        member_count: 0,
        shells: 0,
        components: 0,
        euler_characteristic: 0,
        normalized_euler_characteristic: 0,
        open_edges: 0,
        nonmanifold_edges: 0,
        pinch_vertices: 0,
        irregular_vertex_links: 0,
    }
}

/// Computes exact carrier-aware facts across all members of a [`SolidSet`].
pub fn solid_set_facts(set: &SolidSet) -> RealizedFacts {
    let mut volume = 0.0;
    let mut area = 0.0;
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut faces = 0usize;
    let mut logical_faces = 0usize;
    let mut edges = 0usize;
    let mut shells = 0usize;
    let mut components = 0usize;
    let mut euler_characteristic = 0i64;
    let mut normalized_euler_characteristic = 0i64;
    let mut open_edges = 0usize;
    let mut nonmanifold_edges = 0usize;
    let mut pinch_vertices = 0usize;
    let mut irregular_vertex_links = 0usize;
    let mut valid = !set.is_empty();
    for member in set.members() {
        let f = realized_member_facts(member.realized());
        volume += f.volume;
        area += f.area;
        faces += f.faces;
        logical_faces += f.logical_faces;
        edges += f.edges;
        shells += f.shells;
        components += f.components;
        euler_characteristic += f.euler_characteristic;
        normalized_euler_characteristic += f.normalized_euler_characteristic;
        open_edges += f.open_edges;
        nonmanifold_edges += f.nonmanifold_edges;
        pinch_vertices += f.pinch_vertices;
        irregular_vertex_links += f.irregular_vertex_links;
        valid &= f.valid;
        for k in 0..3 {
            lo[k] = lo[k].min(f.bbox[0][k]);
            hi[k] = hi[k].max(f.bbox[1][k]);
        }
    }
    if !lo[0].is_finite() {
        lo = [0.0; 3];
        hi = [0.0; 3];
    }
    RealizedFacts {
        volume,
        area,
        bbox: [lo, hi],
        faces,
        logical_faces,
        edges,
        valid,
        revision: set.witness(),
        member_count: set.len(),
        shells,
        components,
        euler_characteristic,
        normalized_euler_characteristic,
        open_edges,
        nonmanifold_edges,
        pinch_vertices,
        irregular_vertex_links,
    }
}

/// Extracts all logical selectable edges across a [`SolidSet`].
pub fn solid_set_edges(set: &SolidSet) -> Vec<EdgeQueryRow> {
    let mut out = Vec::new();
    for (mi, member) in set.members().iter().enumerate() {
        let Some(table) = member.realized().result_table() else {
            continue;
        };
        collect_table_edges(mi, table, &mut out);
    }
    out
}

/// Extracts all logical selectable edges from one [`ResultTable`].
pub fn collect_table_edges(member: usize, table: &ResultTable, out: &mut Vec<EdgeQueryRow>) {
    let verts = table.vertices();
    for edge in table.logical_edges() {
        let start = edge
            .chain
            .first()
            .and_then(|&v| verts.get(v))
            .map(|v| v.point)
            .unwrap_or([0.0; 3]);
        let end = edge
            .chain
            .last()
            .and_then(|&v| verts.get(v))
            .map(|v| v.point)
            .unwrap_or(start);
        let axis = match &edge.carrier {
            EdgeCarrier::Circle { axis, .. } => Some(*axis),
            EdgeCarrier::Line { .. } | EdgeCarrier::Polyline { .. } => None,
        };
        let convexity = match edge.convexity {
            EdgeConvexity::Convex => "convex",
            EdgeConvexity::Concave => "concave",
            EdgeConvexity::Smooth => "smooth",
            EdgeConvexity::Unknown => "unknown",
        };
        out.push(EdgeQueryRow {
            member,
            id: edge.id.0,
            handle: edge_handle_to_row(edge.handle),
            geom_type: edge.carrier.geom_type_name().to_string(),
            start,
            end,
            center: edge.carrier.center(),
            length: edge.carrier.length(),
            radius: edge.carrier.radius(),
            direction: edge.carrier.direction(),
            axis,
            periodic: edge.periodic,
            convexity: convexity.to_string(),
            dihedral: edge.dihedral,
            face_ids: [edge.face_group_left.0, edge.face_group_right.0],
        });
    }
}

/// Extracts all logical selectable faces across a [`SolidSet`].
pub fn solid_set_faces(set: &SolidSet) -> Vec<FaceQueryRow> {
    let mut out = Vec::new();
    for (mi, member) in set.members().iter().enumerate() {
        let Some(table) = member.realized().result_table() else {
            continue;
        };
        for f in table.logical_faces() {
            out.push(FaceQueryRow {
                member: mi,
                id: f.id.0,
                geom_type: f.geom_type.to_string(),
                center: f.center,
                normal: f.normal,
                axis: f.axis,
                radius: f.radius,
                area: f.area,
                edge_ids: f.edge_ids.iter().map(|e| e.0).collect(),
            });
        }
    }
    out
}

/// End-to-end surface-accuracy report accounting for fitting, construction, and
/// tessellation inside one explicit error budget.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AccuracyReport {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requested_budget: Option<f64>,
    pub max_fit_error: f64,
    pub max_construction_error: f64,
    pub max_tessellation_error: f64,
    pub total_error: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worst_part: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worst_face: Option<usize>,
    pub curved_faces: usize,
    /// Faces on a curved carrier emitted flat without refinement; the
    /// tessellation error does not bound them.
    pub unrefined_curved_faces: usize,
    pub interior_points_added: usize,
    pub edge_subdivisions: usize,
    pub within_budget: bool,
    pub grade: String,
}

/// Computes the worst recorded procedural-to-B-spline fitting error carried in
/// any [`crate::bd_bridge::SolidSpec::Polyhedron`] inside `tree`.
pub fn tree_max_fit_error(tree: &TreeNode) -> f64 {
    match tree {
        TreeNode::Part { part } => match &part.solid {
            crate::bd_bridge::SolidSpec::Polyhedron { nets, .. } => nets
                .iter()
                .filter_map(|n| n.fit_error)
                .filter(|e| e.is_finite() && *e >= 0.0)
                .fold(0.0_f64, f64::max),
            solid @ (crate::bd_bridge::SolidSpec::Lathe { .. }
            | crate::bd_bridge::SolidSpec::SectionLathe { .. }) => {
                super::leaf::lathe_chord_fit_error(solid)
            }
            _ => 0.0,
        },
        TreeNode::Group { group, .. } => {
            group.iter().map(tree_max_fit_error).fold(0.0_f64, f64::max)
        }
        TreeNode::Boolean { boolean, .. } => {
            tree_max_fit_error(&boolean.a).max(tree_max_fit_error(&boolean.b))
        }
        TreeNode::Fillet { fillet } => tree_max_fit_error(&fillet.base),
        TreeNode::BlendRewrite { blend_rewrite } => tree_max_fit_error(&blend_rewrite.base),
        TreeNode::ShellRewrite { shell_rewrite } => tree_max_fit_error(&shell_rewrite.base),
        TreeNode::SkipMarker { .. } => 0.0,
    }
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm3(a: [f64; 3]) -> f64 {
    dot3(a, a).sqrt()
}

fn dist2_3(a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = sub3(a, b);
    dot3(d, d)
}

fn bbox_from_points(pts: &[[f64; 3]]) -> [[f64; 3]; 2] {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in pts {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    if !lo[0].is_finite() {
        return [[0.0; 3]; 2];
    }
    [lo, hi]
}

fn bbox_diag_from_bounds(bbox: [[f64; 3]; 2]) -> f64 {
    const MIN_QUANT_DIAG: f64 = 1.0e-12; // H-3: STL quant_scale floor matching run.py
    let diag = norm3(sub3(bbox[1], bbox[0]));
    if diag.is_finite() && diag > MIN_QUANT_DIAG {
        diag
    } else {
        1.0
    }
}

fn choose_center_origin(pts: &[[f64; 3]]) -> [f32; 3] {
    let [lo, hi] = bbox_from_points(pts);
    let span = (hi[0] - lo[0])
        .max(hi[1] - lo[1])
        .max(hi[2] - lo[2])
        .max(1.0e-12); // H-3: non-zero span floor for centering ratio
    let coord_mag = lo
        .iter()
        .chain(hi.iter())
        .fold(0.0_f64, |m, &c| m.max(c.abs()));
    if coord_mag > 16.0 * span {
        [
            (0.5 * (lo[0] + hi[0])) as f32,
            (0.5 * (lo[1] + hi[1])) as f32,
            (0.5 * (lo[2] + hi[2])) as f32,
        ]
    } else {
        [0.0; 3]
    }
}

fn collinear_split_info(verts: &[[f64; 3]], tri: [usize; 3]) -> Option<(usize, usize, usize)> {
    const ASPECT_TOL: f64 = 1.0e-10; // H-3: dimensionless height-to-longest-edge aspect ratio
    const PARAM_MARGIN: f64 = 1.0e-9; // H-3: dimensionless interior segment parameter margin
    let [a, b, c] = tri;
    let (pa, pb, pc) = (verts[a], verts[b], verts[c]);
    let d_ab = norm3(sub3(pb, pa));
    let d_bc = norm3(sub3(pc, pb));
    let d_ca = norm3(sub3(pa, pc));
    let max_e = d_ab.max(d_bc).max(d_ca);
    if !(max_e > 0.0) {
        return None;
    }
    let area2 = norm3(cross3(sub3(pb, pa), sub3(pc, pa)));
    if area2 > ASPECT_TOL * max_e * max_e {
        return None;
    }
    let (p0, p1, p2) = if d_ab >= d_bc && d_ab >= d_ca {
        (a, b, c)
    } else if d_bc >= d_ab && d_bc >= d_ca {
        (b, c, a)
    } else {
        (c, a, b)
    };
    let seg = sub3(verts[p1], verts[p0]);
    let len2 = dot3(seg, seg);
    if !(len2 > 0.0) {
        return None;
    }
    let t = dot3(sub3(verts[p2], verts[p0]), seg) / len2;
    if t > PARAM_MARGIN && t < 1.0 - PARAM_MARGIN {
        Some((p0, p1, p2))
    } else {
        None
    }
}

fn is_closed_manifold_and_noncollinear(
    verts: &[[f64; 3]],
    tris: &[[usize; 3]],
    scale: f64,
) -> bool {
    const REL_EDGE_FLOOR: f64 = 1.0e-12; // H-3: dimensionless min edge ratio relative to scale
    const ASPECT_TOL: f64 = 1.0e-10; // H-3: dimensionless height-to-longest-edge aspect ratio
    if tris.is_empty() {
        return false;
    }
    let mut edges: Vec<(usize, usize)> = Vec::with_capacity(tris.len() * 3);
    let mut rev_edges: Vec<(usize, usize)> = Vec::with_capacity(tris.len() * 3);
    for &[a, b, c] in tris {
        if a >= verts.len() || b >= verts.len() || c >= verts.len() || a == b || b == c || c == a {
            return false;
        }
        let (pa, pb, pc) = (verts[a], verts[b], verts[c]);
        let max_e = norm3(sub3(pb, pa))
            .max(norm3(sub3(pc, pb)))
            .max(norm3(sub3(pa, pc)));
        let area2 = norm3(cross3(sub3(pb, pa), sub3(pc, pa)));
        if !(max_e > REL_EDGE_FLOOR * scale && area2 > ASPECT_TOL * max_e * max_e) {
            return false;
        }
        edges.push((a, b));
        edges.push((b, c));
        edges.push((c, a));
        rev_edges.push((b, a));
        rev_edges.push((c, b));
        rev_edges.push((a, c));
    }
    edges.sort_unstable();
    if edges.windows(2).any(|w| w[0] == w[1]) {
        return false;
    }
    rev_edges.sort_unstable();
    edges == rev_edges
}

fn cross2_2d(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn point_in_triangle_2d(p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> bool {
    let d1 = cross2_2d(a, b, p);
    let d2 = cross2_2d(b, c, p);
    let d3 = cross2_2d(c, a, p);
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

fn clip_3d_loop(verts: &[[f64; 3]], cycle: &[usize]) -> Vec<[usize; 3]> {
    let n = cycle.len();
    if n < 3 {
        return Vec::new();
    }
    if n == 3 {
        return vec![[cycle[0], cycle[1], cycle[2]]];
    }
    // Split at any repeated vertex (handles bridge edges and figure-8 loops).
    for i in 0..n {
        for j in (i + 1)..n {
            if cycle[i] == cycle[j] {
                let first = &cycle[i..j];
                let mut second = Vec::with_capacity(n - (j - i));
                second.extend_from_slice(&cycle[j..]);
                second.extend_from_slice(&cycle[..i]);
                let mut out = clip_3d_loop(verts, first);
                out.extend(clip_3d_loop(verts, &second));
                return out;
            }
        }
    }

    let origin = verts[cycle[0]];
    let mut normal = [0.0_f64; 3];
    for i in 0..n {
        let a = sub3(verts[cycle[i]], origin);
        let b = sub3(verts[cycle[(i + 1) % n]], origin);
        normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
        normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
        normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let n_len = norm3(normal);
    if !(n_len > 0.0 && n_len.is_finite()) {
        return (1..(n - 1))
            .map(|k| [cycle[0], cycle[k], cycle[k + 1]])
            .collect();
    }
    let unit_n = [normal[0] / n_len, normal[1] / n_len, normal[2] / n_len];
    let ref_axis = if unit_n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let raw_e1 = cross3(unit_n, ref_axis);
    let e1_len = norm3(raw_e1);
    if !(e1_len > 0.0 && e1_len.is_finite()) {
        return (1..(n - 1))
            .map(|k| [cycle[0], cycle[k], cycle[k + 1]])
            .collect();
    }
    let e1 = [raw_e1[0] / e1_len, raw_e1[1] / e1_len, raw_e1[2] / e1_len];
    let e2 = cross3(unit_n, e1);
    let pts2d: Vec<[f64; 2]> = cycle
        .iter()
        .map(|&vi| {
            let d = sub3(verts[vi], origin);
            [dot3(d, e1), dot3(d, e2)]
        })
        .collect();

    let mut signed_area = 0.0_f64;
    for i in 0..n {
        let a = pts2d[i];
        let b = pts2d[(i + 1) % n];
        signed_area += a[0] * b[1] - b[0] * a[1];
    }
    let reversed = signed_area < 0.0;
    let mut ring: Vec<usize> = (0..n).collect();
    if reversed {
        ring.reverse();
    }
    let scale2 = pts2d
        .iter()
        .map(|&p| (p[0] * p[0] + p[1] * p[1]).sqrt())
        .fold(1.0_f64, f64::max);
    let area_tol = 1.0e-12 * scale2 * scale2; // H-3: squared-extent collinearity threshold

    let mut out = Vec::with_capacity(n - 2);
    while ring.len() > 3 {
        let m = ring.len();
        let mut chosen: Option<usize> = None;
        for strict in [true, false] {
            for pos in 0..m {
                let i0 = ring[(pos + m - 1) % m];
                let i1 = ring[pos];
                let i2 = ring[(pos + 1) % m];
                let (a, b, c) = (pts2d[i0], pts2d[i1], pts2d[i2]);
                let cr = cross2_2d(a, b, c);
                if strict && cr <= area_tol {
                    continue;
                }
                if !strict && cr < -area_tol {
                    continue;
                }
                let contains_other = ring.iter().any(|&other| {
                    if other == i0 || other == i1 || other == i2 {
                        return false;
                    }
                    let p = pts2d[other];
                    if p == a || p == b || p == c {
                        return false;
                    }
                    point_in_triangle_2d(p, a, b, c)
                });
                if !contains_other {
                    chosen = Some(pos);
                    break;
                }
            }
            if chosen.is_some() {
                break;
            }
        }
        let pos = chosen.unwrap_or_else(|| {
            let mut best_pos = 0usize;
            let mut best_score = f64::NEG_INFINITY;
            for p_idx in 0..m {
                let i0 = ring[(p_idx + m - 1) % m];
                let i1 = ring[p_idx];
                let i2 = ring[(p_idx + 1) % m];
                let (a, b, c) = (pts2d[i0], pts2d[i1], pts2d[i2]);
                let perim2 = (b[0] - a[0]).powi(2)
                    + (b[1] - a[1]).powi(2)
                    + (c[0] - b[0]).powi(2)
                    + (c[1] - b[1]).powi(2)
                    + (a[0] - c[0]).powi(2)
                    + (a[1] - c[1]).powi(2);
                const MIN_PERIM2: f64 = 1.0e-30; // H-3: nonzero perimeter-squared denominator guard
                let score = cross2_2d(a, b, c) / perim2.max(MIN_PERIM2);
                if score > best_score {
                    best_score = score;
                    best_pos = p_idx;
                }
            }
            best_pos
        });
        let i0 = ring[(pos + m - 1) % m];
        let i1 = ring[pos];
        let i2 = ring[(pos + 1) % m];
        let tri = if reversed {
            [cycle[i0], cycle[i2], cycle[i1]]
        } else {
            [cycle[i0], cycle[i1], cycle[i2]]
        };
        out.push(tri);
        ring.remove(pos);
    }
    if ring.len() == 3 {
        let tri = if reversed {
            [cycle[ring[0]], cycle[ring[2]], cycle[ring[1]]]
        } else {
            [cycle[ring[0]], cycle[ring[1]], cycle[ring[2]]]
        };
        out.push(tri);
    }
    out
}

fn collect_unpaired_counts(tris: &[[usize; 3]]) -> BTreeMap<(usize, usize), usize> {
    let mut counts: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for &[a, b, c] in tris {
        *counts.entry((a, b)).or_insert(0) += 1;
        *counts.entry((b, c)).or_insert(0) += 1;
        *counts.entry((c, a)).or_insert(0) += 1;
    }
    counts
}

fn eliminate_collinear_triangles(verts: &[[f64; 3]], tris: &mut Vec<[usize; 3]>) {
    for _ in 0..64 {
        let mut edge_owner: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
        for (ti, &[a, b, c]) in tris.iter().enumerate() {
            edge_owner.entry((a, b)).or_default().push(ti);
            edge_owner.entry((b, c)).or_default().push(ti);
            edge_owner.entry((c, a)).or_default().push(ti);
        }
        let mut active = vec![true; tris.len()];
        let mut touched = vec![false; tris.len()];
        let mut pass_changed = false;
        let base_len = tris.len();
        for ti in 0..base_len {
            if !active[ti] || touched[ti] {
                continue;
            }
            let Some((p0, p1, p2)) = collinear_split_info(verts, tris[ti]) else {
                continue;
            };
            let Some(opps) = edge_owner.get(&(p1, p0)) else {
                continue;
            };
            let mut found_opp = None;
            for &tj in opps {
                if tj != ti && active[tj] && !touched[tj] {
                    found_opp = Some(tj);
                    break;
                }
            }
            let Some(tj) = found_opp else {
                continue;
            };
            let opp_tri = tris[tj];
            let d = if (opp_tri[0], opp_tri[1]) == (p1, p0) {
                opp_tri[2]
            } else if (opp_tri[1], opp_tri[2]) == (p1, p0) {
                opp_tri[0]
            } else {
                opp_tri[1]
            };
            touched[ti] = true;
            touched[tj] = true;
            if d == p2 {
                active[ti] = false;
                active[tj] = false;
            } else {
                tris[ti] = [p0, d, p2];
                tris[tj] = [p2, d, p1];
            }
            pass_changed = true;
        }
        if !pass_changed {
            break;
        }
        let mut next_tris = Vec::with_capacity(tris.len());
        for (ti, tri) in tris.iter().copied().enumerate() {
            if active[ti] {
                next_tris.push(tri);
            }
        }
        *tris = next_tris;
    }
}

fn split_tjunction_edges(verts: &[[f64; 3]], tris: &mut Vec<[usize; 3]>) {
    for _ in 0..64 {
        let counts = collect_unpaired_counts(tris);
        let mut unpaired: BTreeSet<(usize, usize)> = BTreeSet::new();
        for (&(u, v), &cnt) in &counts {
            let opp = counts.get(&(v, u)).copied().unwrap_or(0);
            if cnt > opp {
                unpaired.insert((u, v));
            }
        }
        if unpaired.is_empty() {
            break;
        }
        let mut adj_out: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        let mut adj_in: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for &(u, v) in &unpaired {
            adj_out.entry(u).or_default().push(v);
            adj_in.entry(v).or_default().push(u);
        }
        let mut edge_owner: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
        for (ti, &[a, b, c]) in tris.iter().enumerate() {
            edge_owner.entry((a, b)).or_default().push(ti);
            edge_owner.entry((b, c)).or_default().push(ti);
            edge_owner.entry((c, a)).or_default().push(ti);
        }
        let mut touched = vec![false; tris.len()];
        let mut added: Vec<[usize; 3]> = Vec::new();
        let mut pass_changed = false;
        for &(u, v) in &unpaired {
            let Some(owners) = edge_owner.get(&(u, v)) else {
                continue;
            };
            let Some(&ti) = owners.iter().find(|&&idx| !touched[idx]) else {
                continue;
            };
            let tri = tris[ti];
            let x = if (tri[0], tri[1]) == (u, v) {
                tri[2]
            } else if (tri[1], tri[2]) == (u, v) {
                tri[0]
            } else {
                tri[1]
            };
            let seg = sub3(verts[v], verts[u]);
            let len2 = dot3(seg, seg);
            let len = len2.sqrt();
            if !(len > 0.0) {
                continue;
            }
            let mut candidates: BTreeSet<usize> = BTreeSet::new();
            if let Some(out_v) = adj_out.get(&v) {
                for &w in out_v {
                    candidates.insert(w);
                }
            }
            if let Some(in_u) = adj_in.get(&u) {
                for &w in in_u {
                    candidates.insert(w);
                }
            }
            let mut best_w = None;
            let mut best_dist = f64::INFINITY;
            for w in candidates {
                if w == u || w == v || w == x {
                    continue;
                }
                const T_MARGIN: f64 = 1.0e-7; // H-3: dimensionless interior parameter check
                const DIST_RATIO: f64 = 1.0e-5; // H-3: collinear T-junction ratio scaled to edge length
                let rel = sub3(verts[w], verts[u]);
                let t = dot3(rel, seg) / len2;
                if t > T_MARGIN && t < 1.0 - T_MARGIN {
                    let proj = [
                        verts[u][0] + t * seg[0],
                        verts[u][1] + t * seg[1],
                        verts[u][2] + t * seg[2],
                    ];
                    let dist = norm3(sub3(verts[w], proj));
                    if dist <= DIST_RATIO * len && dist < best_dist {
                        best_dist = dist;
                        best_w = Some(w);
                    }
                }
            }
            if let Some(w) = best_w {
                touched[ti] = true;
                tris[ti] = [u, w, x];
                added.push([w, v, x]);
                pass_changed = true;
            }
        }
        if !pass_changed {
            break;
        }
        tris.extend(added);
    }
}

fn close_open_cycles(verts: &[[f64; 3]], tris: &mut Vec<[usize; 3]>) -> bool {
    let counts = collect_unpaired_counts(tris);
    let mut needed: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (&(u, v), &cnt) in &counts {
        let opp = counts.get(&(v, u)).copied().unwrap_or(0);
        if cnt > opp {
            for _ in 0..(cnt - opp) {
                needed.entry(v).or_default().push(u);
            }
        }
    }
    if needed.is_empty() {
        return false;
    }
    for adj in needed.values_mut() {
        adj.sort_unstable();
        adj.reverse();
    }

    let mut cycles: Vec<Vec<usize>> = Vec::new();
    let all_starts: Vec<usize> = needed.keys().copied().collect();
    for start in all_starts {
        while needed.get(&start).is_some_and(|v| !v.is_empty()) {
            let mut path: Vec<usize> = vec![start];
            let mut pos_map: BTreeMap<usize, usize> = BTreeMap::new();
            pos_map.insert(start, 0);
            loop {
                let Some(&cur) = path.last() else {
                    break;
                };
                let Some(nxt) = needed.get_mut(&cur).and_then(Vec::pop) else {
                    break;
                };
                if let Some(&k) = pos_map.get(&nxt) {
                    let cycle = path.split_off(k);
                    for &v in &cycle {
                        pos_map.remove(&v);
                    }
                    if k > 0 {
                        path.push(nxt);
                        pos_map.insert(nxt, k);
                    }
                    if cycle.len() >= 3 {
                        cycles.push(cycle);
                    }
                    if path.is_empty() {
                        break;
                    }
                } else {
                    let idx = path.len();
                    path.push(nxt);
                    pos_map.insert(nxt, idx);
                }
            }
        }
    }

    if cycles.is_empty() {
        return false;
    }

    let mut edge_owner: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (ti, &[a, b, c]) in tris.iter().enumerate() {
        edge_owner.entry((a, b)).or_default().push(ti);
        edge_owner.entry((b, c)).or_default().push(ti);
        edge_owner.entry((c, a)).or_default().push(ti);
    }
    let mut touched = vec![false; tris.len()];
    let mut added: Vec<[usize; 3]> = Vec::new();
    for cycle in cycles {
        if cycle.len() == 3 {
            let tri = [cycle[0], cycle[1], cycle[2]];
            if let Some((p0, p1, p2)) = collinear_split_info(verts, tri) {
                // `cycle` needs `p0 -> p1`, so existing mesh holds `p1 -> p0`.
                if let Some(ti) = edge_owner
                    .get(&(p1, p0))
                    .and_then(|v| v.iter().copied().find(|&idx| !touched[idx]))
                {
                    let existing = tris[ti];
                    let d = if (existing[0], existing[1]) == (p1, p0) {
                        existing[2]
                    } else if (existing[1], existing[2]) == (p1, p0) {
                        existing[0]
                    } else {
                        existing[1]
                    };
                    if d != p2 {
                        touched[ti] = true;
                        tris[ti] = [p1, p2, d];
                        added.push([p2, p0, d]);
                        continue;
                    }
                }
            }
            added.push(tri);
        } else {
            added.extend(clip_3d_loop(verts, &cycle));
        }
    }
    if added.is_empty() {
        return false;
    }
    tris.extend(added);
    true
}

fn sanitize_and_close_f64_mesh(verts: &mut Vec<[f64; 3]>, tris: &mut Vec<[usize; 3]>) {
    tris.retain(|&[a, b, c]| {
        a < verts.len() && b < verts.len() && c < verts.len() && a != b && b != c && c != a
    });
    let scale = bbox_diag_from_bounds(bbox_from_points(verts));
    if is_closed_manifold_and_noncollinear(verts, tris, scale) {
        return;
    }
    for _ in 0..8 {
        eliminate_collinear_triangles(verts, tris);
        split_tjunction_edges(verts, tris);
        let closed_some = close_open_cycles(verts, tris);
        if closed_some {
            eliminate_collinear_triangles(verts, tris);
        }
        if is_closed_manifold_and_noncollinear(verts, tris, scale) {
            break;
        }
    }
}

#[derive(Clone, Copy)]
struct QuantPair {
    local: [u32; 3],
    world_bits: [u32; 3],
    world_f32: [f32; 3],
}

fn compute_quant_pair(p: [f64; 3], origin_f64: [f64; 3]) -> QuantPair {
    let loc = [
        (p[0] - origin_f64[0]) as f32,
        (p[1] - origin_f64[1]) as f32,
        (p[2] - origin_f64[2]) as f32,
    ];
    let wrd = [
        (f64::from(loc[0]) + origin_f64[0]) as f32,
        (f64::from(loc[1]) + origin_f64[1]) as f32,
        (f64::from(loc[2]) + origin_f64[2]) as f32,
    ];
    QuantPair {
        local: [loc[0].to_bits(), loc[1].to_bits(), loc[2].to_bits()],
        world_bits: [wrd[0].to_bits(), wrd[1].to_bits(), wrd[2].to_bits()],
        world_f32: wrd,
    }
}

fn pairs_collide(a: QuantPair, b: QuantPair, stl_step: f64) -> bool {
    a.local == b.local
        || a.world_bits == b.world_bits
        || ((f64::from(a.world_f32[0]) - f64::from(b.world_f32[0])).abs() <= stl_step
            && (f64::from(a.world_f32[1]) - f64::from(b.world_f32[1])).abs() <= stl_step
            && (f64::from(a.world_f32[2]) - f64::from(b.world_f32[2])).abs() <= stl_step)
}

fn collapse_quantized_edges(
    verts: &mut Vec<[f64; 3]>,
    tris: &mut Vec<[usize; 3]>,
    origin_f32: [f32; 3],
    quant_scale: f64,
    protected_prefix: usize,
) {
    if verts.is_empty() || tris.is_empty() {
        return;
    }
    let origin_f64 = [
        f64::from(origin_f32[0]),
        f64::from(origin_f32[1]),
        f64::from(origin_f32[2]),
    ];
    let stl_step = 1.01e-6 * quant_scale.max(1.0e-12); // H-3: 6-decimal STL quantization step
    let mut cache: Vec<QuantPair> = verts
        .iter()
        .map(|&p| compute_quant_pair(p, origin_f64))
        .collect();

    let mut tri_active = vec![true; tris.len()];
    let mut active_tri_count = tris.len();
    let mut vert_tris: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); verts.len()];
    for (ti, &[a, b, c]) in tris.iter().enumerate() {
        vert_tris[a].insert(ti);
        vert_tris[b].insert(ti);
        vert_tris[c].insert(ti);
    }

    let mut queue: BTreeSet<(u64, usize, usize)> = BTreeSet::new();
    for &[a, b, c] in tris.iter() {
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let (lo, hi) = if u < v { (u, v) } else { (v, u) };
            if pairs_collide(cache[lo], cache[hi], stl_step) {
                let d2 = dist2_3(verts[lo], verts[hi]);
                queue.insert((d2.to_bits(), lo, hi));
            }
        }
    }

    let find_edge_pair = |u: usize,
                          v: usize,
                          tris: &[[usize; 3]],
                          tri_active: &[bool],
                          vert_tris: &[BTreeSet<usize>]|
     -> Option<(usize, usize, usize, usize)> {
        let mut t_uv = None;
        let mut a = 0usize;
        let mut t_vu = None;
        let mut b = 0usize;
        for &ti in &vert_tris[u] {
            if !tri_active[ti] {
                continue;
            }
            let [v0, v1, v2] = tris[ti];
            for (x, y, z) in [(v0, v1, v2), (v1, v2, v0), (v2, v0, v1)] {
                if x == u && y == v {
                    if t_uv.is_some() {
                        return None;
                    }
                    t_uv = Some(ti);
                    a = z;
                } else if x == v && y == u {
                    if t_vu.is_some() {
                        return None;
                    }
                    t_vu = Some(ti);
                    b = z;
                }
            }
        }
        match (t_uv, t_vu) {
            (Some(t1), Some(t2)) if a != b => Some((t1, a, t2, b)),
            _ => None,
        }
    };

    let vert_neighbors = |u: usize,
                          tris: &[[usize; 3]],
                          tri_active: &[bool],
                          vert_tris: &[BTreeSet<usize>]|
     -> BTreeSet<usize> {
        let mut nbrs = BTreeSet::new();
        for &ti in &vert_tris[u] {
            if !tri_active[ti] {
                continue;
            }
            for &v in &tris[ti] {
                if v != u {
                    nbrs.insert(v);
                }
            }
        }
        nbrs
    };

    let try_unblock_deg3 = |v: usize,
                            tris: &mut [[usize; 3]],
                            tri_active: &mut [bool],
                            active_tri_count: &mut usize,
                            vert_tris: &mut [BTreeSet<usize>]|
     -> bool {
        if *active_tri_count <= 4 {
            return false;
        }
        let inc: Vec<usize> = vert_tris[v]
            .iter()
            .copied()
            .filter(|&ti| tri_active[ti])
            .collect();
        if inc.len() != 3 {
            return false;
        }
        let mut opp_edges = [(0usize, 0usize); 3];
        for (slot, &ti) in inc.iter().enumerate() {
            let [a, b, c] = tris[ti];
            opp_edges[slot] = if a == v {
                (b, c)
            } else if b == v {
                (c, a)
            } else {
                (a, b)
            };
        }
        let cycle = if opp_edges[0].1 == opp_edges[1].0
            && opp_edges[1].1 == opp_edges[2].0
            && opp_edges[2].1 == opp_edges[0].0
        {
            [opp_edges[0].0, opp_edges[0].1, opp_edges[1].1]
        } else if opp_edges[0].1 == opp_edges[2].0
            && opp_edges[2].1 == opp_edges[1].0
            && opp_edges[1].1 == opp_edges[0].0
        {
            [opp_edges[0].0, opp_edges[0].1, opp_edges[2].1]
        } else {
            return false;
        };
        if cycle[0] == cycle[1] || cycle[1] == cycle[2] || cycle[2] == cycle[0] {
            return false;
        }
        let already_exists = vert_tris[cycle[0]].iter().any(|&ti| {
            tri_active[ti]
                && tris[ti].contains(&cycle[0])
                && tris[ti].contains(&cycle[1])
                && tris[ti].contains(&cycle[2])
        });
        if already_exists {
            return false;
        }
        let keep_tri = inc[0];
        let drop1 = inc[1];
        let drop2 = inc[2];
        tris[keep_tri] = cycle;
        tri_active[drop1] = false;
        tri_active[drop2] = false;
        *active_tri_count -= 2;
        for &vi in &cycle {
            vert_tris[vi].remove(&drop1);
            vert_tris[vi].remove(&drop2);
            vert_tris[vi].insert(keep_tri);
        }
        vert_tris[v].clear();
        true
    };

    while let Some((_, u, v)) = queue.pop_first() {
        if active_tri_count <= 4 {
            break;
        }
        if !pairs_collide(cache[u], cache[v], stl_step) {
            continue;
        }
        let Some((t_uv, a, t_vu, b)) = find_edge_pair(u, v, tris, &tri_active, &vert_tris) else {
            continue;
        };
        let n_u = vert_neighbors(u, tris, &tri_active, &vert_tris);
        let n_v = vert_neighbors(v, tris, &tri_active, &vert_tris);
        let common: Vec<usize> = n_u.intersection(&n_v).copied().collect();
        if common.len() != 2 || !common.contains(&a) || !common.contains(&b) {
            continue;
        }
        let deg_a = vert_neighbors(a, tris, &tri_active, &vert_tris).len();
        let deg_b = vert_neighbors(b, tris, &tri_active, &vert_tris).len();
        if deg_a <= 3 || deg_b <= 3 {
            let mut unblocked = false;
            if deg_a == 3
                && try_unblock_deg3(
                    a,
                    tris,
                    &mut tri_active,
                    &mut active_tri_count,
                    &mut vert_tris,
                )
            {
                unblocked = true;
            }
            if deg_b == 3
                && try_unblock_deg3(
                    b,
                    tris,
                    &mut tri_active,
                    &mut active_tri_count,
                    &mut vert_tris,
                )
            {
                unblocked = true;
            }
            if unblocked {
                let d2 = dist2_3(verts[u], verts[v]);
                queue.insert((d2.to_bits(), u.min(v), u.max(v)));
            }
            continue;
        }

        let (keep, remove) = if (u < protected_prefix) != (v < protected_prefix) {
            if u < protected_prefix { (u, v) } else { (v, u) }
        } else if n_u.len() != n_v.len() {
            if n_u.len() > n_v.len() {
                (u, v)
            } else {
                (v, u)
            }
        } else {
            (u.min(v), u.max(v))
        };

        tri_active[t_uv] = false;
        tri_active[t_vu] = false;
        active_tri_count -= 2;
        for vi in [keep, remove, a, b] {
            vert_tris[vi].remove(&t_uv);
            vert_tris[vi].remove(&t_vu);
        }
        let rem_tris: Vec<usize> = vert_tris[remove].iter().copied().collect();
        for ti in rem_tris {
            if !tri_active[ti] {
                continue;
            }
            for slot in &mut tris[ti] {
                if *slot == remove {
                    *slot = keep;
                }
            }
            vert_tris[keep].insert(ti);
        }
        vert_tris[remove].clear();

        let new_nbrs = vert_neighbors(keep, tris, &tri_active, &vert_tris);
        for w in new_nbrs {
            if w != keep && pairs_collide(cache[keep], cache[w], stl_step) {
                let (lo, hi) = if keep < w { (keep, w) } else { (w, keep) };
                let d2 = dist2_3(verts[lo], verts[hi]);
                queue.insert((d2.to_bits(), lo, hi));
            }
        }
    }

    // Safety net for any remaining non-adjacent vertex collisions under world f32 / STL quantization.
    let [lo_b, hi_b] = bbox_from_points(verts);
    let span = (hi_b[0] - lo_b[0])
        .max(hi_b[1] - lo_b[1])
        .max(hi_b[2] - lo_b[2])
        .max(1.0e-12); // H-3: span floor for safety-net nudge bound
    let mut active_verts = vec![false; verts.len()];
    for (ti, &[a, b, c]) in tris.iter().enumerate() {
        if tri_active[ti] {
            active_verts[a] = true;
            active_verts[b] = true;
            active_verts[c] = true;
        }
    }
    let cell_size = stl_step.max(1.0e-12); // H-3: grid bucket size matches STL quantization step
    let cell_of = |w: [f32; 3]| -> [i64; 3] {
        [
            (f64::from(w[0]) / cell_size).floor() as i64,
            (f64::from(w[1]) / cell_size).floor() as i64,
            (f64::from(w[2]) / cell_size).floor() as i64,
        ]
    };
    let mut seen_world: BTreeSet<[u32; 3]> = BTreeSet::new();
    let mut seen_local: BTreeSet<[u32; 3]> = BTreeSet::new();
    let mut grid: BTreeMap<[i64; 3], Vec<usize>> = BTreeMap::new();
    let has_collision = |cand: QuantPair,
                         seen_w: &BTreeSet<[u32; 3]>,
                         seen_l: &BTreeSet<[u32; 3]>,
                         gr: &BTreeMap<[i64; 3], Vec<usize>>,
                         cache: &[QuantPair]|
     -> bool {
        if seen_w.contains(&cand.world_bits) || seen_l.contains(&cand.local) {
            return true;
        }
        let c = cell_of(cand.world_f32);
        for dx in -1..=1_i64 {
            for dy in -1..=1_i64 {
                for dz in -1..=1_i64 {
                    if let Some(bucket) = gr.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) {
                        for &other in bucket {
                            if pairs_collide(cand, cache[other], stl_step) {
                                return true;
                            }
                        }
                    }
                }
            }
        }
        false
    };

    let mut offsets: Vec<[i8; 3]> = Vec::with_capacity(26);
    for dx in -1..=1_i8 {
        for dy in -1..=1_i8 {
            for dz in -1..=1_i8 {
                if dx != 0 || dy != 0 || dz != 0 {
                    offsets.push([dx, dy, dz]);
                }
            }
        }
    }
    offsets.sort_by_key(|&[dx, dy, dz]| {
        i32::from(dx) * i32::from(dx)
            + i32::from(dy) * i32::from(dy)
            + i32::from(dz) * i32::from(dz)
    });

    for vi in 0..verts.len() {
        if !active_verts[vi] {
            continue;
        }
        if has_collision(cache[vi], &seen_world, &seen_local, &grid, &cache) {
            let mut step = [0.0_f64; 3];
            for k in 0..3 {
                let w = f64::from(cache[vi].world_f32[k]);
                let next_up = f64::from(f32::from_bits(cache[vi].world_bits[k].wrapping_add(1)));
                let ulp = (next_up - w).abs().max(f64::from(f32::EPSILON) * w.abs());
                step[k] = ulp.max(1.05 * stl_step);
            }
            if step[0].max(step[1]).max(step[2]) <= 0.05 * span {
                // H-3: dimensionless nudge cap relative to part span
                let base = verts[vi];
                for &[dx, dy, dz] in &offsets {
                    let cand_pos = [
                        base[0] + f64::from(dx) * step[0],
                        base[1] + f64::from(dy) * step[1],
                        base[2] + f64::from(dz) * step[2],
                    ];
                    let cand_pair = compute_quant_pair(cand_pos, origin_f64);
                    if !has_collision(cand_pair, &seen_world, &seen_local, &grid, &cache) {
                        verts[vi] = cand_pos;
                        cache[vi] = cand_pair;
                        break;
                    }
                }
            }
        }
        seen_world.insert(cache[vi].world_bits);
        seen_local.insert(cache[vi].local);
        grid.entry(cell_of(cache[vi].world_f32))
            .or_default()
            .push(vi);
    }

    let mut remap: Vec<Option<usize>> = vec![None; verts.len()];
    let mut new_verts: Vec<[f64; 3]> = Vec::new();
    let mut new_tris: Vec<[usize; 3]> = Vec::with_capacity(active_tri_count);
    for (ti, &[a, b, c]) in tris.iter().enumerate() {
        if !tri_active[ti] {
            continue;
        }
        let mut tri_out = [0usize; 3];
        for (slot, vi) in [a, b, c].into_iter().enumerate() {
            let mapped = match remap[vi] {
                Some(idx) => idx,
                None => {
                    let idx = new_verts.len();
                    new_verts.push(verts[vi]);
                    remap[vi] = Some(idx);
                    idx
                }
            };
            tri_out[slot] = mapped;
        }
        if tri_out[0] != tri_out[1] && tri_out[1] != tri_out[2] && tri_out[2] != tri_out[0] {
            new_tris.push(tri_out);
        }
    }
    *verts = new_verts;
    *tris = new_tris;
}

fn build_glb_mesh(
    verts: &[[f64; 3]],
    tris: &[[usize; 3]],
    origin_f32: [f32; 3],
) -> Result<GlbMesh, String> {
    let origin_f64 = [
        f64::from(origin_f32[0]),
        f64::from(origin_f32[1]),
        f64::from(origin_f32[2]),
    ];
    let mut positions: Vec<f32> = Vec::with_capacity(verts.len() * 3);
    for p in verts {
        positions.push((p[0] - origin_f64[0]) as f32);
        positions.push((p[1] - origin_f64[1]) as f32);
        positions.push((p[2] - origin_f64[2]) as f32);
    }
    let mut indices: Vec<u32> = Vec::with_capacity(tris.len() * 3);
    for &[i, j, k] in tris {
        indices.push(u32::try_from(i).map_err(|_| "vertex index overflow".to_string())?);
        indices.push(u32::try_from(j).map_err(|_| "vertex index overflow".to_string())?);
        indices.push(u32::try_from(k).map_err(|_| "vertex index overflow".to_string())?);
    }
    if indices.is_empty() {
        return Err("realized boundary produced zero triangles".to_string());
    }
    Ok(GlbMesh { positions, indices })
}

fn realized_to_centered_glb_mesh_with_tol(
    realized: &Realized,
    tol: Option<f64>,
    center_far: bool,
) -> Result<(GlbMesh, [f32; 3], TessellationReport), String> {
    let with_nets = truck_shapeops::boolean::result_table::assembled_with_source_nets(realized);
    let boundary = with_nets
        .as_ref()
        .or_else(|| realized.assembled())
        .ok_or_else(|| "realized solid carries no assembled boundary".to_string())?;
    let protected_prefix = boundary.vertices().len();
    let (mut verts, mut tris, report) = if let Some(t) = tol.filter(|t| t.is_finite() && *t > 0.0) {
        tessellate_boundary_adaptive(boundary, t)
    } else {
        let base = boundary.vertices();
        let mut all_tris = Vec::new();
        for face in boundary.faces() {
            all_tris.extend(triangulate_leaf_face(base, face));
        }
        (base.to_vec(), all_tris, TessellationReport::default())
    };
    let quant_scale = realized
        .result_table()
        .map(|t| bbox_diag_from_bounds(t.bbox()))
        .unwrap_or_else(|| bbox_diag_from_bounds(bbox_from_points(&verts)));
    let origin_f32 = if center_far {
        choose_center_origin(&verts)
    } else {
        [0.0; 3]
    };
    sanitize_and_close_f64_mesh(&mut verts, &mut tris);
    if tol.is_none() && !is_closed_manifold_and_noncollinear(&verts, &tris, quant_scale) {
        const DEFLECTION_RATIO: f64 = 5.0e-4; // H-3: scale-aware deflection ratio matching run.py
        const MIN_DEFLECTION: f64 = 1.0e-7; // H-3: minimum scale-aware deflection floor
        let fallback_tol = (DEFLECTION_RATIO * quant_scale).clamp(MIN_DEFLECTION, 0.02);
        let (mut fb_verts, mut fb_tris, _) = tessellate_boundary_adaptive(boundary, fallback_tol);
        sanitize_and_close_f64_mesh(&mut fb_verts, &mut fb_tris);
        let fb_scale = bbox_diag_from_bounds(bbox_from_points(&fb_verts));
        if is_closed_manifold_and_noncollinear(&fb_verts, &fb_tris, fb_scale) {
            verts = fb_verts;
            tris = fb_tris;
        }
    }
    collapse_quantized_edges(
        &mut verts,
        &mut tris,
        origin_f32,
        quant_scale,
        protected_prefix,
    );
    let mesh = build_glb_mesh(&verts, &tris, origin_f32)?;
    Ok((mesh, origin_f32, report))
}

fn triangles_to_centered_glb_mesh(triangles: &[[f64; 9]]) -> Result<(GlbMesh, [f32; 3]), String> {
    let mut index_map: BTreeMap<[u64; 3], usize> = BTreeMap::new();
    let mut verts: Vec<[f64; 3]> = Vec::new();
    let mut tris: Vec<[usize; 3]> = Vec::with_capacity(triangles.len());
    for tri in triangles {
        let mut idx = [0usize; 3];
        for (slot, dst) in idx.iter_mut().enumerate() {
            let p = [tri[slot * 3], tri[slot * 3 + 1], tri[slot * 3 + 2]];
            let bits = [p[0].to_bits(), p[1].to_bits(), p[2].to_bits()];
            *dst = match index_map.get(&bits) {
                Some(&existing) => existing,
                None => {
                    let id = verts.len();
                    verts.push(p);
                    index_map.insert(bits, id);
                    id
                }
            };
        }
        if idx[0] != idx[1] && idx[1] != idx[2] && idx[2] != idx[0] {
            tris.push(idx);
        }
    }
    let quant_scale = bbox_diag_from_bounds(bbox_from_points(&verts));
    let origin_f32 = choose_center_origin(&verts);
    let protected_prefix = verts.len();
    sanitize_and_close_f64_mesh(&mut verts, &mut tris);
    collapse_quantized_edges(
        &mut verts,
        &mut tris,
        origin_f32,
        quant_scale,
        protected_prefix,
    );
    let mesh = build_glb_mesh(&verts, &tris, origin_f32)?;
    Ok((mesh, origin_f32))
}

/// Tessellates one [`Realized`] boundary into an indexed [`GlbMesh`] using the
/// existing boundary vertices (legacy unrefined mode).
pub fn realized_to_glb_mesh(realized: &Realized) -> Result<GlbMesh, String> {
    realized_to_glb_mesh_with_tol(realized, None).map(|(mesh, _)| mesh)
}

/// Tessellates one [`Realized`] boundary into an indexed [`GlbMesh`], applying
/// adaptive shared-edge + curved-face interior refinement when `tol` is `Some`.
pub fn realized_to_glb_mesh_with_tol(
    realized: &Realized,
    tol: Option<f64>,
) -> Result<(GlbMesh, TessellationReport), String> {
    realized_to_centered_glb_mesh_with_tol(realized, tol, false)
        .map(|(mesh, _, report)| (mesh, report))
}

/// Emits a [`SolidSet`] directly to a GLB file from its realized boundary
/// (Step 3 P0d), returning `(parts, triangles)`.
pub fn write_solid_set_glb(set: &SolidSet, path: &str) -> Result<(usize, usize), String> {
    write_render_glb(set, path, None)
}

/// Emits a [`SolidSet`] to a GLB file using the adaptive deflection and render-normal
/// path exercised by `bd_realize_glb`, returning `(parts, triangles)`.
#[doc(hidden)]
pub fn write_solid_set_glb_with_deflection(
    set: &SolidSet,
    path: &str,
    tree: &TreeNode,
    deflection: f64,
) -> Result<(usize, usize), String> {
    write_render_glb(set, path, Some((tree, deflection)))
}

fn render_members<'a>(tree: &'a TreeNode, rows: &mut Vec<&'a TreeNode>) {
    if let TreeNode::Group { group, .. } = tree {
        for member in group {
            render_members(member, rows);
        }
    } else {
        rows.push(tree);
    }
}

/// Split vertex attributes at sharp creases before emitting interpolated normals.
/// Deterministic (`BTreeMap`) and preserves every triangle in closed meshes.
fn render_normals(mesh: &GlbMesh) -> Result<(GlbMesh, Vec<f32>), String> {
    let vert_count = mesh.positions.len() / 3;
    let tri_count = mesh.indices.len() / 3;
    if vert_count == 0 || tri_count == 0 {
        return Err("display mesh contains no nondegenerate triangle".into());
    }
    let positions_f64: Vec<[f64; 3]> = mesh
        .positions
        .chunks_exact(3)
        .map(|p| [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])])
        .collect();
    let mut face_normals: Vec<[f64; 3]> = Vec::with_capacity(tri_count);
    let mut valid_normal: Vec<bool> = Vec::with_capacity(tri_count);
    let mut vert_corners: Vec<Vec<(usize, usize)>> = vec![Vec::new(); vert_count];
    let mut any_valid = false;
    for ti in 0..tri_count {
        let base = 3 * ti;
        let ids = [
            mesh.indices[base] as usize,
            mesh.indices[base + 1] as usize,
            mesh.indices[base + 2] as usize,
        ];
        if ids[0] >= vert_count || ids[1] >= vert_count || ids[2] >= vert_count {
            return Err("render vertex index out of bounds".into());
        }
        let cr = cross3(
            sub3(positions_f64[ids[1]], positions_f64[ids[0]]),
            sub3(positions_f64[ids[2]], positions_f64[ids[0]]),
        );
        let len = norm3(cr);
        if len > 0.0 && len.is_finite() {
            face_normals.push([cr[0] / len, cr[1] / len, cr[2] / len]);
            valid_normal.push(true);
            any_valid = true;
        } else {
            face_normals.push([0.0, 0.0, 1.0]);
            valid_normal.push(false);
        }
        for (slot, &vid) in ids.iter().enumerate() {
            vert_corners[vid].push((ti, base + slot));
        }
    }
    if !any_valid {
        return Err("display mesh contains no nondegenerate triangle".into());
    }

    let cos_thresh = 45_f64.to_radians().cos();
    let mut corner_normals: Vec<[f32; 3]> = vec![[0.0, 0.0, 1.0]; mesh.indices.len()];
    for corners in &vert_corners {
        let mut clusters: Vec<([f64; 3], [f64; 3], Vec<usize>)> = Vec::new();
        let mut fallback_corners: Vec<usize> = Vec::new();
        for &(ti, corner_idx) in corners {
            if !valid_normal[ti] {
                fallback_corners.push(corner_idx);
                continue;
            }
            let fn_i = face_normals[ti];
            let mut matched = false;
            for (sum_n, unit_n, members) in &mut clusters {
                if dot3(fn_i, *unit_n) > cos_thresh {
                    sum_n[0] += fn_i[0];
                    sum_n[1] += fn_i[1];
                    sum_n[2] += fn_i[2];
                    let slen = norm3(*sum_n);
                    if slen > 0.0 && slen.is_finite() {
                        *unit_n = [sum_n[0] / slen, sum_n[1] / slen, sum_n[2] / slen];
                    }
                    members.push(corner_idx);
                    matched = true;
                    break;
                }
            }
            if !matched {
                clusters.push((fn_i, fn_i, vec![corner_idx]));
            }
        }
        if !fallback_corners.is_empty() {
            if let Some((_, _, first_members)) = clusters.first_mut() {
                first_members.extend(fallback_corners);
            } else {
                clusters.push(([0.0, 0.0, 1.0], [0.0, 0.0, 1.0], fallback_corners));
            }
        }
        for (_, unit_n, members) in clusters {
            let n32 = [unit_n[0] as f32, unit_n[1] as f32, unit_n[2] as f32];
            if !n32.iter().all(|x| x.is_finite()) {
                return Err("degenerate render triangle".into());
            }
            for corner_idx in members {
                corner_normals[corner_idx] = n32;
            }
        }
    }

    let mut keys: BTreeMap<(usize, [u32; 3]), u32> = BTreeMap::new();
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::with_capacity(mesh.indices.len());
    for (corner_idx, &orig_vid) in mesh.indices.iter().enumerate() {
        let vid = orig_vid as usize;
        let normal = corner_normals[corner_idx];
        let key = (vid, normal.map(f32::to_bits));
        let index = match keys.get(&key) {
            Some(&id) => id,
            None => {
                let id =
                    u32::try_from(positions.len() / 3).map_err(|_| "render vertex overflow")?;
                positions.extend_from_slice(&mesh.positions[3 * vid..3 * vid + 3]);
                normals.extend(normal);
                keys.insert(key, id);
                id
            }
        };
        indices.push(index);
    }
    Ok((GlbMesh { positions, indices }, normals))
}

pub(crate) fn write_render_glb(
    set: &SolidSet,
    path: &str,
    source: Option<(&TreeNode, f64)>,
) -> Result<(usize, usize), String> {
    write_render_glb_with_report(set, path, source, None).map(|(parts, tris, _)| (parts, tris))
}

/// Evaluates adaptive curved-surface tessellation and computes an end-to-end
/// The grade of an accuracy report: `exact_planar` only when every face is
/// planar and nothing was fitted, snapped, or float-decided; `unbounded` when
/// some curved face was emitted flat, so no measured deviation covers it.
fn accuracy_grade(
    curved_faces: usize,
    unrefined_curved_faces: usize,
    max_fit_error: f64,
    max_construction_error: f64,
    all_certified: bool,
) -> String {
    if unrefined_curved_faces > 0 || !max_fit_error.is_finite() {
        "unbounded".to_string()
    } else if curved_faces == 0
        && max_fit_error == 0.0
        && max_construction_error == 0.0
        && all_certified
    {
        "exact_planar".to_string()
    } else {
        "sampled_bound".to_string()
    }
}

/// [`AccuracyReport`] over `set` without writing a GLB file.
pub fn solid_set_accuracy(
    set: &SolidSet,
    tree: Option<&TreeNode>,
    tess_tol: f64,
    requested_budget: Option<f64>,
) -> Result<AccuracyReport, String> {
    let mut rows = Vec::new();
    if let Some(t) = tree {
        render_members(t, &mut rows);
    }
    let max_fit_error = tree.map(tree_max_fit_error).unwrap_or(0.0);
    let max_construction_error = set
        .members()
        .iter()
        .map(|m| m.realized().construction_grade().max_eta())
        .fold(0.0_f64, f64::max);
    let all_certified = set.members().iter().all(|m| {
        matches!(
            m.realized().construction_grade().worst(),
            truck_epistemics::P2Grade::Certified
        )
    });
    let effective_tess_tol = match requested_budget {
        Some(budget) => (budget - max_fit_error - max_construction_error)
            .min(tess_tol)
            .max(budget * 0.1),
        None => tess_tol,
    };
    let mut max_tess_err = 0.0_f64;
    let mut worst_part = None;
    let mut worst_face = None;
    let mut curved_faces = 0usize;
    let mut unrefined_curved_faces = 0usize;
    let mut interior_points_added = 0usize;
    let mut edge_subdivisions = 0usize;
    for (idx, member) in set.members().iter().enumerate() {
        let (_, rep) = realized_to_glb_mesh_with_tol(member.realized(), Some(effective_tess_tol))?;
        curved_faces += rep.curved_faces;
        unrefined_curved_faces += rep.unrefined_curved_faces;
        interior_points_added += rep.interior_points_added;
        edge_subdivisions += rep.edge_subdivisions;
        if rep.max_deviation > max_tess_err {
            max_tess_err = rep.max_deviation;
            worst_part = Some(idx);
            worst_face = rep.worst_face;
        }
    }
    let total_error = max_fit_error + max_construction_error + max_tess_err;
    let within_budget =
        unrefined_curved_faces == 0 && requested_budget.is_none_or(|b| total_error <= b);
    let grade = accuracy_grade(
        curved_faces,
        unrefined_curved_faces,
        max_fit_error,
        max_construction_error,
        all_certified,
    );
    Ok(AccuracyReport {
        requested_budget,
        max_fit_error,
        max_construction_error,
        max_tessellation_error: max_tess_err,
        total_error,
        worst_part,
        worst_face,
        curved_faces,
        unrefined_curved_faces,
        interior_points_added,
        edge_subdivisions,
        within_budget,
        grade,
    })
}

pub(crate) fn write_render_glb_with_report(
    set: &SolidSet,
    path: &str,
    source: Option<(&TreeNode, f64)>,
    requested_budget: Option<f64>,
) -> Result<(usize, usize, AccuracyReport), String> {
    let mut rows = Vec::new();
    let max_fit_error = if let Some((tree, _)) = source {
        render_members(tree, &mut rows);
        tree_max_fit_error(tree)
    } else {
        0.0
    };
    let max_construction_error = set
        .members()
        .iter()
        .map(|m| m.realized().construction_grade().max_eta())
        .fold(0.0_f64, f64::max);
    let all_certified = set.members().iter().all(|m| {
        matches!(
            m.realized().construction_grade().worst(),
            truck_epistemics::P2Grade::Certified
        )
    });
    let tess_tol = match (source.map(|(_, d)| d), requested_budget) {
        (Some(d), Some(budget)) => Some(
            (budget - max_fit_error - max_construction_error)
                .min(d)
                .max(budget * 0.1),
        ),
        (None, Some(budget)) => {
            Some((budget - max_fit_error - max_construction_error).max(budget * 0.1))
        }
        (Some(d), None) => Some(d),
        (None, None) => None,
    };

    let mut normals = Vec::new();
    let default_color = SrgbColor::new(0.75, 0.78, 0.82, 1.0);
    let mut payloads: Vec<GlbNodePayload> = Vec::with_capacity(set.len());
    let mut total_tris = 0usize;
    let mut max_tess_err = 0.0_f64;
    let mut worst_part = None;
    let mut worst_face = None;
    let mut curved_faces = 0usize;
    let mut unrefined_curved_faces = 0usize;
    let mut interior_points_added = 0usize;
    let mut edge_subdivisions = 0usize;

    for (idx, member) in set.members().iter().enumerate() {
        let mut used_lathe_override = false;
        let (mut mesh, origin_f32) = if let Some((_, deflection)) = source {
            if rows.len() == set.len()
                && let Some(TreeNode::Part { part }) = rows.get(idx).copied()
            {
                let scale = part
                    .scale
                    .unwrap_or([1.; 3])
                    .iter()
                    .map(|s| s.abs())
                    .fold(0., f64::max);
                let d = tess_tol.unwrap_or(deflection) / scale.max(1.0e-12);
                if let Some(tris) = super::leaf::lathe_display_triangles(&part.solid, d)? {
                    used_lathe_override = true;
                    triangles_to_centered_glb_mesh(&crate::bd_bridge::place_part_triangles(
                        part, &tris,
                    ))?
                } else {
                    let (m, origin, rep) =
                        realized_to_centered_glb_mesh_with_tol(member.realized(), tess_tol, true)?;
                    curved_faces += rep.curved_faces;
                    unrefined_curved_faces += rep.unrefined_curved_faces;
                    interior_points_added += rep.interior_points_added;
                    edge_subdivisions += rep.edge_subdivisions;
                    if rep.max_deviation > max_tess_err {
                        max_tess_err = rep.max_deviation;
                        worst_part = Some(idx);
                        worst_face = rep.worst_face;
                    }
                    (m, origin)
                }
            } else {
                let (m, origin, rep) =
                    realized_to_centered_glb_mesh_with_tol(member.realized(), tess_tol, true)?;
                curved_faces += rep.curved_faces;
                unrefined_curved_faces += rep.unrefined_curved_faces;
                interior_points_added += rep.interior_points_added;
                edge_subdivisions += rep.edge_subdivisions;
                if rep.max_deviation > max_tess_err {
                    max_tess_err = rep.max_deviation;
                    worst_part = Some(idx);
                    worst_face = rep.worst_face;
                }
                (m, origin)
            }
        } else {
            let (m, origin, rep) =
                realized_to_centered_glb_mesh_with_tol(member.realized(), tess_tol, true)?;
            curved_faces += rep.curved_faces;
            unrefined_curved_faces += rep.unrefined_curved_faces;
            interior_points_added += rep.interior_points_added;
            edge_subdivisions += rep.edge_subdivisions;
            if rep.max_deviation > max_tess_err {
                max_tess_err = rep.max_deviation;
                worst_part = Some(idx);
                worst_face = rep.worst_face;
            }
            (m, origin)
        };
        if source.is_some() || used_lathe_override {
            let (shaded, n) = render_normals(&mesh)?;
            mesh = shaded;
            normals.push(n);
        }
        total_tris += mesh.indices.len() / 3;
        let name = member
            .label()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("realized_{idx}"));
        let color = member.color().unwrap_or(default_color);
        payloads.push(GlbNodePayload {
            name,
            color,
            mesh: Some(mesh),
            parent: None,
            matrix: [
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
                origin_f32[0],
                origin_f32[1],
                origin_f32[2],
                1.0,
            ],
        });
    }
    let bytes = emit_with_normals(&payloads, &normals)
        .map_err(|e| format!("GLB emission failed: {e:?}"))?;
    std::fs::write(path, bytes).map_err(|e| format!("failed to write GLB {path}: {e}"))?;
    let total_error = max_fit_error + max_construction_error + max_tess_err;
    let within_budget =
        unrefined_curved_faces == 0 && requested_budget.is_none_or(|b| total_error <= b);
    let grade = accuracy_grade(
        curved_faces,
        unrefined_curved_faces,
        max_fit_error,
        max_construction_error,
        all_certified,
    );
    let report = AccuracyReport {
        requested_budget,
        max_fit_error,
        max_construction_error,
        max_tessellation_error: max_tess_err,
        total_error,
        worst_part,
        worst_face,
        curved_faces,
        unrefined_curved_faces,
        interior_points_added,
        edge_subdivisions,
        within_budget,
        grade,
    };
    Ok((payloads.len(), total_tris, report))
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn mesh_volume(mesh: &GlbMesh) -> f64 {
        let p = |i: u32| {
            let k = i as usize * 3;
            [
                f64::from(mesh.positions[k]),
                f64::from(mesh.positions[k + 1]),
                f64::from(mesh.positions[k + 2]),
            ]
        };
        mesh.indices
            .chunks(3)
            .map(|t| {
                let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
                a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                    + a[2] * (b[0] * c[1] - b[1] * c[0])
            })
            .sum::<f64>()
            / 6.0
    }

    #[test]
    fn a_union_tessellates_its_untouched_cylinder_like_the_cylinder_alone() {
        // The box does not touch the cylinder, so every cylinder face reaches
        // the result whole. Each must still be refined on its source surface,
        // not triangulated from its corners.
        let cylinder = r#"{"part": {"solid": {"kind": "cylinder", "radius": 13.0, "height": 104.0, "axis": "z"}, "x": 0, "y": 0, "z": 0}}"#;
        let tree: TreeNode = serde_json::from_str(&format!(
            r#"{{"boolean": {{"a": {cylinder}, "b": {{"part": {{"solid": {{"kind": "box", "length": 1, "width": 1, "height": 1}}, "x": 100, "y": 0, "z": 0}}}}, "mode": "union"}}}}"#
        ))
        .expect("tree");
        let set = crate::realize::realize_tree(&tree).expect("the union builds");
        let realized = set.members()[0].realized();
        let (mesh, report) = realized_to_glb_mesh_with_tol(realized, Some(1.0e-2)).expect("a mesh");
        assert_eq!(report.unrefined_curved_faces, 0);
        assert!(report.curved_faces > 0);
        let exact = std::f64::consts::PI * 13.0 * 13.0 * 104.0 + 1.0;
        let volume = mesh_volume(&mesh);
        assert!(
            (volume - exact).abs() <= 1.0e-3 * exact,
            "mesh volume {volume} against {exact}"
        );
    }
}

#[cfg(test)]
mod holed_face_tests {
    use super::*;

    fn exact_volume(tree: &str) -> f64 {
        let tree: TreeNode = serde_json::from_str(tree).expect("tree");
        let set = crate::realize::realize_tree(&tree).expect("the tree builds");
        let volume = solid_set_facts(&set).volume;
        // The rendered mesh refines every curved face, holes included, and
        // encloses the exact volume to within its sag.
        let (mesh, report) =
            realized_to_glb_mesh_with_tol(set.members()[0].realized(), Some(1.0e-2))
                .expect("a mesh");
        assert_eq!(report.unrefined_curved_faces, 0);
        let meshed = super::tests::mesh_volume(&mesh);
        assert!(
            (meshed - volume).abs() <= 1.0e-3 * volume,
            "mesh volume {meshed} against exact {volume}"
        );
        volume
    }

    #[test]
    fn a_curved_face_with_a_hole_keeps_its_exact_volume() {
        // A bolt crosses the wall of a large cylinder radially, away from its
        // seams: the union's wall face has a hole where the bolt leaves it,
        // the intersection's pieces have none. Union plus intersection is
        // the two volumes.
        let wall = r#"{"part": {"solid": {"kind": "cylinder", "radius": 62.0, "height": 300.0, "axis": "z"}, "x": 0, "y": 0, "z": 0}}"#;
        let bolt = r#"{"part": {"solid": {"kind": "cylinder", "radius": 13.0, "height": 40.0, "axis": "z"}, "x": 43.84062043356595, "y": 43.84062043356595, "z": 0, "rotation": {"x_dir": [0.0, 0.0, 1.0], "y_dir": [0.7071067811865476, -0.7071067811865476, 0.0], "z_dir": [0.7071067811865476, 0.7071067811865476, 0.0]}}}"#;
        let union = exact_volume(&format!(
            r#"{{"boolean": {{"a": {wall}, "b": {bolt}, "mode": "union"}}}}"#
        ));
        let meet = exact_volume(&format!(
            r#"{{"boolean": {{"a": {wall}, "b": {bolt}, "mode": "intersect"}}}}"#
        ));
        let pi = std::f64::consts::PI;
        let expected = pi * 62.0 * 62.0 * 300.0 + pi * 13.0 * 13.0 * 40.0;
        assert!(meet > 0.0 && meet < pi * 13.0 * 13.0 * 40.0);
        assert!(
            (union + meet - expected).abs() <= 1.0e-6 * expected,
            "union {union} + intersection {meet} is not {expected}"
        );
    }
}

#[cfg(test)]
mod lathe_fit_tests {
    use super::*;

    fn report(tree: &str) -> AccuracyReport {
        let tree: TreeNode = serde_json::from_str(tree).expect("tree");
        let set = crate::realize::realize_tree(&tree).expect("the lathe builds");
        solid_set_accuracy(&set, Some(&tree), 1.0e-2, None).expect("a report")
    }

    #[test]
    fn a_lathe_ring_reports_no_chord_sag() {
        // The ring is exact: the report carries no chord sag.
        let ring = report(
            r#"{"part": {"solid": {"kind": "lathe", "profile": [
                {"kind": "line", "a": [20.0, 0.0], "b": [30.0, 0.0]},
                {"kind": "line", "a": [30.0, 0.0], "b": [30.0, -50.0]},
                {"kind": "line", "a": [30.0, -50.0], "b": [20.0, -50.0]},
                {"kind": "line", "a": [20.0, -50.0], "b": [20.0, 0.0]}],
                "arc_deg": 360.0}, "x": 0, "y": 0, "z": 0}}"#,
        );
        assert!(
            ring.max_fit_error.abs() <= 1.0e-12,
            "{}",
            ring.max_fit_error
        );
        assert_ne!(ring.grade, "exact_planar");
    }

    #[test]
    fn a_lathe_with_a_chorded_spline_profile_is_unbounded() {
        let ring = report(
            r#"{"part": {"solid": {"kind": "lathe", "profile": [
                {"kind": "line", "a": [20.0, 0.0], "b": [30.0, 0.0]},
                {"kind": "spline", "points": [[30.0, 0.0], [32.0, -25.0], [30.0, -50.0]]},
                {"kind": "line", "a": [30.0, -50.0], "b": [20.0, -50.0]},
                {"kind": "line", "a": [20.0, -50.0], "b": [20.0, 0.0]}],
                "arc_deg": 360.0}, "x": 0, "y": 0, "z": 0}}"#,
        );
        assert_eq!(ring.grade, "unbounded");
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;

    #[test]
    fn a_lathe_profile_that_touches_itself_refuses_at_its_leaf() {
        // A wall that steps out by more than its thickness: the band r 50..64
        // below s = 10 and r 72..86 above it meet only along r 64..72 at
        // s = 10, where the two step edges run along each other.
        let ring = [
            [50.0, 0.0],
            [64.0, 0.0],
            [64.0, 10.0],
            [86.0, 10.0],
            [86.0, 20.0],
            [72.0, 20.0],
            [72.0, 10.0],
            [50.0, 10.0],
        ];
        let edges: Vec<String> = (0..ring.len())
            .map(|i| {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                format!(
                    r#"{{"kind": "line", "a": [{}, {}], "b": [{}, {}]}}"#,
                    a[0], a[1], b[0], b[1]
                )
            })
            .collect();
        let tree: TreeNode = serde_json::from_str(&format!(
            r#"{{"part": {{"solid": {{"kind": "lathe", "profile": [{}], "arc_deg": 180.0}}, "x": 0, "y": 0, "z": 0}}}}"#,
            edges.join(", ")
        ))
        .expect("tree");
        let error = format!(
            "{:?}",
            crate::realize::realize_tree(&tree)
                .err()
                .expect("a refusal")
        );
        assert!(error.contains("touches itself"), "{error}");
    }

    #[test]
    fn a_prism_profile_that_doubles_back_refuses_at_its_leaf() {
        // A square with a zero-width spike: up from (5, 10) to (5, 15) and
        // straight back. Its two spike sides would be two coincident faces.
        let line = |a: [f64; 2], b: [f64; 2]| {
            format!(
                r#"{{"kind": "line", "a": [{}, {}, 0.0], "b": [{}, {}, 0.0]}}"#,
                a[0], a[1], b[0], b[1]
            )
        };
        let ring = [
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, 10.0],
            [5.0, 10.0],
            [5.0, 15.0],
            [5.0, 10.0],
            [0.0, 10.0],
        ];
        let edges: Vec<String> = (0..ring.len())
            .map(|i| line(ring[i], ring[(i + 1) % ring.len()]))
            .collect();
        let tree: TreeNode = serde_json::from_str(&format!(
            r#"{{"part": {{"solid": {{"kind": "prism", "profile": [{}], "amount": 3.0, "both": false}}, "x": 0, "y": 0, "z": 0}}}}"#,
            edges.join(", ")
        ))
        .expect("tree");
        let error = format!(
            "{:?}",
            crate::realize::realize_tree(&tree)
                .err()
                .expect("a refusal")
        );
        assert!(error.contains("doubles back"), "{error}");
    }
}

#[cfg(test)]
mod analytic_flux_tests {
    use super::*;

    fn exact_volume(tree: &str) -> f64 {
        let tree: TreeNode = serde_json::from_str(tree).expect("tree");
        let set = crate::realize::realize_tree(&tree).expect("the lathe builds");
        solid_set_facts(&set).volume
    }

    /// A lathe of `profile` (radius, axial) pairs, placed off the origin and
    /// tilted so the position field's origin is far from the axis.
    fn placed_lathe(profile: &[(f64, f64)]) -> String {
        let n = profile.len();
        let edges: Vec<String> = (0..n)
            .map(|i| {
                let (a, b) = (profile[i], profile[(i + 1) % n]);
                format!(
                    r#"{{"kind": "line", "a": [{}, {}], "b": [{}, {}]}}"#,
                    a.0, a.1, b.0, b.1
                )
            })
            .collect();
        format!(
            r#"{{"part": {{"solid": {{"kind": "lathe", "profile": [{}], "arc_deg": 360.0}}, "x": 140.0, "y": -75.0, "z": 30.0, "rotation": {{"x_dir": [0.0, 0.6, -0.8], "y_dir": [1.0, 0.0, 0.0], "z_dir": [0.0, -0.8, -0.6]}}}}}}"#,
            edges.join(", ")
        )
    }

    #[test]
    fn a_tilted_cylinder_far_from_the_origin_keeps_its_volume() {
        // Each side face's flux holds an origin term r * c . rho over the
        // face; on a ruling the chart angle barely moves, and the closed form
        // must not divide rounding noise by that tiny step (it lost 3 % of
        // this cylinder 2 m from the origin).
        let cylinder = r#"{"part": {"solid": {"kind": "cylinder", "radius": 1.8, "height": 30.0, "axis": "z"}, "x": 342.26107971280794, "y": 7.07893767274513, "z": -2116.0447436290783, "rotation": {"x_dir": [-0.5, 0.8660254037844387, 0.0], "y_dir": [-0.28609185996551896, -0.16517521236405306, 0.9438583563660174], "z_dir": [0.8174053141871969, 0.47192917818300867, 0.33035042472810467]}}}"#;
        let volume = exact_volume(cylinder);
        let exact = std::f64::consts::PI * 1.8 * 1.8 * 30.0;
        assert!(
            (volume - exact).abs() <= 1.0e-9 * exact,
            "cylinder {volume} vs {exact}"
        );
    }

    #[test]
    fn revolved_volumes_are_exact_off_the_origin() {
        use std::f64::consts::PI;
        // A ring r 20..30 over 50: pi (30^2 - 20^2) 50.
        let ring = exact_volume(&placed_lathe(&[
            (20.0, 0.0),
            (30.0, 0.0),
            (30.0, 50.0),
            (20.0, 50.0),
        ]));
        let ring_exact = PI * (900.0 - 400.0) * 50.0;
        assert!(
            (ring - ring_exact).abs() <= 1.0e-9 * ring_exact,
            "ring {ring} vs {ring_exact}"
        );
        // A hollow frustum: outer cone r 30 -> 18 over 40, bore r 10.
        let frustum = exact_volume(&placed_lathe(&[
            (10.0, 0.0),
            (30.0, 0.0),
            (18.0, 40.0),
            (10.0, 40.0),
        ]));
        let frustum_exact = PI * 40.0 / 3.0 * (900.0 + 540.0 + 324.0) - PI * 100.0 * 40.0;
        assert!(
            (frustum - frustum_exact).abs() <= 1.0e-9 * frustum_exact,
            "frustum {frustum} vs {frustum_exact}"
        );
    }
}

#[cfg(test)]
mod watertight_glb_tests {
    use super::*;

    fn parse_glb_world_tris(bytes: &[u8]) -> (Vec<[f32; 16]>, Vec<[[f32; 3]; 3]>, bool, f64) {
        assert!(bytes.len() >= 12);
        let total_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
        assert!(total_len <= bytes.len());
        let mut offset = 12usize;
        let mut gltf: serde_json::Value = serde_json::Value::Null;
        let mut bin: &[u8] = &[];
        while offset + 8 <= total_len {
            let chunk_len = u32::from_le_bytes([
                bytes[offset],
                bytes[offset + 1],
                bytes[offset + 2],
                bytes[offset + 3],
            ]) as usize;
            let chunk_type = u32::from_le_bytes([
                bytes[offset + 4],
                bytes[offset + 5],
                bytes[offset + 6],
                bytes[offset + 7],
            ]);
            offset += 8;
            let chunk = &bytes[offset..offset + chunk_len];
            offset += chunk_len;
            if chunk_type == 0x4e4f_534a {
                gltf = serde_json::from_slice(chunk).expect("valid gltf json");
            } else if chunk_type == 0x004e_4942 {
                bin = chunk;
            }
        }
        let buffer_views = gltf["bufferViews"].as_array().expect("bufferViews");
        let accessors = gltf["accessors"].as_array().expect("accessors");
        let meshes = gltf["meshes"].as_array().expect("meshes");
        let nodes = gltf["nodes"].as_array().expect("nodes");

        let mut matrices = Vec::new();
        let mut tris = Vec::new();
        let mut vert_map: BTreeMap<[u32; 3], usize> = BTreeMap::new();
        let mut edges: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        let mut has_degenerate = false;

        for node in nodes {
            let Some(mesh_idx) = node.get("mesh").and_then(|v| v.as_u64()) else {
                continue;
            };
            let mut mat = [0.0_f32; 16];
            if let Some(arr) = node.get("matrix").and_then(|v| v.as_array()) {
                for (i, v) in arr.iter().take(16).enumerate() {
                    mat[i] = v.as_f64().expect("matrix float") as f32;
                }
            } else {
                mat = [
                    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
                ];
            }
            matrices.push(mat);
            let prim = &meshes[mesh_idx as usize]["primitives"][0];
            let pos_acc =
                &accessors[prim["attributes"]["POSITION"].as_u64().expect("pos acc") as usize];
            let pos_bv = &buffer_views[pos_acc["bufferView"].as_u64().expect("pos bv") as usize];
            let pos_off = pos_bv["byteOffset"].as_u64().unwrap_or(0) as usize
                + pos_acc["byteOffset"].as_u64().unwrap_or(0) as usize;
            let pos_count = pos_acc["count"].as_u64().expect("pos count") as usize;
            let mut local_to_vid = Vec::with_capacity(pos_count);
            let mut world_pts = Vec::with_capacity(pos_count);
            for i in 0..pos_count {
                let p_off = pos_off + i * 12;
                let lx = f64::from(f32::from_le_bytes([
                    bin[p_off],
                    bin[p_off + 1],
                    bin[p_off + 2],
                    bin[p_off + 3],
                ]));
                let ly = f64::from(f32::from_le_bytes([
                    bin[p_off + 4],
                    bin[p_off + 5],
                    bin[p_off + 6],
                    bin[p_off + 7],
                ]));
                let lz = f64::from(f32::from_le_bytes([
                    bin[p_off + 8],
                    bin[p_off + 9],
                    bin[p_off + 10],
                    bin[p_off + 11],
                ]));
                let wx = (f64::from(mat[0]) * lx
                    + f64::from(mat[4]) * ly
                    + f64::from(mat[8]) * lz
                    + f64::from(mat[12])) as f32;
                let wy = (f64::from(mat[1]) * lx
                    + f64::from(mat[5]) * ly
                    + f64::from(mat[9]) * lz
                    + f64::from(mat[13])) as f32;
                let wz = (f64::from(mat[2]) * lx
                    + f64::from(mat[6]) * ly
                    + f64::from(mat[10]) * lz
                    + f64::from(mat[14])) as f32;
                let bits = [wx.to_bits(), wy.to_bits(), wz.to_bits()];
                let vid = match vert_map.get(&bits) {
                    Some(&id) => id,
                    None => {
                        let id = vert_map.len();
                        vert_map.insert(bits, id);
                        id
                    }
                };
                local_to_vid.push(vid);
                world_pts.push([wx, wy, wz]);
            }

            let idx_acc = &accessors[prim["indices"].as_u64().expect("idx acc") as usize];
            let idx_bv = &buffer_views[idx_acc["bufferView"].as_u64().expect("idx bv") as usize];
            let idx_off = idx_bv["byteOffset"].as_u64().unwrap_or(0) as usize
                + idx_acc["byteOffset"].as_u64().unwrap_or(0) as usize;
            let idx_count = idx_acc["count"].as_u64().expect("idx count") as usize;
            for i in (0..idx_count).step_by(3) {
                let mut tri_idx = [0usize; 3];
                for (slot, dst) in tri_idx.iter_mut().enumerate() {
                    let o = idx_off + (i + slot) * 4;
                    *dst =
                        u32::from_le_bytes([bin[o], bin[o + 1], bin[o + 2], bin[o + 3]]) as usize;
                }
                let [ua, ub, uc] = tri_idx.map(|id| local_to_vid[id]);
                if ua == ub || ub == uc || uc == ua {
                    has_degenerate = true;
                }
                *edges.entry((ua, ub)).or_insert(0) += 1;
                *edges.entry((ub, uc)).or_insert(0) += 1;
                *edges.entry((uc, ua)).or_insert(0) += 1;
                tris.push([
                    world_pts[tri_idx[0]],
                    world_pts[tri_idx[1]],
                    world_pts[tri_idx[2]],
                ]);
            }
        }
        let closed = !tris.is_empty()
            && !has_degenerate
            && edges
                .iter()
                .all(|(&(u, v), &cnt)| cnt == 1 && edges.get(&(v, u)) == Some(&1));
        let anchor = tris.first().map(|t| t[0]).unwrap_or([0.0; 3]);
        let vol6: f64 = tris
            .iter()
            .map(|t| {
                let a = sub3(t[0].map(f64::from), anchor.map(f64::from));
                let b = sub3(t[1].map(f64::from), anchor.map(f64::from));
                let c = sub3(t[2].map(f64::from), anchor.map(f64::from));
                dot3(a, cross3(b, c))
            })
            .sum();
        (matrices, tris, closed, (vol6 / 6.0).abs())
    }

    #[test]
    fn sanitize_eliminates_collinear_sliver_without_opening_mesh() {
        // Tetrahedron [0,1,2,3] with vertex 4 placed on edge 0->1, and a
        // collinear zero-area triangle [0,4,1] paired against [1,0,3].
        let mut verts = vec![
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [1.0, 2.0, 0.0],
            [1.0, 1.0, 2.0],
            [1.0, 0.0, 0.0],
        ];
        let mut tris = vec![
            [0, 2, 4],
            [4, 2, 1],
            [0, 4, 1], // zero-area collinear ear
            [1, 0, 3],
            [1, 3, 2],
            [2, 3, 0],
        ];
        sanitize_and_close_f64_mesh(&mut verts, &mut tris);
        assert!(is_closed_manifold_and_noncollinear(&verts, &tris, 4.0));
        assert_eq!(tris.len(), 6);
    }

    #[test]
    fn write_render_glb_centers_1e6_and_stays_watertight_with_normals() {
        let tree_str = r#"{"boolean":{"mode":"union","a":{"part":{"solid":{"kind":"sphere","radius":5.0},"x":600000.0,"y":-800000.0,"z":0.0}},"b":{"part":{"solid":{"kind":"sphere","radius":4.0},"x":600002.0,"y":-799997.0,"z":6.0}}}}"#;
        let tree: TreeNode = serde_json::from_str(tree_str).expect("tree");
        let set = crate::realize::realize_tree(&tree).expect("realizes");
        let facts = solid_set_facts(&set);
        assert!(facts.valid);
        assert!(
            set.members()
                .iter()
                .all(|m| m.realized().result_table().is_some())
        );
        let diag = bbox_diag_from_bounds(facts.bbox);
        let deflection = (5.0e-4 * diag).clamp(1.0e-7, 0.02); // H-3: scale-aware deflection
        let path = std::env::temp_dir().join("query_unit_1e6_balls.glb");
        let path_str = path.to_str().expect("utf8 path");
        let (_, _, _) =
            write_render_glb_with_report(&set, path_str, Some((&tree, deflection)), None)
                .expect("writes glb");
        let bytes = std::fs::read(&path).expect("reads glb");
        let _ = std::fs::remove_file(&path);
        let (mats, _, closed, vol) = parse_glb_world_tris(&bytes);
        assert!(closed, "1e6 GLB mesh must be closed");
        assert!(mats[0][12].abs() > 1.0e5, "expected centered node matrix");
        let rel = (vol - facts.volume).abs() / facts.volume.abs().max(1.0e-12); // H-3: rel tol check
        assert!(rel <= 2.0e-2, "volume rel err {rel} > 2e-2");
    }
}
