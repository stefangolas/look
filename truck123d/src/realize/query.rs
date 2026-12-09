#![deny(clippy::unwrap_used)]

//! Step 3 P0d & P1: Realized facts (exact carrier-aware volume, area, bbox),
//! realized GLB emission, and read-only selection queries (`edges`, `faces`)
//! over the persistent [`ResultTable`].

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
    /// True only when volume and area came from `ResultTable::exact_volume_and_area`,
    /// never from the faceted boundary mesh fallback when `result_table()` is `None`.
    #[serde(default)]
    pub exact_available: bool,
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
    let enabled = super::realize_cache_enabled();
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
    let enabled = super::realize_cache_enabled();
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
            exact_available: true,
        };
    }
    // Diagnostic fallback when a Realized has an assembled boundary without a
    // ResultTable: `exact_available` is explicitly false so faceted mesh
    // measurements are never mistaken for exact surface facts.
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
            exact_available: false,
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
        exact_available: false,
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
    let mut exact_available = !set.is_empty();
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
        exact_available &= f.exact_available;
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
        exact_available,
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
    let with_nets = truck_shapeops::boolean::result_table::assembled_with_source_nets(realized);
    let boundary = with_nets
        .as_ref()
        .or_else(|| realized.assembled())
        .ok_or_else(|| "realized solid carries no assembled boundary".to_string())?;
    let (verts, tris, report) = if let Some(t) = tol.filter(|t| t.is_finite() && *t > 0.0) {
        tessellate_boundary_adaptive(boundary, t)
    } else {
        let base = boundary.vertices();
        let mut all_tris = Vec::new();
        for face in boundary.faces() {
            all_tris.extend(triangulate_leaf_face(base, face));
        }
        (base.to_vec(), all_tris, TessellationReport::default())
    };
    let mut positions: Vec<f32> = Vec::with_capacity(verts.len() * 3);
    for p in &verts {
        positions.push(p[0] as f32);
        positions.push(p[1] as f32);
        positions.push(p[2] as f32);
    }
    let mut indices: Vec<u32> = Vec::with_capacity(tris.len() * 3);
    for [i, j, k] in tris {
        indices.push(u32::try_from(i).map_err(|_| "vertex index overflow".to_string())?);
        indices.push(u32::try_from(j).map_err(|_| "vertex index overflow".to_string())?);
        indices.push(u32::try_from(k).map_err(|_| "vertex index overflow".to_string())?);
    }
    if indices.is_empty() {
        return Err("realized boundary produced zero triangles".to_string());
    }
    Ok((GlbMesh { positions, indices }, report))
}

/// Emits a [`SolidSet`] directly to a GLB file from its realized boundary
/// (Step 3 P0d), returning `(parts, triangles)`.
pub fn write_solid_set_glb(set: &SolidSet, path: &str) -> Result<(usize, usize), String> {
    write_render_glb(set, path, None)
}

/// Emits a [`SolidSet`] directly to an ISO 10303-21 AP214/AP242 STEP file
/// from its [`ResultTable`] carriers, refusing typed on unbuilt or faceted
/// faces.
pub fn write_solid_set_step(
    set: &SolidSet,
    path: &str,
    schema: Option<&str>,
) -> Result<Result<crate::step_export::StepExportReport, String>, truck_epistemics::realize::Refusal>
{
    let schema = match crate::step_export::parse_step_schema(schema) {
        Ok(s) => s,
        Err(msg) => return Ok(Err(msg)),
    };
    crate::step_export::write_solid_set_step(set, path, schema)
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
fn render_normals(mesh: &GlbMesh) -> Result<(GlbMesh, Vec<f32>), String> {
    use truck_meshalgo::prelude::{
        Faces, InnerSpace, NormalFilters, Point3, PolygonMesh, StandardAttributes,
    };
    let positions: Vec<_> = mesh
        .positions
        .chunks_exact(3)
        .map(|p| Point3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])))
        .collect();
    let mut faces = Faces::default();
    for f in mesh.indices.chunks_exact(3) {
        let ids = [f[0] as usize, f[1] as usize, f[2] as usize];
        let [a, b, c] = ids.map(|i| positions[i]);
        if (b - a).cross(c - a).magnitude2() > 0. {
            faces.push(ids);
        }
    }
    if faces.tri_faces().is_empty() {
        return Err("display mesh contains no nondegenerate triangle".into());
    }
    let mut poly = PolygonMesh::new(
        StandardAttributes {
            positions,
            ..Default::default()
        },
        faces,
    );
    poly.add_smooth_normals(45_f64.to_radians(), true);
    let mut keys = std::collections::HashMap::new();
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::with_capacity(mesh.indices.len());
    for v in poly.tri_faces().iter().flatten() {
        let n = poly.normals()[v.nor.ok_or("missing render normal")?];
        let normal = [n.x as f32, n.y as f32, n.z as f32];
        if !normal.iter().all(|x| x.is_finite()) {
            return Err("degenerate render triangle".into());
        }
        let key = (v.pos, normal.map(f32::to_bits));
        let index = match keys.entry(key) {
            std::collections::hash_map::Entry::Occupied(e) => *e.get(),
            std::collections::hash_map::Entry::Vacant(e) => {
                let id =
                    u32::try_from(positions.len() / 3).map_err(|_| "render vertex overflow")?;
                positions.extend_from_slice(&mesh.positions[3 * v.pos..3 * v.pos + 3]);
                normals.extend(normal);
                *e.insert(id)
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
        let mut mesh = if let Some((_, deflection)) = source {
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
                    crate::bd_bridge::triangles_to_glb_mesh(
                        &crate::bd_bridge::place_part_triangles(part, &tris),
                    )
                } else {
                    let (m, rep) = realized_to_glb_mesh_with_tol(member.realized(), tess_tol)?;
                    curved_faces += rep.curved_faces;
                    unrefined_curved_faces += rep.unrefined_curved_faces;
                    interior_points_added += rep.interior_points_added;
                    edge_subdivisions += rep.edge_subdivisions;
                    if rep.max_deviation > max_tess_err {
                        max_tess_err = rep.max_deviation;
                        worst_part = Some(idx);
                        worst_face = rep.worst_face;
                    }
                    m
                }
            } else {
                let (m, rep) = realized_to_glb_mesh_with_tol(member.realized(), tess_tol)?;
                curved_faces += rep.curved_faces;
                unrefined_curved_faces += rep.unrefined_curved_faces;
                interior_points_added += rep.interior_points_added;
                edge_subdivisions += rep.edge_subdivisions;
                if rep.max_deviation > max_tess_err {
                    max_tess_err = rep.max_deviation;
                    worst_part = Some(idx);
                    worst_face = rep.worst_face;
                }
                m
            }
        } else {
            let (m, rep) = realized_to_glb_mesh_with_tol(member.realized(), tess_tol)?;
            curved_faces += rep.curved_faces;
            unrefined_curved_faces += rep.unrefined_curved_faces;
            interior_points_added += rep.interior_points_added;
            edge_subdivisions += rep.edge_subdivisions;
            if rep.max_deviation > max_tess_err {
                max_tess_err = rep.max_deviation;
                worst_part = Some(idx);
                worst_face = rep.worst_face;
            }
            m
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
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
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

    #[test]
    fn exact_available_distinguishes_result_table_from_faceted_fallback() {
        let box_tree: TreeNode = serde_json::from_str(
            r#"{"part": {"solid": {"kind": "box", "length": 2.0, "width": 3.0, "height": 4.0}, "x": 0, "y": 0, "z": 0}}"#,
        )
        .expect("tree");
        let set = crate::realize::realize_tree(&box_tree).expect("box realizes");
        let exact_facts = solid_set_facts(&set);
        assert!(exact_facts.valid);
        assert!(exact_facts.exact_available);
        assert!((exact_facts.volume - 24.0).abs() <= 1.0e-9);
        assert!((exact_facts.area - 52.0).abs() <= 1.0e-9);

        let realized = set.members()[0].realized();
        let boundary = realized.assembled().expect("assembled boundary").clone();
        let assembly_only = Realized::from_assembly(77, boundary, Vec::new());
        assert!(assembly_only.result_table().is_none());
        let fallback_facts = realized_member_facts(&assembly_only);
        assert!(fallback_facts.valid);
        assert!(
            !fallback_facts.exact_available,
            "faceted fallback without ResultTable must set exact_available = false"
        );
        assert!((fallback_facts.volume - 24.0).abs() <= 1.0e-9);

        let empty_realized = Realized::from_witness(88);
        let empty_facts = realized_member_facts(&empty_realized);
        assert!(!empty_facts.valid);
        assert!(!empty_facts.exact_available);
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
