#![deny(clippy::unwrap_used)]

//! GM-1: the read-only geometry-map census of one realization row.
//!
//! Everything here is measurement. [`geometry_map`] re-runs the landed R2-R3
//! producers, reads the production R4 seed/adjacency rules through
//! [`super::nclassify::classify_census`], and reports the enumerated input and
//! hand-off facts as one deterministic JSON document. No production function
//! is modified and no production output is consumed differently: the ledger is
//! written beside the pipeline, never into it.
//!
//! Every field states its formula in the emitted document. A known-answer
//! control for each field family lives in this module's tests (unit box, quad,
//! cylinder-like patch, plane-cut box).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use truck_base::cgmath64::{InnerSpace, Point3, Vector3, Vector4};
use truck_geometry::prelude::{
    BSplineSurface, KnotVec, NurbsSurface, ParametricSurface, SearchNearestParameter,
};

use super::contact::{nary_contact, upgrade_contacts};
use super::float_cover::{
    face_surface, face_trim, gm4_identity_audit, slit_chains, slit_dcel_vertices, Gm4IdentityAudit,
    SlitChainObservation, SlitDcelVertex,
};
use super::float_march::{march_intersection, MarchStop};
use super::float_trace::{trace_operands, TraceArc, TraceOutcome};
use super::nary::{
    CarrierClass, CellSegmentSource, FaceRef, LeafBoundary, LeafFace, LeafSolid, PairOutcome,
    RationalNet, RegularLeaf,
};
use super::nclassify::{
    classify_census, disjoint_enclosures, fragment_components, fragment_graph, leaf_enclosure,
    nary_conflict_census, ClassifierCensus, ConflictSite, EdgeKind, FragmentSeedCensus,
};
use super::nsplit::nary_split;
use super::seed_float::{fragment_inradius, fragment_sample_point, point_in_solid};
use super::select::Fragments;
use crate::face_arrangement::POINT_TOL;

/// The dimensionless boundary band nclassify uses for "the seed is on the
/// boundary" (H-3: dimensionless times the leaf's own extent).
pub(crate) const BOUNDARY_BAND: f64 = 1.0e-9; // H-3

/// The same fixed non-axis ray direction R1/R4 use.
const RAY_DIRECTION: [f64; 3] = [1.0, 0.000_976_562_5, 0.000_244_140_625];

/// The ray/edge determinant floor of the production classifier.
const RAY_DETERMINANT_FLOOR: f64 = 1.0e-12;

/// The bounded root accepted by the exact ray-NURBS Newton cast (FloatDecided).
const RAY_NURBS_RESIDUAL: f64 = 1.0e-8;

/// One map point.
type Point = [f64; 3];

/// The minimal deterministic JSON value used by the map document. It exists
/// so the instrument adds no dependency to the kernel crate; integer digests
/// stay exact (they are rendered from `i128`, never through an `f64`).
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    /// JSON null.
    Null,
    /// JSON boolean.
    Bool(bool),
    /// JSON integer.
    Int(i128),
    /// JSON finite float (`null` for a non-finite value).
    Float(f64),
    /// JSON string.
    String(String),
    /// JSON array.
    Array(Vec<Json>),
    /// JSON object.
    Object(BTreeMap<String, Json>),
}

impl Json {
    fn render(&self, indent: usize, out: &mut String) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
            Json::Int(value) => out.push_str(&value.to_string()),
            Json::Float(value) => out.push_str(&format_float(*value)),
            Json::String(value) => render_string(value, out),
            Json::Array(values) => {
                if values.is_empty() {
                    out.push_str("[]");
                    return;
                }
                out.push_str("[\n");
                for (index, value) in values.iter().enumerate() {
                    pad(indent + 1, out);
                    value.render(indent + 1, out);
                    if index + 1 < values.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                pad(indent, out);
                out.push(']');
            }
            Json::Object(values) => {
                if values.is_empty() {
                    out.push_str("{}");
                    return;
                }
                out.push_str("{\n");
                for (index, (key, value)) in values.iter().enumerate() {
                    pad(indent + 1, out);
                    render_string(key, out);
                    out.push_str(": ");
                    value.render(indent + 1, out);
                    if index + 1 < values.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                pad(indent, out);
                out.push('}');
            }
        }
    }

    /// Renders the value as a deterministic pretty JSON document.
    pub fn render_document(&self) -> String {
        let mut out = String::new();
        self.render(0, &mut out);
        out
    }

    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(map) => map.get(key),
            Json::Null
            | Json::Bool(_)
            | Json::Int(_)
            | Json::Float(_)
            | Json::String(_)
            | Json::Array(_) => None,
        }
    }

    pub(crate) fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Float(value) => Some(*value),
            Json::Int(value) => Some(*value as f64),
            Json::Null | Json::Bool(_) | Json::String(_) | Json::Array(_) | Json::Object(_) => None,
        }
    }

    #[cfg(test)]
    fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(value) => Some(*value),
            Json::Null
            | Json::Int(_)
            | Json::Float(_)
            | Json::String(_)
            | Json::Array(_)
            | Json::Object(_) => None,
        }
    }

    fn as_usize(&self) -> Option<usize> {
        match self {
            Json::Int(value) => Some(*value as usize),
            Json::Null
            | Json::Bool(_)
            | Json::Float(_)
            | Json::String(_)
            | Json::Array(_)
            | Json::Object(_) => None,
        }
    }

    fn as_array(&self) -> Option<&Vec<Json>> {
        match self {
            Json::Array(values) => Some(values),
            Json::Null
            | Json::Bool(_)
            | Json::Int(_)
            | Json::Float(_)
            | Json::String(_)
            | Json::Object(_) => None,
        }
    }
}

static JSON_NULL: Json = Json::Null;

impl std::ops::Index<&str> for Json {
    type Output = Json;

    fn index(&self, key: &str) -> &Json {
        self.get(key).unwrap_or(&JSON_NULL)
    }
}

impl std::ops::Index<usize> for Json {
    type Output = Json;

    fn index(&self, index: usize) -> &Json {
        self.as_array()
            .and_then(|values| values.get(index))
            .unwrap_or(&JSON_NULL)
    }
}

impl From<bool> for Json {
    fn from(value: bool) -> Self {
        Json::Bool(value)
    }
}

impl From<usize> for Json {
    fn from(value: usize) -> Self {
        Json::Int(value as i128)
    }
}

impl From<u32> for Json {
    fn from(value: u32) -> Self {
        Json::Int(value as i128)
    }
}

impl From<u64> for Json {
    fn from(value: u64) -> Self {
        Json::Int(value as i128)
    }
}

impl From<i64> for Json {
    fn from(value: i64) -> Self {
        Json::Int(value as i128)
    }
}

impl From<f64> for Json {
    fn from(value: f64) -> Self {
        if value.is_finite() {
            Json::Float(value)
        } else {
            Json::Null
        }
    }
}

impl From<&str> for Json {
    fn from(value: &str) -> Self {
        Json::String(value.to_string())
    }
}

impl From<String> for Json {
    fn from(value: String) -> Self {
        Json::String(value)
    }
}

impl<T: Into<Json>> From<Option<T>> for Json {
    fn from(value: Option<T>) -> Self {
        value.map_or(Json::Null, Into::into)
    }
}

impl<T: Into<Json>, const N: usize> From<[T; N]> for Json {
    fn from(value: [T; N]) -> Self {
        Json::Array(value.into_iter().map(Into::into).collect())
    }
}

impl<T: Into<Json>> From<Vec<T>> for Json {
    fn from(value: Vec<T>) -> Self {
        Json::Array(value.into_iter().map(Into::into).collect())
    }
}

impl<K: ToString, V: Into<Json>> From<BTreeMap<K, V>> for Json {
    fn from(value: BTreeMap<K, V>) -> Self {
        Json::Object(
            value
                .into_iter()
                .map(|(key, value)| (key.to_string(), value.into()))
                .collect(),
        )
    }
}

fn pad(level: usize, out: &mut String) {
    for _ in 0..level {
        out.push_str("  ");
    }
}

fn format_float(value: f64) -> String {
    let rendered = format!("{value}");
    if rendered.contains('.') || rendered.contains('e') || rendered.contains('E') {
        rendered
    } else {
        format!("{rendered}.0")
    }
}

fn render_string(value: &str, out: &mut String) {
    out.push('"');
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if (control as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", control as u32));
            }
            other => out.push(other),
        }
    }
    out.push('"');
}

/// The local `json!` form: `Json::from` for a value, arrays, or literal-keyed
/// objects. It has the same shape as the serde macro at every call site here.
macro_rules! json_object {
    (@acc $map:ident ;) => {
        $crate::boolean::geomap::Json::Object($map)
    };
    (@acc $map:ident ; $key:literal : { $($inner:tt)* } , $($rest:tt)*) => {{
        $map.insert($key.to_string(), json!({ $($inner)* }));
        json_object!(@acc $map ; $($rest)*)
    }};
    (@acc $map:ident ; $key:literal : { $($inner:tt)* }) => {{
        $map.insert($key.to_string(), json!({ $($inner)* }));
        $crate::boolean::geomap::Json::Object($map)
    }};
    (@acc $map:ident ; $key:literal : [ $($inner:tt)* ] , $($rest:tt)*) => {{
        $map.insert($key.to_string(), json!([ $($inner)* ]));
        json_object!(@acc $map ; $($rest)*)
    }};
    (@acc $map:ident ; $key:literal : [ $($inner:tt)* ]) => {{
        $map.insert($key.to_string(), json!([ $($inner)* ]));
        $crate::boolean::geomap::Json::Object($map)
    }};
    (@acc $map:ident ; $key:literal : $value:expr , $($rest:tt)*) => {{
        $map.insert($key.to_string(), json!($value));
        json_object!(@acc $map ; $($rest)*)
    }};
    (@acc $map:ident ; $key:literal : $value:expr) => {{
        $map.insert($key.to_string(), json!($value));
        $crate::boolean::geomap::Json::Object($map)
    }};
}

macro_rules! json {
    ([$($value:expr),* $(,)?]) => {
        $crate::boolean::geomap::Json::Array(vec![$(json!($value)),*])
    };
    ({ $($body:tt)* }) => {{
        let mut map: std::collections::BTreeMap<String, $crate::boolean::geomap::Json> =
            std::collections::BTreeMap::new();
        json_object!(@acc map ; $($body)*)
    }};
    ($value:expr) => { $crate::boolean::geomap::Json::from($value) };
}

/// The map value type name used by the census section builders.
type Value = Json;

// ---------------------------------------------------------------------------
// Public entry.
// ---------------------------------------------------------------------------

/// Builds the GM-1 geometry map for one already-collected realization row.
///
/// `leaves` are the interned production leaves (the ones R2-R6 consume);
/// `raw_leaves` are the recorded occurrences before interning (T1). The
/// returned document is the map body: the caller adds the row header (base
/// sha, fixture hashes, command, wall) and writes it.
pub fn geometry_map(leaves: &[LeafSolid], raw_leaves: &[LeafSolid]) -> Result<String, String> {
    let tau_in = truck_epistemics::Policy::default_construction().tau_in;

    let contacts = nary_contact(leaves).map_err(|cause| format!("R2 refused: {cause:?}"))?;
    let upgraded = upgrade_contacts(leaves, &contacts);
    let fragments =
        nary_split(leaves, &upgraded).map_err(|cause| format!("R3 refused: {cause:?}"))?;
    let cover = upgraded.cover();
    let trace_state = trace_state(leaves, contacts.pairs());
    let trace = trace_operands(leaves, contacts.pairs(), &trace_state);
    let census = classify_census(&fragments, leaves);

    let mut map: BTreeMap<String, Json> = BTreeMap::new();
    map.insert("packet".to_string(), json!("GM-1"));
    map.insert("tau_in".to_string(), json!(tau_in));
    map.insert("formula".to_string(), formula());
    map.insert("faces".to_string(), faces_section(leaves, tau_in));
    map.insert("edges".to_string(), edges_section(leaves));
    map.insert("leaves".to_string(), leaves_section(leaves));
    map.insert("tree".to_string(), tree_section(raw_leaves, leaves));
    map.insert(
        "pairs".to_string(),
        pairs_section(leaves, &trace, cover.face_incidence(), tau_in),
    );
    map.insert("seeds".to_string(), seeds_section(&trace));
    map.insert(
        "fragments".to_string(),
        fragments_section(&fragments, cover.regular(), &census, leaves),
    );
    map.insert(
        "handoff".to_string(),
        handoff_section(leaves, &fragments, cover.regular(), &census, &trace, tau_in),
    );
    Ok(Json::Object(map).render_document())
}

/// The stated formula of every field family (instrument soundness, I1).
fn formula() -> Value {
    json!({
        "faces.kind": "net when a rational net is carried; spline_netless when a Spline carrier has no net; otherwise triangle/quad/ngon by authored loop length",
        "faces.trim_surface_corner_gap": "for each loop vertex, |S(loop_uv[i]) - V[i]| on the exact converted surface (net loop_uv, or the unit square of a netless quad)",
        "faces.bbox_vs_net_hull": "max over axes of max(0, cap_lo - corner_lo, corner_hi - cap_hi) between the loop-corner hull and the control-net hull",
        "faces.net_periodic_closure_gap": "min over the two parameter directions of the maximum first-to-last control-row distance",
        "faces.orientation": "sign of dot(Su x Sv at uv, Newell outward normal from loop order) at the face centre and each corner",
        "faces.min_jacobian": "min |Su x Sv| over a 5x5 parameter grid on the exact surface",
        "edges.side_gap": "max over 9 samples of |S_left(t) - S_right(t)| with the shared authored edge parameterized linearly in each face's authored loop_uv",
        "edges.orientation_agrees": "the two faces traverse the shared edge in opposite directions and their parameter-vs-outward signs agree",
        "pairs.normal_angle_along_curve": "min over arc samples of atan2(|nL x nR|, nL.nR) in degrees",
        "pairs.curve_to_trim_distance": "min over interior arc samples of the model distance to the nearest sampled authored trim segment on either face (end samples excluded)",
        "pairs.coincidence_candidates": "fraction of a 5x5 uv grid whose point on face A lies within tau_in of face B's exact surface",
        "fragments.area": "sum over loops of the Newell polygon area in model units",
        "fragments.adjacency": "the production R4 adjacency rule; the shared 1-cell class comes from the R2 RegularLeaf CellSegmentSource (Trace or FaceBoundary)",
        "handoff.R4.a": "the pair is two pieces of one split face and either the face reuses a seed across pieces or a piece's chosen seed is outside its own sub-loop",
        "handoff.R4.b": "the shared 1-cell is a traced intersection arc",
        "handoff.R4.c": "the exact ray-NURBS parity (FloatDecided) differs from the fan parity at either seed; exact casts run only for seeds within tau_in of the other leaf's exact surface",
        "handoff.R4.d": "a seed is within the dimensionless BOUNDARY_BAND of the other leaf's fan or within tau_in of its exact surface",
        "handoff.R6.S3": "the model gap between the arc evaluated on face A and on face B at each trace sample; the R3 1-cell ids are read from the fragments on each side",
    })
}

// ---------------------------------------------------------------------------
// R2 state replication (the float-cover upgrade's crossed-face map).
// ---------------------------------------------------------------------------

pub(crate) fn trace_state(
    leaves: &[LeafSolid],
    pairs: &[super::nary::FacePairContact],
) -> Vec<Vec<u8>> {
    let mut state: Vec<Vec<u8>> = leaves
        .iter()
        .map(|leaf| vec![0u8; leaf.boundary().faces().len()])
        .collect();
    for pair in pairs {
        let value = match pair.outcome() {
            PairOutcome::Certified(_) => 1,
            PairOutcome::Unresolved(_) => 2,
            PairOutcome::Refused(_) => 0,
        };
        if value == 0 {
            continue;
        }
        for reference in [pair.left(), pair.right()] {
            if let Some(row) = state.get_mut(reference.leaf()) {
                if let Some(slot) = row.get_mut(reference.face() as usize) {
                    *slot = (*slot).max(value);
                }
            }
        }
    }
    state
}

// ---------------------------------------------------------------------------
// Faces (P1-P8).
// ---------------------------------------------------------------------------

fn faces_section(leaves: &[LeafSolid], tau_in: f64) -> Value {
    let mut kind_histogram: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut corner_gaps: Vec<f64> = Vec::new();
    let mut corner_worst: Vec<Value> = Vec::new();
    let mut bbox_excess: Vec<f64> = Vec::new();
    let mut bbox_worst: Vec<Value> = Vec::new();
    let mut trim_simple_true = 0usize;
    let mut trim_simple_false = 0usize;
    let mut trim_simple_items: Vec<Value> = Vec::new();
    let mut trim_vertex_counts: Vec<f64> = Vec::new();
    let mut trim_vertex_histogram: BTreeMap<usize, usize> = BTreeMap::new();
    let mut closure_gaps: Vec<f64> = Vec::new();
    let mut closure_worst: Vec<Value> = Vec::new();
    let mut orientation_samples = 0usize;
    let mut orientation_agree = 0usize;
    let mut orientation_disagree = 0usize;
    let mut orientation_worst: Vec<Value> = Vec::new();
    let mut jacobians: Vec<f64> = Vec::new();
    let mut jacobian_worst: Vec<Value> = Vec::new();
    let mut collapsed: Vec<Value> = Vec::new();
    let mut netless_nonquad = 0usize;
    let mut faces_total = 0usize;

    let collapsed_scale = leaf_extent(leaves).max(1.0) * 1.0e-12;

    for (leaf_index, leaf) in leaves.iter().enumerate() {
        let boundary = leaf.boundary();
        for (face_index, face) in boundary.faces().iter().enumerate() {
            faces_total += 1;
            let kind = face_kind(face);
            *kind_histogram.entry(kind).or_insert(0) += 1;
            let loop_len = face.loop_().len();
            trim_vertex_counts.push(loop_len as f64);
            *trim_vertex_histogram.entry(loop_len).or_insert(0) += 1;

            if trim_is_simple(boundary.vertices(), face) {
                trim_simple_true += 1;
            } else {
                trim_simple_false += 1;
                if trim_simple_items.len() < 20 {
                    trim_simple_items.push(json!({"leaf": leaf_index, "face": face_index}));
                }
            }

            if let Some([lo, hi]) = boundary.face_bbox(face_index) {
                if let Some(excess) = bbox_net_excess(boundary, face, [lo, hi]) {
                    bbox_excess.push(excess);
                    push_worst(
                        &mut bbox_worst,
                        20,
                        -excess,
                        json!({"leaf": leaf_index, "face": face_index, "excess": excess}),
                    );
                }
            }

            if let Some(net) = face.net() {
                if let Some(gap) = net_periodic_closure_gap(net) {
                    closure_gaps.push(gap);
                    push_worst(
                        &mut closure_worst,
                        20,
                        -gap,
                        json!({"leaf": leaf_index, "face": face_index, "gap": gap}),
                    );
                }
            }

            let reference = FaceRef::new(leaf_index, face_index as u32);
            let uv = face_uv(boundary, face);
            if let Some(uv) = uv.as_ref() {
                if let Ok(surface) = face_surface(leaf, reference) {
                    for (corner, parameter) in uv.iter().enumerate() {
                        if let Some(point) = eval_surface(surface.surface.nurbs(), *parameter) {
                            let vertex = face
                                .loop_()
                                .get(corner)
                                .and_then(|index| boundary.vertices().get(*index))
                                .copied();
                            if let Some(vertex) = vertex {
                                let gap = distance(point, vertex);
                                corner_gaps.push(gap);
                                push_worst(
                                    &mut corner_worst,
                                    20,
                                    -gap,
                                    json!({"leaf": leaf_index, "face": face_index, "corner": corner, "gap": gap}),
                                );
                            }
                        }
                    }

                    let outward = outward_normal(boundary.vertices(), face);
                    if let Some(outward) = outward {
                        let mut parameters: Vec<[f64; 2]> = Vec::with_capacity(uv.len() + 1);
                        parameters.push(mean_uv(uv));
                        parameters.extend(uv.iter().copied());
                        for parameter in parameters {
                            if let Some(normal) = surface_normal(surface.surface.nurbs(), parameter)
                            {
                                orientation_samples += 1;
                                let alignment = normal.dot(outward);
                                if alignment > 0.0 {
                                    orientation_agree += 1;
                                } else {
                                    orientation_disagree += 1;
                                    push_worst(
                                        &mut orientation_worst,
                                        20,
                                        alignment.abs(),
                                        json!({"leaf": leaf_index, "face": face_index, "uv": parameter, "dot": alignment}),
                                    );
                                }
                            }
                        }
                    }

                    let mut minimum = f64::INFINITY;
                    for i in 0..5 {
                        for j in 0..5 {
                            let u = 0.05 + 0.9 * (i as f64) / 4.0;
                            let v = 0.05 + 0.9 * (j as f64) / 4.0;
                            if let Some(normal) = surface_normal(surface.surface.nurbs(), [u, v]) {
                                minimum = minimum.min(normal.magnitude());
                            }
                        }
                    }
                    if minimum.is_finite() {
                        jacobians.push(minimum);
                        push_worst(
                            &mut jacobian_worst,
                            20,
                            minimum,
                            json!({"leaf": leaf_index, "face": face_index, "min_jacobian": minimum}),
                        );
                    }
                } else {
                    netless_nonquad += 1;
                }
            } else if face.net().is_none() && loop_len != 4 {
                netless_nonquad += 1;
            }

            let count = face.loop_().len();
            for slot in 0..count {
                let (Some(&a), Some(&b)) =
                    (face.loop_().get(slot), face.loop_().get((slot + 1) % count))
                else {
                    continue;
                };
                let (Some(pa), Some(pb)) = (boundary.vertices().get(a), boundary.vertices().get(b))
                else {
                    continue;
                };
                let length = distance(*pa, *pb);
                if length <= collapsed_scale {
                    collapsed.push(json!({
                        "leaf": leaf_index,
                        "face": face_index,
                        "slot": slot,
                        "from": a,
                        "to": b,
                        "length": length,
                    }));
                }
            }
        }
    }

    json!({
        "count": faces_total,
        "kind_histogram": kind_histogram,
        "netless_nonquad": netless_nonquad,
        "trim_surface_corner_gap": {
            "samples": corner_gaps.len(),
            "stats": stats(&corner_gaps),
            "worst": corner_worst,
        },
        "bbox_vs_net_hull": {
            "samples": bbox_excess.len(),
            "stats": stats(&bbox_excess),
            "worst": bbox_worst,
        },
        "trim_is_simple": {
            "true": trim_simple_true,
            "false": trim_simple_false,
            "items": trim_simple_items,
        },
        "trim_vertex_count": {
            "stats": stats(&trim_vertex_counts),
            "histogram": trim_vertex_histogram,
        },
        "net_periodic_closure_gap": {
            "samples": closure_gaps.len(),
            "stats": stats(&closure_gaps),
            "worst": closure_worst,
        },
        "orientation": {
            "samples": orientation_samples,
            "agree": orientation_agree,
            "disagree": orientation_disagree,
            "worst": orientation_worst,
        },
        "min_jacobian": {
            "samples": jacobians.len(),
            "stats": stats(&jacobians),
            "worst": jacobian_worst,
        },
        "collapsed_edges": {
            "threshold": collapsed_scale,
            "count": collapsed.len(),
            "items": collapsed,
        },
        "tau_in": tau_in,
    })
}

fn face_kind(face: &LeafFace) -> &'static str {
    if face.net().is_some() {
        "net"
    } else if face
        .carriers()
        .iter()
        .any(|carrier| *carrier == CarrierClass::Spline)
    {
        "spline_netless"
    } else {
        match face.loop_().len() {
            3 => "triangle",
            4 => "quad",
            _ => "ngon",
        }
    }
}

fn face_uv(boundary: &LeafBoundary, face: &LeafFace) -> Option<Vec<[f64; 2]>> {
    if let Some(net) = face.net() {
        return Some(net.loop_uv().to_vec());
    }
    if face.loop_().len() == 4 {
        return Some(vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
    }
    let _ = boundary;
    None
}

fn trim_is_simple(vertices: &[[f64; 3]], face: &LeafFace) -> bool {
    let loop_ = face.loop_();
    let mut seen = BTreeSet::new();
    for &index in loop_ {
        if !seen.insert(index) || index >= vertices.len() {
            return false;
        }
    }
    // The uv polygon must not self-intersect when one is recorded.
    if let Some(uv) = face_uv_raw(face) {
        if polygon_self_intersects(&uv) {
            return false;
        }
    }
    true
}

fn face_uv_raw(face: &LeafFace) -> Option<Vec<[f64; 2]>> {
    if let Some(net) = face.net() {
        return Some(net.loop_uv().to_vec());
    }
    if face.loop_().len() == 4 {
        return Some(vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
    }
    None
}

fn polygon_self_intersects(points: &[[f64; 2]]) -> bool {
    let count = points.len();
    if count < 4 {
        return false;
    }
    for i in 0..count {
        let (Some(&a), Some(&b)) = (points.get(i), points.get((i + 1) % count)) else {
            continue;
        };
        for j in (i + 1)..count {
            if j == i || (j + 1) % count == i || j == (i + 1) % count {
                continue;
            }
            let (Some(&c), Some(&d)) = (points.get(j), points.get((j + 1) % count)) else {
                continue;
            };
            if segments_intersect(a, b, c, d) {
                return true;
            }
        }
    }
    false
}

fn segments_intersect(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let cross = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| {
        (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    };
    let d1 = cross(a, b, c);
    let d2 = cross(a, b, d);
    let d3 = cross(c, d, a);
    let d4 = cross(c, d, b);
    (d1 * d2 < 0.0) && (d3 * d4 < 0.0)
}

fn bbox_net_excess(boundary: &LeafBoundary, face: &LeafFace, _bbox: [[f64; 3]; 2]) -> Option<f64> {
    let net = face.net()?;
    let mut corner_lo = [f64::INFINITY; 3];
    let mut corner_hi = [f64::NEG_INFINITY; 3];
    for &index in face.loop_() {
        let point = boundary.vertices().get(index)?;
        corner_lo = [
            corner_lo[0].min(point[0]),
            corner_lo[1].min(point[1]),
            corner_lo[2].min(point[2]),
        ];
        corner_hi = [
            corner_hi[0].max(point[0]),
            corner_hi[1].max(point[1]),
            corner_hi[2].max(point[2]),
        ];
    }
    let mut net_lo = [f64::INFINITY; 3];
    let mut net_hi = [f64::NEG_INFINITY; 3];
    for point in net.points() {
        net_lo = [
            net_lo[0].min(point[0]),
            net_lo[1].min(point[1]),
            net_lo[2].min(point[2]),
        ];
        net_hi = [
            net_hi[0].max(point[0]),
            net_hi[1].max(point[1]),
            net_hi[2].max(point[2]),
        ];
    }
    let mut excess = 0.0f64;
    for ((&clo, &chi), (&nlo, &nhi)) in corner_lo
        .iter()
        .zip(corner_hi.iter())
        .zip(net_lo.iter().zip(net_hi.iter()))
    {
        excess = excess.max((clo - nlo).max(0.0)).max((nhi - chi).max(0.0));
    }
    Some(excess)
}

fn net_periodic_closure_gap(net: &RationalNet) -> Option<f64> {
    let (degree_u, degree_v) = net.degrees();
    let control_u = net.knots_u().len().checked_sub(degree_u + 1)?;
    let control_v = net.knots_v().len().checked_sub(degree_v + 1)?;
    if control_u < 2 || control_v < 2 {
        return None;
    }
    let points = net.points();
    let at = |i: usize, j: usize| points.get(i + control_u * j).copied();
    let mut max_u = 0.0f64;
    for j in 0..control_v {
        let (Some(first), Some(last)) = (at(0, j), at(control_u - 1, j)) else {
            return None;
        };
        max_u = max_u.max(distance(first, last));
    }
    let mut max_v = 0.0f64;
    for i in 0..control_u {
        let (Some(first), Some(last)) = (at(i, 0), at(i, control_v - 1)) else {
            return None;
        };
        max_v = max_v.max(distance(first, last));
    }
    Some(max_u.min(max_v))
}

fn outward_normal(vertices: &[[f64; 3]], face: &LeafFace) -> Option<Vector3> {
    let points: Vec<Point3> = face
        .loop_()
        .iter()
        .filter_map(|index| vertices.get(*index))
        .map(|point| Point3::new(point[0], point[1], point[2]))
        .collect();
    if points.len() < 3 {
        return None;
    }
    let mut normal = Vector3::new(0.0, 0.0, 0.0);
    for index in 0..points.len() {
        let current = points[index];
        let next = points[(index + 1) % points.len()];
        normal.x += (current.y - next.y) * (current.z + next.z);
        normal.y += (current.z - next.z) * (current.x + next.x);
        normal.z += (current.x - next.x) * (current.y + next.y);
    }
    if normal.magnitude() <= 0.0 {
        None
    } else {
        Some(normal.normalize())
    }
}

fn mean_uv(uv: &[[f64; 2]]) -> [f64; 2] {
    let mut sum = [0.0f64; 2];
    for point in uv {
        sum[0] += point[0];
        sum[1] += point[1];
    }
    let count = uv.len().max(1) as f64;
    [sum[0] / count, sum[1] / count]
}

// ---------------------------------------------------------------------------
// Edges (P1/P7/T2).
// ---------------------------------------------------------------------------

fn edges_section(leaves: &[LeafSolid]) -> Value {
    let mut side_gaps: Vec<f64> = Vec::new();
    let mut side_worst: Vec<Value> = Vec::new();
    let mut raw_side_gaps: Vec<f64> = Vec::new();
    let mut raw_side_worst: Vec<Value> = Vec::new();
    let mut orientation_agrees = 0usize;
    let mut orientation_disagrees = 0usize;
    let mut orientation_items: Vec<Value> = Vec::new();
    let mut shared_total = 0usize;
    let mut skipped = 0usize;
    let mut per_leaf_histogram: BTreeMap<usize, BTreeMap<usize, usize>> = BTreeMap::new();

    for (leaf_index, leaf) in leaves.iter().enumerate() {
        let boundary = leaf.boundary();
        let mut uses: BTreeMap<(usize, usize), Vec<(usize, usize)>> = BTreeMap::new();
        for (face_index, face) in boundary.faces().iter().enumerate() {
            let count = face.loop_().len();
            for slot in 0..count {
                let (Some(&a), Some(&b)) =
                    (face.loop_().get(slot), face.loop_().get((slot + 1) % count))
                else {
                    continue;
                };
                let key = if a <= b { (a, b) } else { (b, a) };
                uses.entry(key).or_default().push((face_index, slot));
            }
        }
        let mut histogram: BTreeMap<usize, usize> = BTreeMap::new();
        for (key, members) in &uses {
            *histogram.entry(members.len()).or_insert(0) += 1;
            if members.len() != 2 {
                continue;
            }
            let (Some(&(face_a, slot_a)), Some(&(face_b, slot_b))) =
                (members.first(), members.get(1))
            else {
                continue;
            };
            shared_total += 1;
            let a_orientation = face_orientation_agree(leaf, face_a);
            let b_orientation = face_orientation_agree(leaf, face_b);
            let direction = edge_direction(boundary.faces(), face_a, slot_a, *key);
            let reverse = edge_direction(boundary.faces(), face_b, slot_b, *key);
            let opposite = matches!((direction, reverse), (Some(a), Some(b)) if a != b);
            let agrees = match (a_orientation, b_orientation) {
                (Some(a), Some(b)) => a == b && opposite,
                _ => false,
            };
            if agrees {
                orientation_agrees += 1;
            } else {
                orientation_disagrees += 1;
                if orientation_items.len() < 20 {
                    orientation_items.push(json!({
                        "leaf": leaf_index,
                        "edge": [key.0, key.1],
                        "faces": [face_a, face_b],
                        "opposite": opposite,
                        "face_signs": [a_orientation, b_orientation],
                    }));
                }
            }
            match edge_side_gap(leaf, face_a, face_b, *key, true) {
                Some(gap) => {
                    side_gaps.push(gap);
                    push_worst(
                        &mut side_worst,
                        20,
                        -gap,
                        json!({"leaf": leaf_index, "edge": [key.0, key.1], "faces": [face_a, face_b], "gap": gap}),
                    );
                }
                None => skipped += 1,
            }
            if let Some(gap) = edge_side_gap(leaf, face_a, face_b, *key, false) {
                raw_side_gaps.push(gap);
                push_worst(
                    &mut raw_side_worst,
                    20,
                    -gap,
                    json!({"leaf": leaf_index, "edge": [key.0, key.1], "faces": [face_a, face_b], "gap": gap}),
                );
            }
        }
        per_leaf_histogram.insert(leaf_index, histogram);
    }

    json!({
        "shared": shared_total,
        "side_gap": {
            "samples": side_gaps.len(),
            "skipped": skipped,
            "stats": stats(&side_gaps),
            "worst": side_worst,
        },
        "raw_side_gap": {
            "samples": raw_side_gaps.len(),
            "stats": stats(&raw_side_gaps),
            "worst": raw_side_worst,
        },
        "orientation_agrees": {
            "true": orientation_agrees,
            "false": orientation_disagrees,
            "items": orientation_items,
        },
        "edge_use_histogram": per_leaf_histogram,
    })
}

fn edge_direction(
    faces: &[LeafFace],
    face_index: usize,
    slot: usize,
    _key: (usize, usize),
) -> Option<bool> {
    let face = faces.get(face_index)?;
    let count = face.loop_().len();
    let a = *face.loop_().get(slot)?;
    let b = *face.loop_().get((slot + 1) % count)?;
    Some(a <= b)
}

fn face_orientation_agree(leaf: &LeafSolid, face_index: usize) -> Option<bool> {
    let boundary = leaf.boundary();
    let face = boundary.faces().get(face_index)?;
    let reference = FaceRef::new(0, face_index as u32);
    let surface = face_surface(leaf, reference).ok()?;
    let uv = face_uv_raw(face)?;
    let outward = outward_normal(boundary.vertices(), face)?;
    let normal = surface_normal(surface.surface.nurbs(), mean_uv(&uv))?;
    Some(normal.dot(outward) > 0.0)
}

fn edge_side_gap(
    leaf: &LeafSolid,
    face_a: usize,
    face_b: usize,
    key: (usize, usize),
    corrected: bool,
) -> Option<f64> {
    let boundary = leaf.boundary();
    let surface_a = face_surface(leaf, FaceRef::new(0, face_a as u32)).ok()?;
    let surface_b = face_surface(leaf, FaceRef::new(0, face_b as u32)).ok()?;
    let uv_a = face_uv_for(leaf, face_a, corrected)?;
    let uv_b = face_uv_for(leaf, face_b, corrected)?;
    let edge_a = edge_uv_with(boundary.faces().get(face_a)?, &uv_a, key)?;
    let edge_b = edge_uv_with(boundary.faces().get(face_b)?, &uv_b, key)?;
    let mut maximum = 0.0f64;
    for sample in 0..=8 {
        let t = sample as f64 / 8.0;
        let a = lerp_uv(edge_a, t);
        let b = lerp_uv(edge_b, t);
        let (Some(pa), Some(pb)) = (
            eval_surface(surface_a.surface.nurbs(), a),
            eval_surface(surface_b.surface.nurbs(), b),
        ) else {
            return None;
        };
        maximum = maximum.max(distance(pa, pb));
    }
    Some(maximum)
}

fn face_uv_for(leaf: &LeafSolid, face_index: usize, corrected: bool) -> Option<Vec<[f64; 2]>> {
    if corrected {
        face_uv_corrected(leaf, face_index)
    } else {
        face_uv_raw(leaf.boundary().faces().get(face_index)?)
    }
}

/// The loop-ordered parameters with each loop vertex matched to the nearest
/// recorded `loop_uv` candidate on the exact surface. A net whose `loop_uv` is
/// transposed relative to the loop stores the same corner parameters in a
/// different order; this recovers the surface's own convention without moving
/// the domain. The raw transposition itself is measured by
/// `faces.trim_surface_corner_gap`.
fn face_uv_corrected(leaf: &LeafSolid, face_index: usize) -> Option<Vec<[f64; 2]>> {
    let boundary = leaf.boundary();
    let face = boundary.faces().get(face_index)?;
    let Some(net) = face.net() else {
        return face_uv_raw(face);
    };
    let surface = face_surface(leaf, FaceRef::new(0, face_index as u32))
        .ok()?
        .surface;
    let candidates = net.loop_uv();
    if candidates.len() != face.loop_().len() {
        return None;
    }
    let mut used = vec![false; candidates.len()];
    let mut out = Vec::with_capacity(face.loop_().len());
    for &vertex_index in face.loop_() {
        let vertex = boundary.vertices().get(vertex_index)?;
        let mut best: Option<(f64, usize, [f64; 2])> = None;
        for (index, uv) in candidates.iter().enumerate() {
            if used.get(index).copied().unwrap_or(true) {
                continue;
            }
            let Some(point) = eval_surface(surface.nurbs(), *uv) else {
                continue;
            };
            let gap = distance(point, *vertex);
            if best.is_none_or(|(current, _, _)| gap < current) {
                best = Some((gap, index, *uv));
            }
        }
        let (_, index, uv) = best?;
        if let Some(slot) = used.get_mut(index) {
            *slot = true;
        }
        out.push(uv);
    }
    Some(out)
}

fn edge_uv_with(
    face: &LeafFace,
    uv: &[[f64; 2]],
    key: (usize, usize),
) -> Option<([f64; 2], [f64; 2])> {
    let count = face.loop_().len();
    if uv.len() != count {
        return None;
    }
    for slot in 0..count {
        let a = *face.loop_().get(slot)?;
        let b = *face.loop_().get((slot + 1) % count)?;
        if (a == key.0 && b == key.1) || (a == key.1 && b == key.0) {
            let from = *uv.get(slot)?;
            let to = *uv.get((slot + 1) % count)?;
            return if a == key.0 {
                Some((from, to))
            } else {
                Some((to, from))
            };
        }
    }
    None
}

fn lerp_uv(pair: ([f64; 2], [f64; 2]), t: f64) -> [f64; 2] {
    [
        pair.0[0] + t * (pair.1[0] - pair.0[0]),
        pair.0[1] + t * (pair.1[1] - pair.0[1]),
    ]
}

// ---------------------------------------------------------------------------
// Leaves (T2).
// ---------------------------------------------------------------------------

fn leaves_section(leaves: &[LeafSolid]) -> Value {
    let mut rows = Vec::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        let boundary = leaf.boundary();
        let mut uses: BTreeMap<(usize, usize), (usize, usize)> = BTreeMap::new();
        for face in boundary.faces() {
            let count = face.loop_().len();
            for slot in 0..count {
                let (Some(&a), Some(&b)) =
                    (face.loop_().get(slot), face.loop_().get((slot + 1) % count))
                else {
                    continue;
                };
                let key = if a <= b { (a, b) } else { (b, a) };
                let entry = uses.entry(key).or_insert((0, 0));
                entry.0 += 1;
                if a <= b {
                    entry.1 += 1;
                }
            }
        }
        let closed = uses
            .values()
            .all(|&(count, forward)| count == 2 && forward == 1);
        let mut histogram: BTreeMap<usize, usize> = BTreeMap::new();
        for (_, &(count, _)) in &uses {
            *histogram.entry(count).or_insert(0) += 1;
        }
        let vertices = boundary.vertices().len();
        let edges = uses.len();
        let faces = boundary.faces().len();
        rows.push(json!({
            "leaf": leaf_index,
            "witness": leaf.witness(),
            "closed": closed,
            "euler_characteristic": vertices as i64 - edges as i64 + faces as i64,
            "faces": faces,
            "edges": edges,
            "vertices": vertices,
            "edge_use_histogram": histogram,
        }));
    }
    json!(rows)
}

// ---------------------------------------------------------------------------
// Tree (T1).
// ---------------------------------------------------------------------------

fn tree_section(raw_leaves: &[LeafSolid], interned: &[LeafSolid]) -> Value {
    let mut counts: BTreeMap<u64, usize> = BTreeMap::new();
    for leaf in raw_leaves {
        *counts.entry(leaf.witness()).or_insert(0) += 1;
    }
    let duplicates: Vec<Value> = counts
        .iter()
        .filter(|(_, count)| **count > 1)
        .map(|(witness, count)| json!({"witness": *witness, "occurrences": *count}))
        .collect();
    let mut interned_counts: BTreeMap<u64, usize> = BTreeMap::new();
    for leaf in interned {
        *interned_counts.entry(leaf.witness()).or_insert(0) += 1;
    }
    let interned_duplicates = interned_counts.values().filter(|count| **count > 1).count();
    let duplicate_count = duplicates.len();
    json!({
        "raw_leaf_count": raw_leaves.len(),
        "interned_leaf_count": interned.len(),
        "duplicate_leaf_digests": duplicates,
        "duplicate_count": duplicate_count,
        "interned_duplicate_count": interned_duplicates,
    })
}

// ---------------------------------------------------------------------------
// Pairs (C1-C3).
// ---------------------------------------------------------------------------

fn pairs_section(
    leaves: &[LeafSolid],
    trace: &TraceOutcome,
    incidence: &[super::nary::FaceIncidencePair],
    tau_in: f64,
) -> Value {
    let mut angle_minima: Vec<f64> = Vec::new();
    let mut angle_worst: Vec<Value> = Vec::new();
    let mut angle_skipped = 0usize;
    let mut trim_minima: Vec<f64> = Vec::new();
    let mut trim_worst: Vec<Value> = Vec::new();
    let mut trim_skipped = 0usize;
    let mut per_arc: Vec<Value> = Vec::with_capacity(trace.arcs.len());

    for (arc_index, arc) in trace.arcs.iter().enumerate() {
        let mut row_angle = None;
        let mut row_trim = None;
        match arc_normal_min(leaves, arc) {
            Some((angle, at)) => {
                angle_minima.push(angle);
                row_angle = Some(angle);
                push_worst(
                    &mut angle_worst,
                    20,
                    angle,
                    json!({"arc": arc_index, "left": [arc.pair.0.0, arc.pair.0.1], "right": [arc.pair.1.0, arc.pair.1.1], "min_degrees": angle, "sample": at}),
                );
            }
            None => angle_skipped += 1,
        }
        match arc_trim_min(leaves, arc) {
            Some(distance) => {
                trim_minima.push(distance);
                row_trim = Some(distance);
                push_worst(
                    &mut trim_worst,
                    20,
                    distance,
                    json!({"arc": arc_index, "left": [arc.pair.0.0, arc.pair.0.1], "right": [arc.pair.1.0, arc.pair.1.1], "min_distance": distance}),
                );
            }
            None => trim_skipped += 1,
        }
        per_arc.push(json!({
            "arc": arc_index,
            "left": [arc.pair.0.0, arc.pair.0.1],
            "right": [arc.pair.1.0, arc.pair.1.1],
            "min_normal_degrees": row_angle,
            "min_trim_distance": row_trim,
        }));
    }
    let below = |limit: f64| angle_minima.iter().filter(|angle| **angle < limit).count();
    let trim_below = trim_minima
        .iter()
        .filter(|distance| **distance < tau_in)
        .count();
    let coincidence = coincidence_candidates(leaves, incidence, tau_in);

    json!({
        "arcs": trace.arcs.len(),
        "normal_angle_along_curve": {
            "samples": angle_minima.len(),
            "skipped": angle_skipped,
            "stats": stats(&angle_minima),
            "below_1_degree": below(1.0),
            "below_5_degrees": below(5.0),
            "below_15_degrees": below(15.0),
            "worst": angle_worst,
            "per_arc": per_arc,
        },
        "curve_to_trim_distance": {
            "samples": trim_minima.len(),
            "skipped": trim_skipped,
            "below_tau_in": trim_below,
            "stats": stats(&trim_minima),
            "worst": trim_worst,
        },
        "coincidence_candidates": coincidence,
        "tau_in": tau_in,
    })
}

fn arc_normal_min(leaves: &[LeafSolid], arc: &TraceArc) -> Option<(f64, usize)> {
    let left = surface_of(leaves, arc.pair.0)?;
    let right = surface_of(leaves, arc.pair.1)?;
    let count = arc.left_points.len().min(arc.right_points.len());
    let mut minimum = f64::INFINITY;
    let mut at = 0usize;
    for index in 0..count {
        let (Some(left_uv), Some(right_uv)) = (
            arc.left_points.get(index).copied(),
            arc.right_points.get(index).copied(),
        ) else {
            continue;
        };
        let (Some(left_normal), Some(right_normal)) = (
            surface_normal(&left, left_uv),
            surface_normal(&right, right_uv),
        ) else {
            continue;
        };
        let cross = left_normal.cross(right_normal).magnitude();
        let dot = left_normal.dot(right_normal);
        let angle = cross.atan2(dot).to_degrees();
        if angle < minimum {
            minimum = angle;
            at = index;
        }
    }
    minimum.is_finite().then_some((minimum, at))
}

fn arc_trim_min(leaves: &[LeafSolid], arc: &TraceArc) -> Option<f64> {
    let (left_key, right_key) = (arc.pair.0, arc.pair.1);
    let left = surface_of(leaves, left_key)?;
    let right = surface_of(leaves, right_key)?;
    let left_trim = face_trim(
        leaves.get(left_key.0)?,
        FaceRef::new(left_key.0, left_key.1),
    );
    let right_trim = face_trim(
        leaves.get(right_key.0)?,
        FaceRef::new(right_key.0, right_key.1),
    );
    let (Some(left_trim), Some(right_trim)) = (left_trim, right_trim) else {
        return None;
    };
    let mut minimum = f64::INFINITY;
    let interior = |points: &[[f64; 2]]| -> Vec<[f64; 2]> {
        if points.len() <= 2 {
            Vec::new()
        } else {
            points.get(1..points.len() - 1).unwrap_or(&[]).to_vec()
        }
    };
    for uv in interior(&arc.left_points) {
        if let Some(gap) = trim_distance(&left, &left_trim.polygon, uv) {
            minimum = minimum.min(gap);
        }
    }
    for uv in interior(&arc.right_points) {
        if let Some(gap) = trim_distance(&right, &right_trim.polygon, uv) {
            minimum = minimum.min(gap);
        }
    }
    minimum.is_finite().then_some(minimum)
}

fn trim_distance(
    surface: &NurbsSurface<Vector4>,
    polygon: &[[f64; 2]],
    uv: [f64; 2],
) -> Option<f64> {
    let point = eval_surface(surface, uv)?;
    let mut minimum = f64::INFINITY;
    let count = polygon.len();
    for index in 0..count {
        let (Some(&from), Some(&to)) = (polygon.get(index), polygon.get((index + 1) % count))
        else {
            continue;
        };
        for sample in 0..=16 {
            let t = sample as f64 / 16.0;
            let candidate = [
                from[0] + t * (to[0] - from[0]),
                from[1] + t * (to[1] - from[1]),
            ];
            if let Some(candidate_point) = eval_surface(surface, candidate) {
                minimum = minimum.min(distance(point, candidate_point));
            }
        }
    }
    minimum.is_finite().then_some(minimum)
}

fn coincidence_candidates(
    leaves: &[LeafSolid],
    incidence: &[super::nary::FaceIncidencePair],
    tau_in: f64,
) -> Vec<Value> {
    let mut out = Vec::new();
    for pair in incidence {
        let Some(left) = surface_of(leaves, (pair.left().leaf(), pair.left().face())) else {
            continue;
        };
        let Some(right) = surface_of(leaves, (pair.right().leaf(), pair.right().face())) else {
            continue;
        };
        let left_leaf = leaves.get(pair.left().leaf());
        let right_leaf = leaves.get(pair.right().leaf());
        let (Some(left_leaf), Some(right_leaf)) = (left_leaf, right_leaf) else {
            continue;
        };
        let (Some(left_box), Some(right_box)) = (
            left_leaf.boundary().face_bbox(pair.left().face() as usize),
            right_leaf
                .boundary()
                .face_bbox(pair.right().face() as usize),
        ) else {
            continue;
        };
        if !boxes_overlap(left_box, right_box, tau_in) {
            continue;
        }
        let mut below = 0usize;
        let mut samples = 0usize;
        let mut minimum = f64::INFINITY;
        for i in 0..5 {
            for j in 0..5 {
                let uv = [0.1 + 0.8 * (i as f64) / 4.0, 0.1 + 0.8 * (j as f64) / 4.0];
                let Some(point) = eval_surface(&left, uv) else {
                    continue;
                };
                let nearest = right.search_nearest_parameter(
                    Point3::new(point[0], point[1], point[2]),
                    None,
                    20,
                );
                let Some((u, v)) = nearest else {
                    continue;
                };
                let Some(other) = eval_surface(&right, [u, v]) else {
                    continue;
                };
                let gap = distance(point, other);
                samples += 1;
                minimum = minimum.min(gap);
                if gap < tau_in {
                    below += 1;
                }
            }
        }
        if samples > 0 && below >= 2 {
            out.push(json!({
                "left": [pair.left().leaf(), pair.left().face()],
                "right": [pair.right().leaf(), pair.right().face()],
                "samples": samples,
                "below_tau_in": below,
                "positive_area": below >= 2,
                "area_fraction": (below as f64) / (samples as f64),
                "min_distance": minimum,
            }));
        }
    }
    out
}

fn boxes_overlap(left: [[f64; 3]; 2], right: [[f64; 3]; 2], pad: f64) -> bool {
    left[0]
        .iter()
        .zip(left[1].iter())
        .zip(right[0].iter().zip(right[1].iter()))
        .all(|((&l0, &l1), (&r0, &r1))| l0 - pad <= r1 + pad && r0 - pad <= l1 + pad)
}

// ---------------------------------------------------------------------------
// Seeds (C4/C5) copied from G-2D's trace report.
// ---------------------------------------------------------------------------

fn seeds_section(trace: &TraceOutcome) -> Value {
    json!({
        "seeds": trace.report.seeds,
        "degree_histogram": trace.report.degree_hist.clone(),
        "degree_items": trace.report.degree_items.clone(),
        "broadphase_misses": trace.report.broadphase_misses,
        "edge_side_gap_max": trace.report.edge_side_gap_max,
        "seeds_on_non_crossed": trace.report.seeds_on_non_crossed,
        "pairs_tested": trace.report.pairs_tested,
        "loop_free_pass": trace.report.loop_free_pass,
        "loop_free_fail": trace.report.loop_free_fail,
        "interior_seeds": trace.report.interior_seeds,
        "closed_curves": trace.report.closed_curves,
        "open_curves": trace.report.open_curves,
        "unmatched_exit": trace.report.unmatched_exit,
        "trace_max_eta": trace.report.max_eta,
        "trace_singular": trace.report.singular,
        "trace_arcs": trace.report.arcs,
        "edge_samples": trace.report.edge_samples,
        "loop_free_grid": trace.report.loop_free_grid,
        "unmatched_items": trace.report.unmatched_items.clone(),
        "singular_items": trace.report.singular_items.clone(),
    })
}

// ---------------------------------------------------------------------------
// Fragments (grade, area, split pieces, adjacency class).
// ---------------------------------------------------------------------------

fn fragments_section(
    fragments: &Fragments,
    regular: &[RegularLeaf],
    census: &ClassifierCensus,
    _leaves: &[LeafSolid],
) -> Value {
    let mut grade_certified = 0usize;
    let mut grade_snapped = 0usize;
    let mut grade_float = 0usize;
    let mut areas: Vec<f64> = Vec::new();
    let mut pieces: BTreeMap<(usize, u32), usize> = BTreeMap::new();
    let mut area_worst: Vec<Value> = Vec::new();

    for (index, fragment) in fragments.fragments().iter().enumerate() {
        match fragment.grade() {
            truck_epistemics::P2Grade::Certified => grade_certified += 1,
            truck_epistemics::P2Grade::Snapped { .. } => grade_snapped += 1,
            truck_epistemics::P2Grade::FloatDecided => grade_float += 1,
        }
        if let Some(geometry) = fragment.geometry() {
            *pieces
                .entry((geometry.provenance().leaf(), geometry.provenance().face()))
                .or_insert(0) += 1;
            let area = fragment_area(geometry.vertices(), geometry.loops());
            areas.push(area);
            push_worst(
                &mut area_worst,
                20,
                -area,
                json!({"fragment": index, "leaf": geometry.provenance().leaf(), "face": geometry.provenance().face(), "area": area}),
            );
        }
    }
    let mut pieces_histogram: BTreeMap<usize, usize> = BTreeMap::new();
    for &count in pieces.values() {
        *pieces_histogram.entry(count).or_insert(0) += 1;
    }

    let sources = segment_sources(regular, fragments);
    let mut original = 0usize;
    let mut arc = 0usize;
    let mut unknown = 0usize;
    let mut class_items: Vec<Value> = Vec::new();
    for pair in &census.pairs {
        let left = sources.get(pair.left).and_then(|map| map.get(&pair.shared));
        let right = sources
            .get(pair.right)
            .and_then(|map| map.get(&pair.shared));
        let class = match (left, right) {
            (Some(CellSegmentSource::Trace), _) | (_, Some(CellSegmentSource::Trace)) => {
                arc += 1;
                "intersection_arc"
            }
            (Some(CellSegmentSource::FaceBoundary), Some(CellSegmentSource::FaceBoundary)) => {
                original += 1;
                "original_edge"
            }
            _ => {
                unknown += 1;
                "unknown"
            }
        };
        if class != "original_edge" && class_items.len() < 40 {
            class_items.push(json!({
                "pair": [pair.left, pair.right],
                "shared": [pair.shared.0, pair.shared.1],
                "class": class,
                "disagrees": pair.disagrees,
            }));
        }
    }

    json!({
        "count": fragments.len(),
        "grade": {
            "certified": grade_certified,
            "snapped": grade_snapped,
            "float_decided": grade_float,
        },
        "area": {
            "samples": areas.len(),
            "stats": stats(&areas),
            "worst": area_worst,
        },
        "pieces_per_split_face": pieces_histogram,
        "split_faces": pieces.iter().filter(|(_, count)| **count > 1).count(),
        "adjacency": {
            "pairs": census.pairs.len(),
            "original_edge": original,
            "intersection_arc": arc,
            "unknown": unknown,
            "items": class_items,
        },
    })
}

type SegmentSourceMap = BTreeMap<(u64, u64), CellSegmentSource>;

fn segment_sources(regular: &[RegularLeaf], fragments: &Fragments) -> Vec<SegmentSourceMap> {
    let mut out = Vec::with_capacity(fragments.len());
    for (index, _) in fragments.fragments().iter().enumerate() {
        let mut map = BTreeMap::new();
        if let Some(cell) = regular.get(index) {
            for segment in cell.segments() {
                let (lo, hi) = if segment.from() <= segment.to() {
                    (segment.from(), segment.to())
                } else {
                    (segment.to(), segment.from())
                };
                map.insert((lo, hi), segment.source());
            }
        }
        out.push(map);
    }
    out
}

fn fragment_area(vertices: &[[f64; 3]], loops: &[Vec<usize>]) -> f64 {
    let mut total = 0.0f64;
    for loop_ in loops {
        let mut normal = Vector3::new(0.0, 0.0, 0.0);
        let count = loop_.len();
        for index in 0..count {
            let (Some(&ia), Some(&ib)) = (loop_.get(index), loop_.get((index + 1) % count)) else {
                continue;
            };
            let (Some(a), Some(b)) = (vertices.get(ia), vertices.get(ib)) else {
                continue;
            };
            normal.x += a[1] * b[2] - a[2] * b[1];
            normal.y += a[2] * b[0] - a[0] * b[2];
            normal.z += a[0] * b[1] - a[1] * b[0];
        }
        total += 0.5 * normal.magnitude();
    }
    total
}

// ---------------------------------------------------------------------------
// Hand-off: R4 census and R6/S3 prediction.
// ---------------------------------------------------------------------------

fn handoff_section(
    leaves: &[LeafSolid],
    fragments: &Fragments,
    regular: &[RegularLeaf],
    census: &ClassifierCensus,
    trace: &TraceOutcome,
    tau_in: f64,
) -> Value {
    let r4 = r4_section(leaves, fragments, regular, census, tau_in);
    let r6 = r6_section(leaves, fragments, regular, census, trace);
    json!({"R4": r4, "R6": r6})
}

fn r4_section(
    leaves: &[LeafSolid],
    fragments: &Fragments,
    regular: &[RegularLeaf],
    census: &ClassifierCensus,
    tau_in: f64,
) -> Value {
    let mut side_histogram: BTreeMap<String, usize> = BTreeMap::new();
    let mut uncertified: Vec<Value> = Vec::new();
    for row in &census.fragments {
        let key = match (row.minus.as_ref(), row.plus.as_ref()) {
            (Some(minus), Some(plus)) => format!(
                "m={:?}/p={:?}",
                bits(minus, leaves.len()),
                bits(plus, leaves.len())
            ),
            _ => "uncertified".to_string(),
        };
        *side_histogram.entry(key).or_insert(0) += 1;
        if !row.certified && uncertified.len() < 40 {
            uncertified.push(json!({
                "fragment": row.fragment,
                "leaf": row.owner,
                "face": row.face,
                "candidates": row.candidates.len(),
            }));
        }
    }

    let mut fragment_sides: Vec<Value> = Vec::with_capacity(census.fragments.len());
    for row in &census.fragments {
        fragment_sides.push(json!({
            "fragment": row.fragment,
            "leaf": row.owner,
            "face": row.face,
            "certified": row.certified,
            "minus": row.minus.as_ref().map(|value| bits(value, leaves.len())),
            "plus": row.plus.as_ref().map(|value| bits(value, leaves.len())),
        }));
    }

    let pieces = fragment_pieces(fragments);
    let mut split_faces: Vec<Value> = Vec::new();
    let mut split_faces_with_reused_seed = 0usize;
    let mut split_faces_with_outside_seed = 0usize;
    let mut split_face_count = 0usize;
    for (&(leaf, face), indices) in &pieces {
        if indices.len() < 2 {
            continue;
        }
        let mut seeds: BTreeSet<[u64; 3]> = BTreeSet::new();
        let mut outside = 0usize;
        for &index in indices {
            if let Some(row) = census.fragments.get(index) {
                if let Some(seed) = row.seed {
                    seeds.insert(seed_bits(seed));
                    let geometry = fragments
                        .get(index)
                        .and_then(|fragment| fragment.geometry());
                    if let Some(geometry) = geometry {
                        if !point_in_fragment(seed, geometry.vertices(), geometry.loops()) {
                            outside += 1;
                        }
                    }
                }
            }
        }
        split_face_count += 1;
        if seeds.len() < indices.len() {
            split_faces_with_reused_seed += 1;
        }
        if outside > 0 {
            split_faces_with_outside_seed += 1;
        }
        split_faces.push(json!({
            "leaf": leaf,
            "face": face,
            "pieces": indices.len(),
            "distinct_seeds": seeds.len(),
            "seeds_outside_own_loop": outside,
        }));
    }

    let sources = segment_sources(regular, fragments);
    let extents: Vec<f64> = leaves
        .iter()
        .map(|leaf| leaf_extent(std::slice::from_ref(leaf)))
        .collect();
    let extent_of = |owner: usize| extents.get(owner).copied().unwrap_or(1.0).max(1.0);

    // R4-c over every chosen seed: only seeds within tau_in of the other leaf's
    // exact surface get an exact ray-NURBS cast (the stated band).
    let mut near_seeds = 0usize;
    let mut near_seeds_band = 0usize;
    let mut seed_parity_examined = 0usize;
    let mut seed_parity_differs = 0usize;
    let mut seed_parity_items: Vec<Value> = Vec::new();
    let mut seed_distances: Vec<Value> = Vec::with_capacity(census.fragments.len());
    let mut distance_values: Vec<f64> = Vec::new();
    let measure_radius = 10.0 * tau_in;
    for row in &census.fragments {
        let (Some(seed), Some(other)) = (row.seed, leaves.get(if row.owner == 0 { 1 } else { 0 }))
        else {
            continue;
        };
        let band = BOUNDARY_BAND * extent_of(row.owner ^ 1);
        let fan_distance = fan_distance_within(seed, other, measure_radius);
        let exact_distance = surface_distance_within(seed, other, measure_radius);
        if fan_distance.is_some_and(|gap| gap <= band) {
            near_seeds_band += 1;
        }
        if let Some(distance) = exact_distance {
            distance_values.push(distance);
        }
        let near = exact_distance.is_some_and(|gap| gap <= tau_in);
        let mut fan_parity = None;
        let mut exact_parity_value = None;
        if near {
            near_seeds += 1;
            fan_parity = Some(fan_parity_point(seed, other));
            exact_parity_value = exact_parity(seed, other, band);
            if let (Some(fan), Some(exact)) = (fan_parity, exact_parity_value) {
                seed_parity_examined += 1;
                if exact != fan {
                    seed_parity_differs += 1;
                }
            }
        }
        seed_distances.push(json!({
            "fragment": row.fragment,
            "leaf": row.owner,
            "face": row.face,
            "seed": seed,
            "distance_to_other_surface": exact_distance,
            "distance_to_other_fan": fan_distance,
            "fan_parity": fan_parity,
            "exact_parity": exact_parity_value,
        }));
        if near && seed_parity_items.len() < 40 {
            seed_parity_items.push(json!({
                "fragment": row.fragment,
                "leaf": row.owner,
                "face": row.face,
                "seed": seed,
                "distance_to_other_surface": exact_distance,
                "fan_parity": fan_parity,
                "exact_parity": exact_parity_value,
            }));
        }
    }

    let mut disagreeing: Vec<Value> = Vec::new();
    let mut disagreement_count = 0usize;
    let mut r4_a = 0usize;
    let mut r4_b = 0usize;
    let mut r4_c = 0usize;
    let mut r4_d = 0usize;
    let mut r4_e = 0usize;
    let mut parity_examined = 0usize;
    let mut parity_differ_count = 0usize;
    let mut disagreements_original = 0usize;
    let mut disagreements_arc = 0usize;
    let mut disagreements_unknown = 0usize;
    let mut distinct_pairs: BTreeSet<(usize, usize)> = BTreeSet::new();
    for pair in &census.pairs {
        if !pair.disagrees {
            continue;
        }
        disagreement_count += 1;
        let (Some(left_row), Some(right_row)) = (
            census.fragments.get(pair.left),
            census.fragments.get(pair.right),
        ) else {
            continue;
        };
        let left_source = sources
            .get(pair.left)
            .and_then(|map| map.get(&pair.shared))
            .copied();
        let right_source = sources
            .get(pair.right)
            .and_then(|map| map.get(&pair.shared))
            .copied();
        let shared_class = if matches!(left_source, Some(CellSegmentSource::Trace))
            || matches!(right_source, Some(CellSegmentSource::Trace))
        {
            disagreements_arc += 1;
            "intersection_arc"
        } else if matches!(left_source, Some(CellSegmentSource::FaceBoundary))
            || matches!(right_source, Some(CellSegmentSource::FaceBoundary))
        {
            disagreements_original += 1;
            "original_edge"
        } else {
            disagreements_unknown += 1;
            "unknown"
        };
        distinct_pairs.insert((pair.left.min(pair.right), pair.left.max(pair.right)));

        let same_face = left_row.owner == right_row.owner && left_row.face == right_row.face;
        let pieces_on_face = pieces
            .get(&(left_row.owner, left_row.face))
            .map_or(0, Vec::len);
        let distinct_seeds_on_face = pieces
            .get(&(left_row.owner, left_row.face))
            .map(|indices| {
                let mut seeds = BTreeSet::new();
                for &index in indices {
                    if let Some(seed) = census.fragments.get(index).and_then(|row| row.seed) {
                        seeds.insert(seed_bits(seed));
                    }
                }
                seeds.len()
            })
            .unwrap_or(0);
        let left_inside = seed_inside_fragment(&fragments, &census.fragments, pair.left);
        let right_inside = seed_inside_fragment(&fragments, &census.fragments, pair.right);

        let other_leaf = if left_row.owner == 0 { 1 } else { 0 };
        let other = leaves.get(other_leaf);
        let (left_fan, left_exact) = seed_other_distance(left_row.seed, other);
        let (right_fan, right_exact) = seed_other_distance(right_row.seed, other);
        let left_near = left_exact.is_some_and(|gap| gap <= tau_in)
            || left_fan.is_some_and(|gap| gap <= BOUNDARY_BAND * extent_of(other_leaf));
        let right_near = right_exact.is_some_and(|gap| gap <= tau_in)
            || right_fan.is_some_and(|gap| gap <= BOUNDARY_BAND * extent_of(other_leaf));

        let mut exact_casts = BTreeMap::new();
        let mut pair_parity_differs = false;
        for (index, row, distance) in [
            (pair.left, left_row, left_exact),
            (pair.right, right_row, right_exact),
        ] {
            if !distance.is_some_and(|gap| gap <= tau_in) {
                continue;
            }
            let (Some(seed), Some(other)) = (row.seed, other) else {
                continue;
            };
            let fan = fan_parity_point(seed, other);
            let exact = exact_parity(seed, other, BOUNDARY_BAND * extent_of(other_leaf));
            if let Some(exact) = exact {
                parity_examined += 1;
                if exact != fan {
                    parity_differ_count += 1;
                    pair_parity_differs = true;
                }
            }
            exact_casts.insert(index, json!({"fan": fan, "exact": exact}));
        }
        let c_flag = pair_parity_differs;

        let a_flag =
            same_face && (distinct_seeds_on_face < pieces_on_face || !left_inside || !right_inside);
        let b_flag = shared_class == "intersection_arc";
        let d_flag = left_near || right_near;
        let e_flag = !(a_flag || b_flag || c_flag || d_flag);
        if a_flag {
            r4_a += 1;
        }
        if b_flag {
            r4_b += 1;
        }
        if c_flag {
            r4_c += 1;
        }
        if d_flag {
            r4_d += 1;
        }
        if e_flag {
            r4_e += 1;
        }

        let mut applies = Vec::new();
        if a_flag {
            applies.push("R4-a");
        }
        if b_flag {
            applies.push("R4-b");
        }
        if c_flag {
            applies.push("R4-c");
        }
        if d_flag {
            applies.push("R4-d");
        }
        if e_flag {
            applies.push("R4-e");
        }
        {
            disagreeing.push(json!({
                "pair": [pair.left, pair.right],
                "shared": [pair.shared.0, pair.shared.1],
                "shared_class": shared_class,
                "minus_disagrees": pair.minus_disagrees,
                "plus_disagrees": pair.plus_disagrees,
                "left": {
                    "leaf": left_row.owner,
                    "face": left_row.face,
                    "seed": left_row.seed,
                    "inside_own_loop": left_inside,
                    "distance_to_other_fan": left_fan,
                    "distance_to_other_surface": left_exact,
                    "minus": left_row.minus.as_ref().map(|value| bits(value, leaves.len())),
                    "plus": left_row.plus.as_ref().map(|value| bits(value, leaves.len())),
                },
                "right": {
                    "leaf": right_row.owner,
                    "face": right_row.face,
                    "seed": right_row.seed,
                    "inside_own_loop": right_inside,
                    "distance_to_other_fan": right_fan,
                    "distance_to_other_surface": right_exact,
                    "minus": right_row.minus.as_ref().map(|value| bits(value, leaves.len())),
                    "plus": right_row.plus.as_ref().map(|value| bits(value, leaves.len())),
                },
                "same_face": same_face,
                "pieces_on_face": pieces_on_face,
                "distinct_seeds_on_face": distinct_seeds_on_face,
                "exact_parity_checked": exact_casts.len(),
                "attribution": {
                    "R4-a": a_flag,
                    "R4-b": b_flag,
                    "R4-c": c_flag,
                    "R4-d": d_flag,
                    "R4-e": e_flag,
                    "applies": applies,
                },
            }));
        }
    }

    json!({
        "fragments": census.fragments.len(),
        "certified_seeds": census.fragments.iter().filter(|row| row.certified).count(),
        "sides_per_fragment": side_histogram,
        "fragment_sides": fragment_sides,
        "uncertified_items": uncertified,
        "split_faces": split_face_count,
        "split_face_rows": split_faces,
        "adjacency_pairs": census.pairs.len(),
        "disagreement_count": disagreement_count,
        "distinct_disagreeing_pairs": distinct_pairs.len(),
        "disagreements_by_class": {
            "original_edge": disagreements_original,
            "intersection_arc": disagreements_arc,
            "unknown": disagreements_unknown,
        },
        "attribution_counts": {
            "R4-a": r4_a,
            "R4-b": r4_b,
            "R4-c": r4_c,
            "R4-d": r4_d,
            "R4-e": r4_e,
        },
        "disagreeing_pairs": disagreeing,
        "exact_cast_band": tau_in,
        "exact_parity_examined": parity_examined,
        "exact_parity_differs": parity_differ_count,
        "split_face_seed_summary": {
            "split_faces": split_face_count,
            "with_reused_seed": split_faces_with_reused_seed,
            "with_outside_seed": split_faces_with_outside_seed,
        },
        "seed_parity": {
            "near_seeds_band": near_seeds_band,
            "near_seeds": near_seeds,
            "examined": seed_parity_examined,
            "differs": seed_parity_differs,
            "measure_radius": measure_radius,
            "surface_distance_stats": stats(&distance_values),
            "items": seed_parity_items,
            "rows": seed_distances,
        },
    })
}

fn fragment_pieces(fragments: &Fragments) -> BTreeMap<(usize, u32), Vec<usize>> {
    let mut pieces: BTreeMap<(usize, u32), Vec<usize>> = BTreeMap::new();
    for (index, fragment) in fragments.fragments().iter().enumerate() {
        if let Some(geometry) = fragment.geometry() {
            pieces
                .entry((geometry.provenance().leaf(), geometry.provenance().face()))
                .or_default()
                .push(index);
        }
    }
    pieces
}

fn seed_inside_fragment(fragments: &Fragments, rows: &[FragmentSeedCensus], index: usize) -> bool {
    let (Some(seed), Some(geometry)) = (
        rows.get(index).and_then(|row| row.seed),
        fragments
            .get(index)
            .and_then(|fragment| fragment.geometry()),
    ) else {
        return false;
    };
    point_in_fragment(seed, geometry.vertices(), geometry.loops())
}

fn seed_bits(seed: Point) -> [u64; 3] {
    [seed[0].to_bits(), seed[1].to_bits(), seed[2].to_bits()]
}

fn point_in_fragment(seed: Point, vertices: &[[f64; 3]], loops: &[Vec<usize>]) -> bool {
    let Some(outer) = loops.first() else {
        return false;
    };
    if !point_in_loop(seed, vertices, outer) {
        return false;
    }
    for hole in loops.iter().skip(1) {
        if point_in_loop(seed, vertices, hole) {
            return false;
        }
    }
    true
}

fn point_in_loop(seed: Point, vertices: &[[f64; 3]], loop_: &[usize]) -> bool {
    let points: Vec<Point> = loop_
        .iter()
        .filter_map(|index| vertices.get(*index).copied())
        .collect();
    if points.len() < 3 {
        return false;
    }
    let normal = newell(points.as_slice());
    let drop_axis = {
        let components = [normal.x, normal.y, normal.z];
        let mut axis = 0usize;
        let mut best = components[0].abs();
        for (candidate, value) in components.iter().enumerate() {
            if value.abs() > best {
                best = value.abs();
                axis = candidate;
            }
        }
        axis
    };
    let project = |point: Point| -> [f64; 2] {
        match drop_axis {
            0 => [point[1], point[2]],
            1 => [point[0], point[2]],
            _ => [point[0], point[1]],
        }
    };
    let polygon: Vec<[f64; 2]> = points.iter().map(|point| project(*point)).collect();
    let test = project(seed);
    let mut inside = false;
    let count = polygon.len();
    for index in 0..count {
        let current = polygon[index];
        let next = polygon[(index + 1) % count];
        if (current[1] > test[1]) != (next[1] > test[1]) {
            let intersection = current[0]
                + (test[1] - current[1]) * (next[0] - current[0]) / (next[1] - current[1]);
            if test[0] < intersection {
                inside = !inside;
            }
        }
    }
    inside
}

fn newell(points: &[Point]) -> Vector3 {
    let mut normal = Vector3::new(0.0, 0.0, 0.0);
    let count = points.len();
    for index in 0..count {
        let a = points[index];
        let b = points[(index + 1) % count];
        normal.x += (a[1] - b[1]) * (a[2] + b[2]);
        normal.y += (a[2] - b[2]) * (a[0] + b[0]);
        normal.z += (a[0] - b[0]) * (a[1] + b[1]);
    }
    normal
}

// ---------------------------------------------------------------------------
// R6 / S3 prediction.
// ---------------------------------------------------------------------------

fn r6_section(
    leaves: &[LeafSolid],
    fragments: &Fragments,
    regular: &[RegularLeaf],
    census: &ClassifierCensus,
    trace: &TraceOutcome,
) -> Value {
    let sources = segment_sources(regular, fragments);
    let mut gaps: Vec<f64> = Vec::new();
    let mut arcs: Vec<Value> = Vec::new();
    let mut skipped = 0usize;
    for (arc_index, arc) in trace.arcs.iter().enumerate() {
        let Some(left) = surface_of(leaves, arc.pair.0) else {
            skipped += 1;
            continue;
        };
        let Some(right) = surface_of(leaves, arc.pair.1) else {
            skipped += 1;
            continue;
        };
        let count = arc.left_points.len().min(arc.right_points.len());
        let mut arc_gaps = Vec::new();
        for index in 0..count {
            let (Some(left_uv), Some(right_uv)) = (
                arc.left_points.get(index).copied(),
                arc.right_points.get(index).copied(),
            ) else {
                continue;
            };
            let (Some(a), Some(b)) = (eval_surface(&left, left_uv), eval_surface(&right, right_uv))
            else {
                continue;
            };
            arc_gaps.push(distance(a, b));
        }
        if let Some(stats_value) = stats_value(&arc_gaps) {
            gaps.extend(arc_gaps.iter().copied());
            let left_polyline = arc_model_points(&left, &arc.left_points);
            let right_polyline = arc_model_points(&right, &arc.right_points);
            let left_matching = arc_cells_on_face(
                fragments,
                &census.fragments,
                &sources,
                arc.pair.0,
                &left_polyline,
            );
            let right_matching = arc_cells_on_face(
                fragments,
                &census.fragments,
                &sources,
                arc.pair.1,
                &right_polyline,
            );
            let left_cell = left_matching.first().map(|(_, key)| *key);
            let right_cell = right_matching.first().map(|(_, key)| *key);
            let (left_uses, left_fragments) = left_cell.map_or((0, 0), |key| {
                cell_use_count(fragments, &census.fragments, arc.pair.0, key)
            });
            let (right_uses, right_fragments) = right_cell.map_or((0, 0), |key| {
                cell_use_count(fragments, &census.fragments, arc.pair.1, key)
            });
            let left_cells = trace_cells_on_face(&sources, &census.fragments, arc.pair.0);
            let right_cells = trace_cells_on_face(&sources, &census.fragments, arc.pair.1);
            {
                let (left_key, right_key) = (arc.pair.0, arc.pair.1);
                arcs.push(json!({
                    "arc": arc_index,
                    "left": [left_key.0, left_key.1],
                    "right": [right_key.0, right_key.1],
                    "samples": arc_gaps.len(),
                    "gap": stats_value,
                    "left_arc_one_cell": left_cell.map(|key| [key.0, key.1]),
                    "right_arc_one_cell": right_cell.map(|key| [key.0, key.1]),
                    "left_arc_one_cell_uses": left_uses,
                    "right_arc_one_cell_uses": right_uses,
                    "left_arc_one_cell_fragments": left_fragments,
                    "right_arc_one_cell_fragments": right_fragments,
                    "left_arc_one_topological_edge": left_fragments >= 2,
                    "right_arc_one_topological_edge": right_fragments >= 2,
                    "left_arc_shared_by_fragments": left_fragments,
                    "right_arc_shared_by_fragments": right_fragments,
                    "across_leaves_separate_identities": left_key.0 != right_key.0,
                    "share_vertex_ids": left_cell.is_some() && left_cell == right_cell,
                    "left_trace_one_cells": left_cells.len(),
                    "right_trace_one_cells": right_cells.len(),
                }));
            }
        } else {
            skipped += 1;
        }
    }
    json!({
        "arcs": trace.arcs.len(),
        "skipped": skipped,
        "two_sided_model_gap": stats(&gaps),
        "arc_items": arcs,
    })
}

fn trace_cells_on_face(
    sources: &[SegmentSourceMap],
    rows: &[FragmentSeedCensus],
    face: (usize, u32),
) -> BTreeSet<(u64, u64)> {
    let mut cells = BTreeSet::new();
    for (index, row) in rows.iter().enumerate() {
        if row.owner != face.0 || row.face != face.1 {
            continue;
        }
        if let Some(map) = sources.get(index) {
            for (key, source) in map {
                if *source == CellSegmentSource::Trace {
                    cells.insert(*key);
                }
            }
        }
    }
    cells
}

fn arc_model_points(surface: &NurbsSurface<Vector4>, points: &[[f64; 2]]) -> Vec<Point> {
    points
        .iter()
        .filter_map(|uv| eval_surface(surface, *uv))
        .collect()
}

/// The traced 1-cell on `face` whose model segment hugs the arc polyline. The
/// candidate set is the face's trace-sourced 1-cells; the match is the one
/// whose endpoints are closest to the polyline.
/// Every distinct traced 1-cell on `face` whose model segment hugs the arc
/// polyline, nearest first. Two distinct cells at the same place mean the two
/// sides of the arc were given separate vertex identities.
fn arc_cells_on_face(
    fragments: &Fragments,
    rows: &[FragmentSeedCensus],
    sources: &[SegmentSourceMap],
    face: (usize, u32),
    arc: &[Point],
) -> Vec<(f64, (u64, u64))> {
    if arc.is_empty() {
        return Vec::new();
    }
    let scale = arc
        .iter()
        .map(|point| point[0].abs() + point[1].abs() + point[2].abs())
        .fold(1.0f64, f64::max);
    let tolerance = 1.0e-6 * scale;
    let mut matches: BTreeMap<(u64, u64), f64> = BTreeMap::new();
    for (index, row) in rows.iter().enumerate() {
        if row.owner != face.0 || row.face != face.1 {
            continue;
        }
        let Some(map) = sources.get(index) else {
            continue;
        };
        let Some(geometry) = fragments
            .get(index)
            .and_then(|fragment| fragment.geometry())
        else {
            continue;
        };
        for (key, source) in map {
            if *source != CellSegmentSource::Trace {
                continue;
            }
            let Some((a, b)) = fragment_cell_points(geometry.ids(), geometry.vertices(), *key)
            else {
                continue;
            };
            let gap = point_polyline_distance(a, arc).max(point_polyline_distance(b, arc));
            if gap > tolerance {
                continue;
            }
            matches
                .entry(*key)
                .and_modify(|current| *current = current.min(gap))
                .or_insert(gap);
        }
    }
    let mut out: Vec<(f64, (u64, u64))> =
        matches.into_iter().map(|(key, gap)| (gap, key)).collect();
    out.sort_by(|left, right| {
        left.0
            .partial_cmp(&right.0)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

/// The model endpoints of one undirected 1-cell identity on a fragment.
fn fragment_cell_points(
    ids: &[u64],
    vertices: &[[f64; 3]],
    key: (u64, u64),
) -> Option<(Point, Point)> {
    let mut first = None;
    let mut second = None;
    for (index, &id) in ids.iter().enumerate() {
        if id == key.0 {
            first = vertices.get(index).copied();
        } else if id == key.1 {
            second = vertices.get(index).copied();
        }
    }
    Some((first?, second?))
}

/// How many fragments of `face` use the undirected 1-cell `key`.
fn cell_use_count(
    fragments: &Fragments,
    rows: &[FragmentSeedCensus],
    face: (usize, u32),
    key: (u64, u64),
) -> (usize, usize) {
    let mut uses = 0usize;
    let mut fragments_using = 0usize;
    for (index, row) in rows.iter().enumerate() {
        if row.owner != face.0 || row.face != face.1 {
            continue;
        }
        let Some(geometry) = fragments
            .get(index)
            .and_then(|fragment| fragment.geometry())
        else {
            continue;
        };
        let count = geometry
            .edges()
            .iter()
            .filter(|&&(from, to)| (from == key.0 && to == key.1) || (from == key.1 && to == key.0))
            .count();
        if count > 0 {
            fragments_using += 1;
            uses += count;
        }
    }
    (uses, fragments_using)
}

fn point_polyline_distance(point: Point, polyline: &[Point]) -> f64 {
    if polyline.len() == 1 {
        if let Some(&first) = polyline.first() {
            return distance(point, first);
        }
    }
    let mut minimum = f64::INFINITY;
    for (&a, &b) in polyline.iter().zip(polyline.iter().skip(1)) {
        minimum = minimum.min(point_segment_distance(point, a, b));
    }
    minimum
}

// ---------------------------------------------------------------------------
// Exact ray-NURBS parity (FloatDecided) and fan parity.
// ---------------------------------------------------------------------------

fn seed_other_distance(
    seed: Option<Point>,
    other: Option<&LeafSolid>,
) -> (Option<f64>, Option<f64>) {
    let Some(seed) = seed else {
        return (None, None);
    };
    let Some(other) = other else {
        return (None, None);
    };
    let fan = fan_distance(seed, other);
    let exact = surface_distance(seed, other);
    (fan, exact)
}

fn surface_distance(point: Point, leaf: &LeafSolid) -> Option<f64> {
    surface_distance_within(point, leaf, f64::INFINITY)
}

/// The minimum exact-surface distance, pruned by face bounding boxes. `None`
/// when no face lies within `cutoff` (or no face converts).
fn surface_distance_within(point: Point, leaf: &LeafSolid, cutoff: f64) -> Option<f64> {
    let target = Point3::new(point[0], point[1], point[2]);
    let boundary = leaf.boundary();
    let mut minimum = cutoff;
    let mut found = false;
    for face_index in 0..boundary.faces().len() {
        let Some([lo, hi]) = boundary.face_bbox(face_index) else {
            continue;
        };
        if point_box_distance(point, [lo, hi]) > minimum {
            continue;
        }
        if let Ok(surface) = face_surface(leaf, FaceRef::new(0, face_index as u32)) {
            if let Some((u, v)) = surface.surface.search_nearest_parameter(target, None, 20) {
                if let Some(candidate) = eval_surface(surface.surface.nurbs(), [u, v]) {
                    let gap = distance(point, candidate);
                    if gap < minimum {
                        minimum = gap;
                        found = true;
                    }
                }
            }
        }
    }
    found.then_some(minimum)
}

fn fan_distance(point: Point, leaf: &LeafSolid) -> Option<f64> {
    fan_distance_within(point, leaf, f64::INFINITY)
}

pub(crate) fn fan_distance_within(point: Point, leaf: &LeafSolid, cutoff: f64) -> Option<f64> {
    let boundary = leaf.boundary();
    let vertices = boundary.vertices();
    let mut minimum = cutoff;
    let mut found = false;
    for (face_index, face) in boundary.faces().iter().enumerate() {
        let Some([lo, hi]) = boundary.face_bbox(face_index) else {
            continue;
        };
        if point_box_distance(point, [lo, hi]) > minimum {
            continue;
        }
        let loop_ = face.loop_();
        if loop_.len() < 3 {
            continue;
        }
        let Some(&first) = loop_.first().and_then(|&idx| vertices.get(idx)) else {
            continue;
        };
        let tail = loop_.get(1..).unwrap_or(&[]);
        for (&i1, &i2) in tail.iter().zip(tail.iter().skip(1)) {
            let (Some(&second), Some(&third)) = (vertices.get(i1), vertices.get(i2)) else {
                continue;
            };
            let gap = point_triangle_distance(point, first, second, third);
            if gap < minimum {
                minimum = gap;
                found = true;
            }
        }
    }
    found.then_some(minimum)
}

fn point_box_distance(point: Point, bounds: [[f64; 3]; 2]) -> f64 {
    let mut squared = 0.0;
    for ((&p, &low), &high) in point.iter().zip(bounds[0].iter()).zip(bounds[1].iter()) {
        let delta = if p < low {
            low - p
        } else if p > high {
            p - high
        } else {
            0.0
        };
        squared += delta * delta;
    }
    squared.sqrt()
}

fn point_triangle_distance(point: Point, a: Point, b: Point, c: Point) -> f64 {
    let ab = sub(b, a);
    let ac = sub(c, a);
    let normal = cross(ab, ac);
    let normal2 = dot(normal, normal);
    if normal2 <= 0.0 {
        return distance(point, a)
            .min(distance(point, b))
            .min(distance(point, c));
    }
    let ap = sub(point, a);
    let offset = dot(ap, normal);
    let d00 = dot(ab, ab);
    let d01 = dot(ab, ac);
    let d11 = dot(ac, ac);
    let d20 = dot(ap, ab);
    let d21 = dot(ap, ac);
    let denominator = d00 * d11 - d01 * d01;
    if denominator.abs() <= 0.0 {
        return distance(point, a)
            .min(distance(point, b))
            .min(distance(point, c));
    }
    let v = (d11 * d20 - d01 * d21) / denominator;
    let w = (d00 * d21 - d01 * d20) / denominator;
    let u = 1.0 - v - w;
    if u >= 0.0 && v >= 0.0 && w >= 0.0 {
        return (offset * offset / normal2).sqrt();
    }
    let mut minimum = distance(point, a)
        .min(distance(point, b))
        .min(distance(point, c));
    for (from, to) in [(a, b), (b, c), (c, a)] {
        minimum = minimum.min(point_segment_distance(point, from, to));
    }
    minimum
}

#[inline]
pub(crate) fn dist3(a: Point, b: Point) -> f64 {
    distance(a, b)
}

pub(crate) fn point_segment_distance(point: Point, a: Point, b: Point) -> f64 {
    let ab = sub(b, a);
    let length2 = dot(ab, ab);
    if length2 <= 0.0 {
        return distance(point, a);
    }
    let t = (dot(sub(point, a), ab) / length2).clamp(0.0, 1.0);
    distance(
        point,
        [a[0] + t * ab[0], a[1] + t * ab[1], a[2] + t * ab[2]],
    )
}

fn fan_parity_point(seed: Point, leaf: &LeafSolid) -> bool {
    let boundary = leaf.boundary();
    let mut hits = 0usize;
    for face in boundary.faces() {
        if ray_hits_face_fan(seed, RAY_DIRECTION, boundary.vertices(), face) {
            hits += 1;
        }
    }
    hits % 2 == 1
}

fn exact_parity(seed: Point, leaf: &LeafSolid, band: f64) -> Option<bool> {
    if surface_distance(seed, leaf).is_some_and(|gap| gap <= band) {
        return None;
    }
    let boundary = leaf.boundary();
    let mut hits = 0usize;
    for (face_index, face) in boundary.faces().iter().enumerate() {
        let Some([lo, hi]) = boundary.face_bbox(face_index) else {
            continue;
        };
        if ray_box(seed, RAY_DIRECTION, [lo, hi]).is_none() {
            continue;
        }
        let reference = FaceRef::new(0, face_index as u32);
        match face_surface(leaf, reference) {
            Ok(surface) => {
                hits += ray_surface_hits(seed, RAY_DIRECTION, surface.surface.nurbs(), [lo, hi]);
            }
            Err(_) => {
                if ray_hits_face_fan(seed, RAY_DIRECTION, boundary.vertices(), face) {
                    hits += 1;
                }
            }
        }
    }
    Some(hits % 2 == 1)
}

fn ray_surface_hits(
    origin: Point,
    direction: Point,
    surface: &NurbsSurface<Vector4>,
    bounds: [[f64; 3]; 2],
) -> usize {
    let Some((mut enter, exit)) = ray_box(origin, direction, bounds) else {
        return 0;
    };
    if enter < 0.0 {
        enter = 0.0;
    }
    if exit < enter {
        return 0;
    }
    let mut hits: Vec<[f64; 3]> = Vec::new();
    const STEPS: usize = 48;
    let step = (exit - enter) / STEPS as f64;
    for index in 0..=STEPS {
        let t = enter + step * index as f64;
        let point = add(origin, scale(direction, t));
        let target = Point3::new(point[0], point[1], point[2]);
        let Some((u, v)) = surface.search_nearest_parameter(target, None, 20) else {
            continue;
        };
        let Some(candidate) = eval_surface(surface, [u, v]) else {
            continue;
        };
        let gap = distance(point, candidate);
        if gap > step.max(1.0e-6) * 4.0 {
            continue;
        }
        if let Some(hit) = newton_ray_surface(origin, direction, surface, [u, v], t) {
            if !hits
                .iter()
                .any(|existing| distance(*existing, hit) <= 1.0e-7)
            {
                hits.push(hit);
            }
        }
    }
    hits.len()
}

fn newton_ray_surface(
    origin: Point,
    direction: Point,
    surface: &NurbsSurface<Vector4>,
    start: [f64; 2],
    start_t: f64,
) -> Option<Point> {
    let mut u = start[0];
    let mut v = start[1];
    let mut t = start_t;
    for _ in 0..30 {
        let point = eval_surface(surface, [u, v])?;
        let ray = add(origin, scale(direction, t));
        let residual = sub(point, ray);
        let magnitude = dot(residual, residual).sqrt();
        if magnitude <= RAY_NURBS_RESIDUAL {
            if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) || t <= 0.0 {
                return None;
            }
            return Some(point);
        }
        let su = surface.uder(u, v);
        let sv = surface.vder(u, v);
        let columns = [
            [su.x, su.y, su.z],
            [sv.x, sv.y, sv.z],
            [-direction[0], -direction[1], -direction[2]],
        ];
        let delta = solve3(columns, [-residual[0], -residual[1], -residual[2]])?;
        u += delta[0];
        v += delta[1];
        t += delta[2];
        if !u.is_finite() || !v.is_finite() || !t.is_finite() {
            return None;
        }
    }
    None
}

fn solve3(columns: [[f64; 3]; 3], rhs: [f64; 3]) -> Option<[f64; 3]> {
    let matrix = [
        [columns[0][0], columns[1][0], columns[2][0]],
        [columns[0][1], columns[1][1], columns[2][1]],
        [columns[0][2], columns[1][2], columns[2][2]],
    ];
    let determinant = det3(matrix);
    if determinant.abs() <= 1.0e-15 {
        return None;
    }
    let replace = |column: usize| {
        let mut copy = matrix;
        for (copy_row, &rhs_val) in copy.iter_mut().zip(rhs.iter()) {
            if let Some(slot) = copy_row.get_mut(column) {
                *slot = rhs_val;
            }
        }
        det3(copy) / determinant
    };
    Some([replace(0), replace(1), replace(2)])
}

fn det3(m: [[f64; 3]; 3]) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

fn ray_box(origin: Point, direction: Point, bounds: [[f64; 3]; 2]) -> Option<(f64, f64)> {
    let mut enter = f64::NEG_INFINITY;
    let mut exit = f64::INFINITY;
    for ((&o, &d), (&low, &high)) in origin
        .iter()
        .zip(direction.iter())
        .zip(bounds[0].iter().zip(bounds[1].iter()))
    {
        if d.abs() <= 1.0e-15 {
            if !(low..=high).contains(&o) {
                return None;
            }
            continue;
        }
        let mut a = (low - o) / d;
        let mut b = (high - o) / d;
        if a > b {
            std::mem::swap(&mut a, &mut b);
        }
        enter = enter.max(a);
        exit = exit.min(b);
    }
    (exit >= enter).then_some((enter, exit))
}

fn ray_hits_face_fan(
    origin: Point,
    direction: Point,
    vertices: &[[f64; 3]],
    face: &LeafFace,
) -> bool {
    let points: Vec<Point> = face
        .loop_()
        .iter()
        .filter_map(|index| vertices.get(*index).copied())
        .collect();
    let Some(&first) = points.first() else {
        return false;
    };
    let mut hits = false;
    for index in 1..points.len().saturating_sub(1) {
        let (Some(&second), Some(&third)) = (points.get(index), points.get(index + 1)) else {
            continue;
        };
        if ray_hits_triangle(origin, direction, first, second, third) {
            hits = !hits;
        }
    }
    hits
}

pub(crate) fn ray_hits_triangle(
    origin: Point,
    direction: Point,
    a: Point,
    b: Point,
    c: Point,
) -> bool {
    let edge1 = sub(b, a);
    let edge2 = sub(c, a);
    let h = cross(direction, edge2);
    let determinant = dot(edge1, h);
    if determinant.abs() <= RAY_DETERMINANT_FLOOR {
        return false;
    }
    let inverse = 1.0 / determinant;
    let s = sub(origin, a);
    let u = inverse * dot(s, h);
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let q = cross(s, edge1);
    let v = inverse * dot(direction, q);
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    let t = inverse * dot(edge2, q);
    t > RAY_DETERMINANT_FLOOR
}

// ---------------------------------------------------------------------------
// Small geometry helpers.
// ---------------------------------------------------------------------------

pub(crate) fn surface_of(leaves: &[LeafSolid], key: (usize, u32)) -> Option<NurbsSurface<Vector4>> {
    let leaf = leaves.get(key.0)?;
    face_surface(leaf, FaceRef::new(key.0, key.1))
        .ok()
        .map(|surface| surface.surface.nurbs().clone())
}

pub(crate) fn eval_surface(surface: &NurbsSurface<Vector4>, uv: [f64; 2]) -> Option<Point> {
    if !uv[0].is_finite() || !uv[1].is_finite() {
        return None;
    }
    let point = surface.subs(uv[0], uv[1]);
    (point.x.is_finite() && point.y.is_finite() && point.z.is_finite())
        .then_some([point.x, point.y, point.z])
}

pub(crate) fn surface_normal(surface: &NurbsSurface<Vector4>, uv: [f64; 2]) -> Option<Vector3> {
    if !uv[0].is_finite() || !uv[1].is_finite() {
        return None;
    }
    let normal = surface.uder(uv[0], uv[1]).cross(surface.vder(uv[0], uv[1]));
    (normal.magnitude().is_finite() && normal.magnitude() > 0.0).then_some(normal)
}

pub(crate) fn leaf_extent(leaves: &[LeafSolid]) -> f64 {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for leaf in leaves {
        for vertex in leaf.boundary().vertices() {
            lo = [
                lo[0].min(vertex[0]),
                lo[1].min(vertex[1]),
                lo[2].min(vertex[2]),
            ];
            hi = [
                hi[0].max(vertex[0]),
                hi[1].max(vertex[1]),
                hi[2].max(vertex[2]),
            ];
        }
    }
    let mut squared = 0.0;
    for (&h, &l) in hi.iter().zip(lo.iter()) {
        let span = h - l;
        if span.is_finite() {
            squared += span * span;
        }
    }
    squared.sqrt().max(1.0)
}

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: Point, t: f64) -> Point {
    [a[0] * t, a[1] * t, a[2] * t]
}

fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn distance(a: Point, b: Point) -> f64 {
    let d = sub(a, b);
    dot(d, d).sqrt()
}

fn bits(signature: &super::boolfn::Signature, width: usize) -> Vec<bool> {
    (0..width).map(|bit| signature.bit(bit)).collect()
}

fn stats(values: &[f64]) -> Value {
    match stats_value(values) {
        Some(value) => value,
        None => json!({
            "count": 0usize,
            "min": Value::Null,
            "median": Value::Null,
            "max": Value::Null,
        }),
    }
}

fn stats_value(values: &[f64]) -> Option<Value> {
    let mut finite: Vec<f64> = values
        .iter()
        .copied()
        .filter(|value| value.is_finite())
        .collect();
    if finite.is_empty() {
        return None;
    }
    finite.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let count = finite.len();
    let minimum = *finite.first()?;
    let maximum = *finite.last()?;
    let median = if count % 2 == 1 {
        *finite.get(count / 2)?
    } else {
        let mid_lo = *finite.get(count / 2 - 1)?;
        let mid_hi = *finite.get(count / 2)?;
        0.5 * (mid_lo + mid_hi)
    };
    Some(json!({
        "count": count,
        "min": minimum,
        "median": median,
        "max": maximum,
    }))
}

fn push_worst(items: &mut Vec<Value>, limit: usize, key: f64, item: Value) {
    items.push(json!({"key": key, "item": item}));
    items.sort_by(|left, right| {
        let a = left.get("key").and_then(Value::as_f64).unwrap_or(0.0);
        let b = right.get("key").and_then(Value::as_f64).unwrap_or(0.0);
        a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal)
    });
    if items.len() > limit {
        items.truncate(limit);
    }
}

// ---------------------------------------------------------------------------
// GM-3: slit and R4 conflict measurement (read-only).
// ---------------------------------------------------------------------------

/// One end of a measured slit chain.
#[derive(Clone, Debug, PartialEq)]
pub struct SlitEndCensus {
    /// The end model point.
    pub model: Point,
    /// The end parameter on the owning face.
    pub uv: [f64; 2],
    /// Distance to the nearest authored face side in `(u, v)`.
    pub side_distance_uv: Option<f64>,
    /// Distance to the nearest authored face side in model space.
    pub side_distance_model: Option<f64>,
    /// Distance to the nearest other fragment vertex on the same face.
    pub other_arc_distance: Option<f64>,
    /// Distance to the partner face's nearest authored trim edge.
    pub partner_trim_distance: Option<f64>,
    /// The partner leaf at this end (from the end seed when it names one).
    pub partner_leaf: usize,
    /// The partner face at this end.
    pub partner_face: u32,
    /// The canonical arc identity at this end.
    pub arc_id: u64,
    /// The seed identity at this end, when it is a boundary seed.
    pub seed: Option<(usize, usize, usize, usize, u32, usize)>,
    /// Whether the end is a boundary seed.
    pub is_seed: bool,
    /// `|n0 x n1|` at this end (the production float-march convention).
    pub cross: Option<f64>,
}

/// One measured maximal out-and-back slit chain.
#[derive(Clone, Debug, PartialEq)]
pub struct SlitChainCensus {
    /// The owning leaf.
    pub leaf: usize,
    /// The owning face.
    pub face: u32,
    /// The partner leaf.
    pub partner_leaf: usize,
    /// The partner face.
    pub partner_face: u32,
    /// The number of retraced segments.
    pub segments: usize,
    /// Every canonical identity along the chain.
    pub vertex_ids: Vec<u64>,
    /// The two far ends.
    pub ends: Vec<SlitEndCensus>,
    /// Whether a second arc record carries the same id sequence.
    pub duplicate_arc: bool,
    /// The number of non-empty arc identity records on the face.
    pub arc_records: usize,
    /// The number of record pairs that share both endpoint identities.
    pub records_with_shared_ends: usize,
    /// The surface kind of the owning face.
    pub surface_kind: &'static str,
    /// The recorded net degrees `(u, v)`, when the face carries a net.
    pub degrees: Option<(usize, usize)>,
    /// The `u` period, when the surface is periodic in `u`.
    pub periodic_u: Option<f64>,
    /// The `v` period, when the surface is periodic in `v`.
    pub periodic_v: Option<f64>,
    /// Whether the surface is closed in `u`.
    pub closed_u: bool,
    /// Whether the surface is closed in `v`.
    pub closed_v: bool,
    /// The seam parameter in `u`, when periodic.
    pub seam_u: Option<f64>,
    /// The seam parameter in `v`, when periodic.
    pub seam_v: Option<f64>,
    /// The minimum `|n0 x n1|` along the chain.
    pub min_cross: Option<f64>,
    /// The maximum `|n0 x n1|` along the chain.
    pub max_cross: Option<f64>,
    /// The chain length.
    pub length: f64,
    /// The endpoint chord length.
    pub chord: f64,
    /// The maximum deviation from the endpoint chord.
    pub straightness: f64,
    /// The maximum model distance from a chain point to the own trim edges.
    pub trim_max_own: Option<f64>,
    /// The maximum model distance from a chain point to the partner trim edges.
    pub trim_max_partner: Option<f64>,
    /// The fraction of chain points within `tau_in` of an own or partner trim edge.
    pub trim_fraction_within_tau: Option<f64>,
    /// The maximum angle (degrees) between the own ruling direction and the chain.
    pub ruling_angle_own_deg: Option<f64>,
    /// The maximum angle (degrees) between the partner ruling direction and the chain.
    pub ruling_angle_partner_deg: Option<f64>,
    /// The placed possibility row.
    pub row: &'static str,
}

fn point_segment_distance_2d(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let ap = [p[0] - a[0], p[1] - a[1]];
    let length2 = ab[0] * ab[0] + ab[1] * ab[1];
    if length2 <= 0.0 {
        return (ap[0] * ap[0] + ap[1] * ap[1]).sqrt();
    }
    let t = ((ap[0] * ab[0] + ap[1] * ab[1]) / length2).clamp(0.0, 1.0);
    let dx = ap[0] - ab[0] * t;
    let dy = ap[1] - ab[1] * t;
    (dx * dx + dy * dy).sqrt()
}

fn polyline_distance_2d(polygon: &[[f64; 2]], point: [f64; 2]) -> Option<f64> {
    if polygon.len() < 2 {
        return None;
    }
    let mut best = f64::INFINITY;
    for index in 0..polygon.len() {
        let a = *polygon.get(index)?;
        let b = *polygon.get((index + 1) % polygon.len())?;
        best = best.min(point_segment_distance_2d(a, b, point));
    }
    best.is_finite().then_some(best)
}

fn trim_model_segments(leaves: &[LeafSolid], key: (usize, u32)) -> Option<Vec<(Point, Point)>> {
    let leaf = leaves.get(key.0)?;
    let face = leaf.boundary().faces().get(key.1 as usize)?;
    let polygon = face_uv(leaf.boundary(), face)?;
    let surface = surface_of(leaves, key)?;
    let mut points = Vec::with_capacity(polygon.len());
    for uv in &polygon {
        points.push(eval_surface(&surface, *uv)?);
    }
    if points.len() < 2 {
        return None;
    }
    let mut segments = Vec::with_capacity(points.len());
    for (index, &from) in points.iter().enumerate() {
        if let Some(&to) = points.get((index + 1) % points.len()) {
            segments.push((from, to));
        }
    }
    Some(segments)
}

fn trim_model_distance(segments: &[(Point, Point)], point: Point) -> Option<f64> {
    let mut best = f64::INFINITY;
    for &(a, b) in segments {
        best = best.min(point_segment_distance(point, a, b));
    }
    best.is_finite().then_some(best)
}

fn surface_ruling_axis(leaves: &[LeafSolid], key: (usize, u32)) -> Option<u8> {
    let leaf = leaves.get(key.0)?;
    let face = leaf.boundary().faces().get(key.1 as usize)?;
    if let Some(net) = face.net() {
        let (degree_u, degree_v) = net.degrees();
        match (degree_u == 1, degree_v == 1) {
            (true, false) => Some(0),
            (false, true) => Some(1),
            (true, true) => Some(2),
            (false, false) => None,
        }
    } else if face.loop_().len() == 4 {
        Some(2)
    } else {
        None
    }
}

fn ruling_angle_deg(
    surface: &NurbsSurface<Vector4>,
    axis: u8,
    uv: [f64; 2],
    tangent: Point,
) -> Option<f64> {
    let derivative = match axis {
        0 => surface.uder(uv[0], uv[1]),
        1 => surface.vder(uv[0], uv[1]),
        _ => surface.uder(uv[0], uv[1]),
    };
    let derivative = [derivative.x, derivative.y, derivative.z];
    let a = normalize(derivative)?;
    let b = normalize(tangent)?;
    let cosine = dot(a, b).abs().clamp(0.0, 1.0);
    Some(cosine.acos().to_degrees())
}

fn normalize(vector: Point) -> Option<Point> {
    let length = dot(vector, vector).sqrt();
    (length.is_finite() && length > 0.0)
        .then(|| [vector[0] / length, vector[1] / length, vector[2] / length])
}

fn chain_tangent(vertices: &[super::float_cover::SlitVertex], index: usize) -> Option<Point> {
    let current = vertices.get(index)?;
    let other = if index == 0 {
        vertices.get(1)?
    } else {
        vertices.get(index.checked_sub(1)?)?
    };
    normalize(sub(current.model, other.model))
}

fn cross_at(
    leaves: &[LeafSolid],
    own: (usize, u32),
    partner: (usize, u32),
    own_uv: [f64; 2],
    model: Point,
) -> Option<f64> {
    let own_surface = surface_of(leaves, own)?;
    let partner_surface = surface_of(leaves, partner)?;
    let target = Point3::new(model[0], model[1], model[2]);
    let (u, v) = partner_surface.search_nearest_parameter(target, None, 20)?;
    let n0 = surface_normal(&own_surface, own_uv)?;
    let n1 = surface_normal(&partner_surface, [u, v])?;
    Some(n0.cross(n1).magnitude())
}

fn model_distance_to_segments(segments: &[(Point, Point)], point: Point) -> Option<f64> {
    trim_model_distance(segments, point)
}

/// Places every slit chain in its possibility row from measured geometry.
pub fn slit_census(
    leaves: &[LeafSolid],
    fragments: &Fragments,
    chains: &[SlitChainObservation],
) -> Vec<SlitChainCensus> {
    let tau_in = truck_epistemics::Policy::default_construction().tau_in;
    let mut out = Vec::with_capacity(chains.len());
    for chain in chains {
        let key = (chain.leaf, chain.face);
        let partner = (chain.partner_leaf, chain.partner_face);
        let leaf = leaves.get(chain.leaf);
        let surface = surface_of(leaves, key);
        let partner_surface = surface_of(leaves, partner);
        let own_trim_2d = leaves.get(chain.leaf).and_then(|leaf| {
            leaf.boundary()
                .faces()
                .get(chain.face as usize)
                .and_then(|face| face_uv(leaf.boundary(), face))
        });
        let own_trim_model = trim_model_segments(leaves, key);
        let partner_trim_model = trim_model_segments(leaves, partner);
        let surface_kind = leaf
            .and_then(|leaf| leaf.boundary().faces().get(chain.face as usize))
            .map_or("unknown", face_kind);
        let degrees = leaf
            .and_then(|leaf| leaf.boundary().faces().get(chain.face as usize))
            .and_then(|face| face.net())
            .map(|net| net.degrees());
        let periodic_u = surface.as_ref().and_then(|surface| surface.u_period());
        let periodic_v = surface.as_ref().and_then(|surface| surface.v_period());
        let ruling_own = surface_ruling_axis(leaves, key);
        let ruling_partner = surface_ruling_axis(leaves, partner);

        let ids: BTreeSet<u64> = chain.vertices.iter().map(|vertex| vertex.id).collect();
        let other_points: Vec<Point> = fragments
            .fragments()
            .iter()
            .filter_map(|fragment| fragment.geometry())
            .filter(|geometry| {
                geometry.provenance().leaf() == chain.leaf
                    && geometry.provenance().face() == chain.face
            })
            .flat_map(|geometry| {
                geometry
                    .ids()
                    .iter()
                    .copied()
                    .zip(geometry.vertices().iter().copied())
            })
            .filter(|(id, _)| !ids.contains(id))
            .map(|(_, point)| point)
            .collect();

        let mut cross_values: Vec<f64> = Vec::new();
        let mut ends: Vec<SlitEndCensus> = Vec::new();
        let mut trim_hits = 0usize;
        let mut trim_total = 0usize;
        let mut max_own = 0.0f64;
        let mut max_partner = 0.0f64;
        let mut max_angle_own = 0.0f64;
        let mut max_angle_partner = 0.0f64;
        let mut angle_own_count = 0usize;
        let mut angle_partner_count = 0usize;
        let length = chain
            .vertices
            .iter()
            .zip(chain.vertices.iter().skip(1))
            .map(|(a, b)| distance(a.model, b.model))
            .sum();
        let chord = match (chain.vertices.first(), chain.vertices.last()) {
            (Some(a), Some(b)) => distance(a.model, b.model),
            _ => 0.0,
        };
        let straightness = match (chain.vertices.first(), chain.vertices.last()) {
            (Some(a), Some(b)) if chord > 0.0 => {
                let direction = normalize(sub(b.model, a.model)).unwrap_or([0.0, 0.0, 0.0]);
                chain
                    .vertices
                    .iter()
                    .map(|vertex| {
                        let offset = sub(vertex.model, a.model);
                        let along = dot(offset, direction);
                        let projected = add(a.model, scale(direction, along));
                        distance(vertex.model, projected)
                    })
                    .fold(0.0f64, f64::max)
            }
            _ => 0.0,
        };
        let mut own_trim_distances = Vec::new();
        for (index, vertex) in chain.vertices.iter().enumerate() {
            if surface.is_some() {
                if let Some(cross) = cross_at(leaves, key, partner, vertex.uv, vertex.model) {
                    cross_values.push(cross);
                }
            }
            let own_trim = own_trim_model
                .as_deref()
                .and_then(|segments| model_distance_to_segments(segments, vertex.model));
            let partner_trim = partner_trim_model
                .as_deref()
                .and_then(|segments| model_distance_to_segments(segments, vertex.model));
            if let Some(value) = own_trim {
                max_own = max_own.max(value);
                own_trim_distances.push(value);
            }
            if let Some(value) = partner_trim {
                max_partner = max_partner.max(value);
                own_trim_distances.push(value);
            }
            if let (Some(own_trim), Some(partner_trim)) = (own_trim, partner_trim) {
                trim_total += 1;
                if own_trim.min(partner_trim) <= tau_in {
                    trim_hits += 1;
                }
            }
            if let Some(tangent) = chain_tangent(&chain.vertices, index) {
                if let (Some(surface), Some(axis)) = (surface.as_ref(), ruling_own) {
                    if let Some(angle) = ruling_angle_deg(surface, axis, vertex.uv, tangent) {
                        max_angle_own = max_angle_own.max(angle);
                        angle_own_count += 1;
                    }
                }
                if let (Some(surface), Some(axis)) = (partner_surface.as_ref(), ruling_partner) {
                    if let Some((u, v)) = surface.search_nearest_parameter(
                        Point3::new(vertex.model[0], vertex.model[1], vertex.model[2]),
                        None,
                        20,
                    ) {
                        if let Some(angle) = ruling_angle_deg(surface, axis, [u, v], tangent) {
                            max_angle_partner = max_angle_partner.max(angle);
                            angle_partner_count += 1;
                        }
                    }
                }
            }
        }
        for (slot, vertex) in [chain.vertices.first(), chain.vertices.last()]
            .into_iter()
            .flatten()
            .enumerate()
        {
            let side_uv = own_trim_2d
                .as_deref()
                .and_then(|polygon| polyline_distance_2d(polygon, vertex.uv));
            let side_model = own_trim_model
                .as_deref()
                .and_then(|segments| model_distance_to_segments(segments, vertex.model));
            let other = other_points
                .iter()
                .map(|point| distance(*point, vertex.model))
                .fold(None::<f64>, |best, value| {
                    Some(best.map_or(value, |current| current.min(value)))
                });
            let seed = chain.endpoint_seeds.get(slot).copied().flatten();
            let end_partner = seed.map_or(partner, |seed| (seed.3, seed.4));
            let end_trim = trim_model_segments(leaves, end_partner);
            let partner_trim = end_trim
                .as_deref()
                .and_then(|segments| model_distance_to_segments(segments, vertex.model));
            let cross = cross_at(leaves, key, end_partner, vertex.uv, vertex.model);
            ends.push(SlitEndCensus {
                model: vertex.model,
                uv: vertex.uv,
                side_distance_uv: side_uv,
                side_distance_model: side_model,
                other_arc_distance: other,
                partner_trim_distance: partner_trim,
                partner_leaf: end_partner.0,
                partner_face: end_partner.1,
                arc_id: vertex.id,
                seed,
                is_seed: seed.is_some(),
                cross,
            });
        }
        let min_cross = cross_values
            .iter()
            .copied()
            .fold(None::<f64>, |best, value| {
                Some(best.map_or(value, |current| current.min(value)))
            });
        let max_cross = cross_values
            .iter()
            .copied()
            .fold(None::<f64>, |best, value| {
                Some(best.map_or(value, |current| current.max(value)))
            });
        let trim_fraction = (trim_total > 0).then(|| trim_hits as f64 / trim_total as f64);
        let trim_max_own = own_trim_model.as_ref().map(|_| max_own);
        let trim_max_partner = partner_trim_model.as_ref().map(|_| max_partner);
        let ruling_angle_own_deg = (angle_own_count > 0).then_some(max_angle_own);
        let ruling_angle_partner_deg = (angle_partner_count > 0).then_some(max_angle_partner);
        let mut census = SlitChainCensus {
            leaf: chain.leaf,
            face: chain.face,
            partner_leaf: chain.partner_leaf,
            partner_face: chain.partner_face,
            segments: chain.segments,
            vertex_ids: chain.vertices.iter().map(|vertex| vertex.id).collect(),
            ends,
            duplicate_arc: chain.duplicate_arc,
            arc_records: chain.arc_records,
            records_with_shared_ends: chain.records_with_shared_ends,
            surface_kind,
            degrees,
            periodic_u,
            periodic_v,
            closed_u: periodic_u.is_some(),
            closed_v: periodic_v.is_some(),
            seam_u: periodic_u,
            seam_v: periodic_v,
            min_cross,
            max_cross,
            length,
            chord,
            straightness,
            trim_max_own,
            trim_max_partner,
            trim_fraction_within_tau: trim_fraction,
            ruling_angle_own_deg,
            ruling_angle_partner_deg,
            row: "S7",
        };
        census.row = classify_slit(&census, tau_in);
        let _ = own_trim_distances;
        out.push(census);
    }
    out
}

/// Places one measured slit chain in `S1..S9`. The rules are ordered: a
/// duplicate arc, a seam end, a non-conforming end, a trim-hugging chain, a
/// partner-edge end, a singular end, a shared ruling, then a dangling end.
fn classify_slit(chain: &SlitChainCensus, _tau_in: f64) -> &'static str {
    if chain.duplicate_arc {
        return "S4";
    }
    let seam_end = |end: &SlitEndCensus| {
        let u_seam = chain.periodic_u.is_some_and(|period| {
            end.uv[0].abs() <= 1.0e-6 || (end.uv[0] - period).abs() <= 1.0e-6
        });
        let v_seam = chain.periodic_v.is_some_and(|period| {
            end.uv[1].abs() <= 1.0e-6 || (end.uv[1] - period).abs() <= 1.0e-6
        });
        u_seam || v_seam
    };
    if chain.ends.iter().any(seam_end) {
        return "S3";
    }
    let non_conforming = |end: &SlitEndCensus| {
        end.side_distance_uv
            .is_some_and(|value| value > POINT_TOL && value <= 1.0e-6)
    };
    if chain.ends.iter().any(non_conforming) {
        return "S2";
    }
    if chain
        .trim_fraction_within_tau
        .is_some_and(|fraction| fraction >= 0.8)
    {
        return "S8";
    }
    let partner_end = |end: &SlitEndCensus| {
        end.partner_trim_distance
            .is_some_and(|value| value <= 1.0e-6)
    };
    if chain.ends.iter().any(partner_end) {
        return "S6";
    }
    let singular = |end: &SlitEndCensus| {
        end.cross
            .is_some_and(|value| value <= super::float_march::SINGULAR_SIN)
    };
    if chain.ends.iter().any(singular) {
        return "S5";
    }
    let ruled = chain
        .ruling_angle_own_deg
        .zip(chain.ruling_angle_partner_deg)
        .is_some_and(|(own, partner)| own <= 5.0 && partner <= 5.0);
    let straight = chain.chord > 0.0 && chain.straightness <= 1.0e-9 * (1.0 + chain.chord);
    if ruled && straight {
        return "S9";
    }
    let dangling = chain.ends.iter().all(|end| {
        !end.is_seed
            && end.side_distance_uv.is_none_or(|value| value > POINT_TOL)
            && end.other_arc_distance.is_none_or(|value| value > POINT_TOL)
    });
    if dangling {
        return "S1";
    }
    "S7"
}

/// The first R4 conflict site and its possibility row.
#[derive(Clone, Debug, PartialEq)]
pub struct R4ConflictSite {
    /// The itemized conflict and its two propagation paths.
    pub site: ConflictSite,
    /// The placed possibility row `C1..C5`.
    pub row: &'static str,
}

/// Places the first R4 conflict in `C1..C5`, or returns `None` when R4 passes.
/// C1 is a trace conflict whose propagation cycle reaches a face with dropped
/// slits; C2 is an authored cell whose midpoint touches the other leaf; C3 is
/// an identity-namespace disagreement; C4 is a fragment that is not one
/// connected open 2-cell; C5 is none of these.
pub fn r4_conflict_site(
    leaves: &[LeafSolid],
    fragments: &Fragments,
    slits: &[SlitChainCensus],
) -> Option<R4ConflictSite> {
    let census = nary_conflict_census(fragments, leaves);
    let site = census.conflict?;
    let row = classify_conflict(leaves, fragments, &site, slits);
    Some(R4ConflictSite { site, row })
}

fn cell_midpoint(fragments: &Fragments, cell: (u64, u64)) -> Option<Point> {
    for fragment in fragments.fragments() {
        let Some(geometry) = fragment.geometry() else {
            continue;
        };
        for (from, to) in geometry.edges() {
            let pair = if from < to { (from, to) } else { (to, from) };
            if pair != cell {
                continue;
            }
            let mut a = None;
            let mut b = None;
            for (id, vertex) in geometry.ids().iter().zip(geometry.vertices()) {
                if *id == from {
                    a = Some(*vertex);
                }
                if *id == to {
                    b = Some(*vertex);
                }
            }
            if let (Some(a), Some(b)) = (a, b) {
                return Some(scale(add(a, b), 0.5));
            }
        }
    }
    None
}

fn classify_conflict(
    leaves: &[LeafSolid],
    fragments: &Fragments,
    site: &ConflictSite,
    slits: &[SlitChainCensus],
) -> &'static str {
    let slit_faces: BTreeSet<(usize, u32)> =
        slits.iter().map(|slit| (slit.leaf, slit.face)).collect();
    let cycle_faces = site
        .path_left
        .iter()
        .chain(site.path_right.iter())
        .map(|step| (step.leaf, step.face))
        .chain([
            (site.left_leaf, site.left_face),
            (site.right_leaf, site.right_face),
        ]);
    if site.kind == "trace" && cycle_faces.clone().any(|face| slit_faces.contains(&face)) {
        return "C1";
    }
    let connected_open = |index: usize| {
        fragments
            .get(index)
            .and_then(|fragment| fragment.geometry())
            .is_some_and(|geometry| {
                geometry.loops().len() == 1
                    && geometry
                        .loops()
                        .first()
                        .is_some_and(|loop_| loop_.len() >= 3)
            })
    };
    if !connected_open(site.left) || !connected_open(site.right) {
        return "C4";
    }
    let authored_count = |leaf: usize| {
        leaves
            .get(leaf)
            .map_or(0, |leaf| leaf.boundary().vertices().len())
    };
    let trace_with_authored_ids = site.kind == "trace"
        && site.cell.0 < authored_count(site.left_leaf) as u64
        && site.cell.1 < authored_count(site.left_leaf) as u64;
    let authored_with_shared_ids = site.kind == "authored"
        && (site.cell.0 >= authored_count(site.left_leaf) as u64
            || site.cell.1 >= authored_count(site.left_leaf) as u64);
    if trace_with_authored_ids || authored_with_shared_ids {
        return "C3";
    }
    if site.kind == "authored" {
        if let Some(midpoint) = cell_midpoint(fragments, site.cell) {
            let other = if site.left_leaf == 0 { 1 } else { 0 };
            let tau_in = truck_epistemics::Policy::default_construction().tau_in;
            if leaves
                .get(other)
                .is_some_and(|leaf| fan_distance_within(midpoint, leaf, tau_in).is_some())
            {
                return "C2";
            }
        }
    }
    "C5"
}

/// GM-3: the complete read-only measurement document for one realization row.
pub fn gm3_measure(leaves: &[LeafSolid], _raw_leaves: &[LeafSolid]) -> Result<String, String> {
    let tau_in = truck_epistemics::Policy::default_construction().tau_in;
    let contacts = nary_contact(leaves).map_err(|cause| format!("R2 refused: {cause:?}"))?;
    let upgraded = upgrade_contacts(leaves, &contacts);
    let fragments =
        nary_split(leaves, &upgraded).map_err(|cause| format!("R3 refused: {cause:?}"))?;
    let state = trace_state(leaves, contacts.pairs());
    let trace = trace_operands(leaves, contacts.pairs(), &state);
    let chains = slit_chains(leaves, contacts.pairs(), &state);
    let slit_rows = slit_census(leaves, &fragments, &chains);
    let conflict_census = nary_conflict_census(&fragments, leaves);
    let conflict = conflict_census.conflict.clone();
    let row = conflict
        .as_ref()
        .map(|site| classify_conflict(leaves, &fragments, site, &slit_rows));

    let mut map: BTreeMap<String, Json> = BTreeMap::new();
    map.insert("packet".to_string(), json!("GM-3"));
    map.insert("tau_in".to_string(), json!(tau_in));
    map.insert(
        "L1".to_string(),
        l1_section(leaves, &fragments, conflict.as_ref(), row),
    );
    map.insert("L2".to_string(), l2_section(&slit_rows));
    map.insert("L3".to_string(), l3_section(leaves, &slit_rows));
    map.insert(
        "L4".to_string(),
        l4_section(leaves, contacts.pairs(), &trace, &slit_rows),
    );
    map.insert(
        "L5".to_string(),
        l5_section(leaves, &fragments, &conflict_census),
    );
    Ok(Json::Object(map).render_document())
}

// ---------------------------------------------------------------------------
// GM-3B: edge/surface image measurement (read-only).
// ---------------------------------------------------------------------------

/// The fixed sample count of every GM-3B side/edge comparison.
const GM3B_SAMPLES: usize = 33;

/// The eight symmetries of the unit parameter square.
const D4_NAMES: [&str; 8] = [
    "id",
    "rot90",
    "rot180",
    "rot270",
    "reflect_u",
    "reflect_v",
    "transpose",
    "anti_transpose",
];

fn d4_apply(name: &str, point: [f64; 2]) -> [f64; 2] {
    match name {
        "rot90" => [1.0 - point[1], point[0]],
        "rot180" => [1.0 - point[0], 1.0 - point[1]],
        "rot270" => [point[1], 1.0 - point[0]],
        "reflect_u" => [1.0 - point[0], point[1]],
        "reflect_v" => [point[0], 1.0 - point[1]],
        "transpose" => [point[1], point[0]],
        "anti_transpose" => [1.0 - point[1], 1.0 - point[0]],
        _ => point,
    }
}

fn lerp2(a: [f64; 2], b: [f64; 2], t: f64) -> [f64; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

fn lerp3(a: Point, b: Point, t: f64) -> Point {
    add(a, scale(sub(b, a), t))
}

fn side_samples(surface: &NurbsSurface<Vector4>, lo: [f64; 2], hi: [f64; 2]) -> Option<Vec<Point>> {
    let mut out = Vec::with_capacity(GM3B_SAMPLES);
    for index in 0..GM3B_SAMPLES {
        let t = index as f64 / (GM3B_SAMPLES - 1) as f64;
        out.push(eval_surface(surface, lerp2(lo, hi, t))?);
    }
    Some(out)
}

fn edge_samples(lo: Point, hi: Point, squared: bool, offset: Point) -> Vec<Point> {
    (0..GM3B_SAMPLES)
        .map(|index| {
            let mut t = index as f64 / (GM3B_SAMPLES - 1) as f64;
            if squared {
                t *= t;
            }
            add(lerp3(lo, hi, t), offset)
        })
        .collect()
}

fn point_polyline_distance_3d(point: Point, polyline: &[Point]) -> Option<f64> {
    if polyline.len() < 2 {
        return None;
    }
    let mut best = f64::INFINITY;
    for index in 0..polyline.len() {
        let a = *polyline.get(index)?;
        let b = *polyline.get((index + 1) % polyline.len())?;
        best = best.min(point_segment_distance(point, a, b));
    }
    best.is_finite().then_some(best)
}

fn hausdorff_3d(left: &[Point], right: &[Point]) -> Option<f64> {
    let mut worst = 0.0f64;
    let mut any = false;
    for point in left {
        worst = worst.max(point_polyline_distance_3d(*point, right)?);
        any = true;
    }
    for point in right {
        worst = worst.max(point_polyline_distance_3d(*point, left)?);
        any = true;
    }
    any.then_some(worst)
}

fn gaps_from_samples(side: &[Point], edge: &[Point]) -> Option<(f64, f64)> {
    if side.len() != edge.len() || side.len() < 2 {
        return None;
    }
    let parametric = side
        .iter()
        .zip(edge.iter())
        .map(|(a, b)| distance(*a, *b))
        .fold(0.0f64, f64::max);
    let geometric = hausdorff_3d(side, edge)?;
    Some((parametric, geometric))
}

fn classify_e(parametric: f64, geometric: f64, tau_in: f64) -> &'static str {
    if geometric > tau_in {
        "E2"
    } else if parametric > tau_in {
        "E1"
    } else {
        "E0"
    }
}

type ChartPairClassification = (String, f64, bool, Vec<(String, f64)>);

fn classify_chart_pairs(
    loop_uv: &[[f64; 2]],
    targets: &[[f64; 2]],
) -> Option<ChartPairClassification> {
    if loop_uv.len() != targets.len() || loop_uv.len() < 3 {
        return None;
    }
    let mut scores: Vec<(String, f64)> = Vec::with_capacity(D4_NAMES.len());
    for name in D4_NAMES {
        let mut worst = 0.0f64;
        for (point, target) in loop_uv.iter().zip(targets.iter()) {
            let mapped = d4_apply(name, *point);
            let dx = mapped[0] - target[0];
            let dy = mapped[1] - target[1];
            worst = worst.max((dx * dx + dy * dy).sqrt());
        }
        scores.push((name.to_string(), worst));
    }
    scores.sort_by(|left, right| {
        left.1
            .partial_cmp(&right.1)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let best = scores.first()?.clone();
    let second = scores.get(1).map_or(f64::INFINITY, |score| score.1);
    let ambiguous = second <= 2.0 * best.1;
    Some((best.0, best.1, ambiguous, scores))
}

fn surface_corner_targets(
    boundary: &LeafBoundary,
    loop_vertices: &[usize],
    surface: &NurbsSurface<Vector4>,
) -> Option<Vec<[f64; 2]>> {
    if loop_vertices.len() != 4 {
        return None;
    }
    let corners = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    let mut corner_points: Vec<Option<Point>> = Vec::with_capacity(corners.len());
    for corner in corners {
        corner_points.push(eval_surface(surface, corner));
    }
    let mut out = Vec::with_capacity(loop_vertices.len());
    for &vertex in loop_vertices {
        let authored = boundary.vertices().get(vertex)?;
        let mut best: Option<(f64, [f64; 2])> = None;
        for (index, point) in corner_points.iter().enumerate() {
            let Some(point) = point else {
                continue;
            };
            let gap = distance(*authored, *point);
            if best.is_none_or(|(current, _)| gap < current) {
                best = Some((gap, *corners.get(index)?));
            }
        }
        out.push(best?.1);
    }
    Some(out)
}

pub(crate) struct FaceChart {
    pub(crate) leaf: usize,
    pub(crate) face: u32,
    pub(crate) loop_uv: Vec<[f64; 2]>,
    pub(crate) loop_vertices: Vec<usize>,
    pub(crate) loop_points: Vec<Point>,
    pub(crate) surface_corners: Vec<[f64; 2]>,
    pub(crate) surface: NurbsSurface<Vector4>,
    pub(crate) chart_relation: String,
    pub(crate) chart_residual: f64,
    pub(crate) chart_ambiguous: bool,
    pub(crate) chart_scores: Vec<(String, f64)>,
}

pub(crate) fn face_chart(leaves: &[LeafSolid], key: (usize, u32)) -> Option<FaceChart> {
    let leaf = leaves.get(key.0)?;
    let face = leaf.boundary().faces().get(key.1 as usize)?;
    let loop_uv = face_uv(leaf.boundary(), face)?;
    let loop_vertices = face.loop_().to_vec();
    if loop_uv.len() != loop_vertices.len() || loop_vertices.len() != 4 {
        return None;
    }
    let mut loop_points = Vec::with_capacity(loop_vertices.len());
    for vertex in &loop_vertices {
        loop_points.push(*leaf.boundary().vertices().get(*vertex)?);
    }
    let surface = surface_of(leaves, key)?;
    let targets = surface_corner_targets(leaf.boundary(), &loop_vertices, &surface)?;
    let (chart_relation, chart_residual, chart_ambiguous, chart_scores) =
        classify_chart_pairs(&loop_uv, &targets)?;
    Some(FaceChart {
        leaf: key.0,
        face: key.1,
        loop_uv,
        loop_vertices,
        loop_points,
        surface_corners: targets,
        surface,
        chart_relation,
        chart_residual,
        chart_ambiguous,
        chart_scores,
    })
}

fn nearest_side_uv(chart: &FaceChart, uv: [f64; 2]) -> Option<(usize, f64)> {
    let count = chart.loop_uv.len();
    let mut best: Option<(usize, f64)> = None;
    for index in 0..count {
        let a = *chart.loop_uv.get(index)?;
        let b = *chart.loop_uv.get((index + 1) % count)?;
        let gap = point_segment_distance_2d(a, b, uv);
        if best.is_none_or(|(_, current)| gap < current) {
            best = Some((index, gap));
        }
    }
    best
}

fn nearest_side_model(chart: &FaceChart, model: Point) -> Option<(usize, f64)> {
    let count = chart.loop_points.len();
    let mut best: Option<(usize, f64)> = None;
    for index in 0..count {
        let a = *chart.loop_points.get(index)?;
        let b = *chart.loop_points.get((index + 1) % count)?;
        let gap = point_segment_distance(model, a, b);
        if best.is_none_or(|(_, current)| gap < current) {
            best = Some((index, gap));
        }
    }
    best
}

/// The four sides of the surface parameter square, in the order
/// `(0,0)-(1,0)`, `(1,0)-(1,1)`, `(1,1)-(0,1)`, `(0,1)-(0,0)`.
const SURFACE_SIDES: [([f64; 2], [f64; 2]); 4] = [
    ([0.0, 0.0], [1.0, 0.0]),
    ([1.0, 0.0], [1.0, 1.0]),
    ([1.0, 1.0], [0.0, 1.0]),
    ([0.0, 1.0], [0.0, 0.0]),
];

fn nearest_surface_side(uv: [f64; 2]) -> (usize, f64) {
    let mut best = (0usize, f64::INFINITY);
    for (index, (a, b)) in SURFACE_SIDES.iter().enumerate() {
        let gap = point_segment_distance_2d(*a, *b, uv);
        if gap < best.1 {
            best = (index, gap);
        }
    }
    best
}

fn same_uv(a: [f64; 2], b: [f64; 2]) -> bool {
    const UV_EPS: f64 = 1.0e-12;
    (a[0] - b[0]).abs() <= UV_EPS && (a[1] - b[1]).abs() <= UV_EPS
}

/// The surface side that carries this authored loop side, under the face's
/// recorded D4 corner relation. `None` when the corner targets do not form a
/// side of the surface square.
fn surface_side_for_loop_side(chart: &FaceChart, loop_side: usize) -> Option<usize> {
    let count = chart.surface_corners.len();
    let from = *chart.surface_corners.get(loop_side)?;
    let to = *chart.surface_corners.get((loop_side + 1) % count)?;
    for (index, (a, b)) in SURFACE_SIDES.iter().enumerate() {
        if (same_uv(from, *a) && same_uv(to, *b)) || (same_uv(from, *b) && same_uv(to, *a)) {
            return Some(index);
        }
    }
    None
}

/// The authored loop side that trims a surface side, under the recorded D4
/// corner relation.
fn loop_side_for_surface_side(chart: &FaceChart, surface_side: usize) -> Option<usize> {
    let (a, b) = *SURFACE_SIDES.get(surface_side)?;
    let count = chart.loop_uv.len();
    for loop_side in 0..count {
        let from = *chart.surface_corners.get(loop_side)?;
        let to = *chart.surface_corners.get((loop_side + 1) % count)?;
        if (same_uv(from, a) && same_uv(to, b)) || (same_uv(from, b) && same_uv(to, a)) {
            return Some(loop_side);
        }
    }
    None
}

struct SideImage {
    surface_side: usize,
    loop_side: usize,
    uv_lo: [f64; 2],
    uv_hi: [f64; 2],
    edge_lo: usize,
    edge_hi: usize,
    parametric_gap: f64,
    geometric_gap: f64,
    bin: &'static str,
    raw_uv_lo: [f64; 2],
    raw_uv_hi: [f64; 2],
    raw_parametric_gap: f64,
    raw_geometric_gap: f64,
    raw_bin: &'static str,
}

fn side_image(chart: &FaceChart, loop_side: usize, tau_in: f64) -> Option<SideImage> {
    let count = chart.loop_uv.len();
    if loop_side >= count {
        return None;
    }
    let surface_side = surface_side_for_loop_side(chart, loop_side)?;
    let uv_lo = *chart.surface_corners.get(loop_side)?;
    let uv_hi = *chart.surface_corners.get((loop_side + 1) % count)?;
    let edge_lo = *chart.loop_vertices.get(loop_side)?;
    let edge_hi = *chart.loop_vertices.get((loop_side + 1) % count)?;
    let a = *chart.loop_points.get(loop_side)?;
    let b = *chart.loop_points.get((loop_side + 1) % count)?;
    let side_points = side_samples(&chart.surface, uv_lo, uv_hi)?;
    let edge_points = edge_samples(a, b, false, [0.0, 0.0, 0.0]);
    let (parametric_gap, geometric_gap) = gaps_from_samples(&side_points, &edge_points)?;

    let raw_uv_lo = *chart.loop_uv.get(loop_side)?;
    let raw_uv_hi = *chart.loop_uv.get((loop_side + 1) % count)?;
    let raw_side_points = side_samples(&chart.surface, raw_uv_lo, raw_uv_hi)?;
    let (raw_parametric_gap, raw_geometric_gap) =
        gaps_from_samples(&raw_side_points, &edge_points)?;

    Some(SideImage {
        surface_side,
        loop_side,
        uv_lo,
        uv_hi,
        edge_lo,
        edge_hi,
        parametric_gap,
        geometric_gap,
        bin: classify_e(parametric_gap, geometric_gap, tau_in),
        raw_uv_lo,
        raw_uv_hi,
        raw_parametric_gap,
        raw_geometric_gap,
        raw_bin: classify_e(raw_parametric_gap, raw_geometric_gap, tau_in),
    })
}

fn side_image_json(image: &SideImage, tau_in: f64) -> Json {
    json!({
        "surface_side": image.surface_side,
        "loop_side": image.loop_side,
        "uv_lo": image.uv_lo,
        "uv_hi": image.uv_hi,
        "edge_lo": image.edge_lo,
        "edge_hi": image.edge_hi,
        "parametric_gap": image.parametric_gap,
        "geometric_gap": image.geometric_gap,
        "parametric_gap_tau": image.parametric_gap / tau_in,
        "geometric_gap_tau": image.geometric_gap / tau_in,
        "bin": image.bin,
        "raw_uv_lo": image.raw_uv_lo,
        "raw_uv_hi": image.raw_uv_hi,
        "raw_parametric_gap": image.raw_parametric_gap,
        "raw_geometric_gap": image.raw_geometric_gap,
        "raw_bin": image.raw_bin,
    })
}

fn l1_face_json(chart: &FaceChart, tau_in: f64) -> Json {
    let mut images: Vec<SideImage> = (0..chart.loop_uv.len())
        .filter_map(|loop_side| side_image(chart, loop_side, tau_in))
        .collect();
    images.sort_by_key(|image| image.surface_side);
    let sides: Vec<Json> = images
        .iter()
        .map(|image| side_image_json(image, tau_in))
        .collect();
    json!({
        "leaf": chart.leaf,
        "face": chart.face,
        "chart_relation": chart.chart_relation.clone(),
        "chart_residual": chart.chart_residual,
        "chart_ambiguous": chart.chart_ambiguous,
        "chart_scores": chart.chart_scores.iter().map(|(name, score)| json!({
            "element": name.clone(),
            "residual": *score,
        })).collect::<Vec<Json>>(),
        "sides": sides,
    })
}

fn edge_incidence(
    leaves: &[LeafSolid],
    leaf_index: usize,
    lo: usize,
    hi: usize,
) -> Vec<(u32, usize)> {
    let Some(leaf) = leaves.get(leaf_index) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (face_index, face) in leaf.boundary().faces().iter().enumerate() {
        let loop_ = face.loop_();
        for side in 0..loop_.len() {
            let (Some(&a), Some(&b)) = (loop_.get(side), loop_.get((side + 1) % loop_.len()))
            else {
                continue;
            };
            if (a == lo && b == hi) || (a == hi && b == lo) {
                out.push((face_index as u32, side));
            }
        }
    }
    out
}

fn edge_images_json(
    leaves: &[LeafSolid],
    leaf_index: usize,
    lo: usize,
    hi: usize,
    tau_in: f64,
) -> Json {
    let mut faces: Vec<Json> = Vec::new();
    for (face, side) in edge_incidence(leaves, leaf_index, lo, hi) {
        let Some(chart) = face_chart(leaves, (leaf_index, face)) else {
            continue;
        };
        let Some(image) = side_image(&chart, side, tau_in) else {
            continue;
        };
        faces.push(json!({
            "face": face,
            "side": side,
            "chart_relation": chart.chart_relation.clone(),
            "chart_residual": chart.chart_residual,
            "chart_ambiguous": chart.chart_ambiguous,
            "image": side_image_json(&image, tau_in),
        }));
    }
    json!({
        "leaf": leaf_index,
        "edge_lo": lo,
        "edge_hi": hi,
        "faces": faces,
    })
}

fn l1_section_gm3b(leaves: &[LeafSolid], rows: &[SlitChainCensus], tau_in: f64) -> Json {
    let mut faces: Vec<(usize, u32)> = rows.iter().map(|row| (row.leaf, row.face)).collect();
    faces.sort_unstable();
    faces.dedup();
    let face_items: Vec<Json> = faces
        .iter()
        .filter_map(|key| face_chart(leaves, *key))
        .map(|chart| l1_face_json(&chart, tau_in))
        .collect();

    let primary = rows
        .iter()
        .find(|row| row.face == 140)
        .and_then(|row| row.ends.get(1))
        .and_then(|end| end.seed)
        .map_or((1, 182, 183), |seed| (seed.0, seed.1, seed.2));
    let mirror = rows
        .iter()
        .find(|row| row.face == 153)
        .and_then(|row| row.ends.get(1))
        .and_then(|end| end.seed)
        .map_or((1, 195, 196), |seed| (seed.0, seed.1, seed.2));

    json!({
        "faces": face_items,
        "primary_edge": {
            "leaf": primary.0,
            "edge_lo": primary.1,
            "edge_hi": primary.2,
            "images": edge_images_json(leaves, primary.0, primary.1, primary.2, tau_in),
        },
        "mirror_edge": {
            "leaf": mirror.0,
            "edge_lo": mirror.1,
            "edge_hi": mirror.2,
            "images": edge_images_json(leaves, mirror.0, mirror.1, mirror.2, tau_in),
        },
    })
}

fn dcel_vertex_for(
    dcel: &[SlitDcelVertex],
    key: (usize, u32),
    id: u64,
    uv: [f64; 2],
) -> Option<&SlitDcelVertex> {
    let mut exact = None;
    let mut nearest: Option<(&SlitDcelVertex, f64)> = None;
    for vertex in dcel {
        if vertex.leaf != key.0 || vertex.face != key.1 {
            continue;
        }
        if vertex.id == id {
            exact = Some(vertex);
            break;
        }
        let dx = vertex.uv[0] - uv[0];
        let dy = vertex.uv[1] - uv[1];
        let gap = (dx * dx + dy * dy).sqrt();
        if nearest.is_none_or(|(_, current)| gap < current) {
            nearest = Some((vertex, gap));
        }
    }
    exact.or_else(|| {
        nearest
            .filter(|(_, gap)| *gap <= POINT_TOL)
            .map(|(vertex, _)| vertex)
    })
}

fn classify_v(
    degree: Option<usize>,
    nearest_model: Option<f64>,
    on_uv: bool,
    tau_in: f64,
) -> &'static str {
    match degree {
        Some(1) => {
            if nearest_model.is_some_and(|gap| gap <= tau_in) {
                "near_trim"
            } else {
                "free"
            }
        }
        Some(value) if value >= 3 => {
            if on_uv || nearest_model.is_some_and(|gap| gap <= tau_in) {
                "on_trim"
            } else {
                "V-OUT"
            }
        }
        _ => "V-OUT",
    }
}

struct EndImage {
    e: &'static str,
    e3: String,
    v: &'static str,
    v_boundary_inclusive: &'static str,
    degree: Option<usize>,
    arc_degree: Option<usize>,
    surface_side: Option<usize>,
    loop_side: Option<usize>,
    side_distance_uv: Option<f64>,
    side_distance_model: Option<f64>,
    nearest_uv: Option<(usize, f64)>,
    nearest_model: Option<(usize, f64)>,
    id_in_trim: bool,
    parametric_gap: Option<f64>,
    geometric_gap: Option<f64>,
    raw_parametric_gap: Option<f64>,
    raw_geometric_gap: Option<f64>,
    raw_bin: Option<&'static str>,
    matched_id: Option<u64>,
    matched_index: Option<usize>,
    matched_uv: Option<[f64; 2]>,
    matched_model: Option<Point>,
    arc_incident: Option<bool>,
    arc_end: Option<bool>,
    incident_arcs: Option<usize>,
    incident_boundaries: Option<usize>,
    incident_edges: Vec<Json>,
}

fn end_image(
    leaves: &[LeafSolid],
    dcel: &[SlitDcelVertex],
    key: (usize, u32),
    uv: [f64; 2],
    model: Point,
    id: u64,
    tau_in: f64,
) -> EndImage {
    let chart = face_chart(leaves, key);
    let nearest_uv = chart.as_ref().and_then(|chart| nearest_side_uv(chart, uv));
    let nearest_model = chart
        .as_ref()
        .and_then(|chart| nearest_side_model(chart, model));
    let (surface_side, _) = nearest_surface_side(uv);
    let loop_side = chart
        .as_ref()
        .and_then(|chart| loop_side_for_surface_side(chart, surface_side));
    let image = match (&chart, loop_side) {
        (Some(chart), Some(loop_side)) => side_image(chart, loop_side, tau_in),
        _ => None,
    };
    let e = image.as_ref().map_or("E-OUT", |image| image.bin);
    let e3 = match &chart {
        Some(chart) if chart.chart_ambiguous => "AMBIG".to_string(),
        Some(chart) => chart.chart_relation.clone(),
        None => "AMBIG".to_string(),
    };
    let vertex = dcel_vertex_for(dcel, key, id, uv);
    let degree = vertex.map(|vertex| vertex.degree);
    let side_distance_uv = nearest_uv.map(|(_, gap)| gap);
    let side_distance_model = nearest_model.map(|(_, gap)| gap);
    let on_uv = side_distance_uv.is_some_and(|gap| gap <= POINT_TOL);
    let id_in_trim = leaves
        .get(key.0)
        .and_then(|leaf| leaf.boundary().faces().get(key.1 as usize))
        .is_some_and(|face| face.loop_().iter().any(|vertex| *vertex as u64 == id));
    let incident_arcs = vertex.map(|vertex| {
        vertex
            .incident
            .iter()
            .filter(|edge| edge.arc.is_some())
            .count()
    });
    let incident_boundaries = vertex.map(|vertex| {
        vertex
            .incident
            .iter()
            .filter(|edge| edge.arc.is_none())
            .count()
    });
    let incident_edges = vertex
        .map(|vertex| {
            vertex
                .incident
                .iter()
                .map(|edge| {
                    json!({
                        "from": edge.from,
                        "to": edge.to,
                        "arc": edge.arc,
                        "segment": edge.segment,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    EndImage {
        e,
        e3,
        v: classify_v(incident_arcs, side_distance_model, on_uv, tau_in),
        v_boundary_inclusive: classify_v(degree, side_distance_model, on_uv, tau_in),
        degree,
        arc_degree: incident_arcs,
        surface_side: Some(surface_side),
        loop_side,
        side_distance_uv,
        side_distance_model,
        nearest_uv,
        nearest_model,
        id_in_trim,
        parametric_gap: image.as_ref().map(|image| image.parametric_gap),
        geometric_gap: image.as_ref().map(|image| image.geometric_gap),
        raw_parametric_gap: image.as_ref().map(|image| image.raw_parametric_gap),
        raw_geometric_gap: image.as_ref().map(|image| image.raw_geometric_gap),
        raw_bin: image.as_ref().map(|image| image.raw_bin),
        matched_id: vertex.map(|vertex| vertex.id),
        matched_index: vertex.map(|vertex| vertex.index),
        matched_uv: vertex.map(|vertex| vertex.uv),
        matched_model: vertex.map(|vertex| vertex.model),
        arc_incident: vertex.map(|vertex| vertex.arc_incident),
        arc_end: vertex.map(|vertex| vertex.arc_end),
        incident_arcs,
        incident_boundaries,
        incident_edges,
    }
}

fn end_image_json(image: &EndImage, tau_in: f64) -> Json {
    json!({
        "E": image.e,
        "E3": image.e3.clone(),
        "V": image.v,
        "triple": format!("{}|{}|{}", image.e, image.e3, image.v),
        "V_boundary_inclusive": image.v_boundary_inclusive,
        "triple_boundary_inclusive": format!(
            "{}|{}|{}",
            image.e, image.e3, image.v_boundary_inclusive
        ),
        "degree": image.degree,
        "dcel_degree": image.degree,
        "arc_degree": image.arc_degree,
        "surface_side": image.surface_side,
        "loop_side": image.loop_side,
        "side_distance_uv": image.side_distance_uv,
        "side_distance_model": image.side_distance_model,
        "nearest_uv_side": image.nearest_uv.map(|(side, _)| side),
        "nearest_uv_distance": image.nearest_uv.map(|(_, gap)| gap),
        "nearest_model_side": image.nearest_model.map(|(side, _)| side),
        "nearest_model_distance": image.nearest_model.map(|(_, gap)| gap),
        "id_in_trim_loop": image.id_in_trim,
        "parametric_gap": image.parametric_gap,
        "geometric_gap": image.geometric_gap,
        "parametric_gap_tau": image.parametric_gap.map(|gap| gap / tau_in),
        "geometric_gap_tau": image.geometric_gap.map(|gap| gap / tau_in),
        "raw_parametric_gap": image.raw_parametric_gap,
        "raw_geometric_gap": image.raw_geometric_gap,
        "raw_bin": image.raw_bin,
        "matched_id": image.matched_id,
        "matched_index": image.matched_index,
        "matched_uv": image.matched_uv,
        "matched_model": image.matched_model,
        "arc_incident": image.arc_incident,
        "arc_end": image.arc_end,
        "incident_arc_edges": image.incident_arcs,
        "incident_boundary_edges": image.incident_boundaries,
        "incident_edges": image.incident_edges.clone(),
    })
}

fn l2_section_gm3b(
    leaves: &[LeafSolid],
    rows: &[SlitChainCensus],
    dcel: &[SlitDcelVertex],
    tau_in: f64,
) -> Json {
    let mut triples: Vec<Json> = Vec::new();
    for row in rows {
        for (slot, end) in row.ends.iter().enumerate() {
            let on_uv = end.side_distance_uv.is_some_and(|gap| gap <= POINT_TOL);
            if !on_uv {
                continue;
            }
            let image = end_image(
                leaves,
                dcel,
                (row.leaf, row.face),
                end.uv,
                end.model,
                end.arc_id,
                tau_in,
            );
            triples.push(json!({
                "leaf": row.leaf,
                "face": row.face,
                "end": slot,
                "arc_id": end.arc_id,
                "uv": end.uv,
                "model": end.model,
                "seed": end.seed.map(|seed| json!({
                    "edge_leaf": seed.0,
                    "edge_lo": seed.1,
                    "edge_hi": seed.2,
                    "other_leaf": seed.3,
                    "other_face": seed.4,
                    "root": seed.5,
                })),
                "gm3_side_distance_uv": end.side_distance_uv,
                "gm3_side_distance_model": end.side_distance_model,
                "image": end_image_json(&image, tau_in),
            }));
        }
    }
    let count = triples.len();
    json!({
        "triples": triples,
        "count": count,
    })
}

fn tau_bin(units: f64) -> String {
    let edges = [0.0, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 64.0, 256.0];
    if !units.is_finite() {
        return "non_finite".to_string();
    }
    for (&lo, &hi) in edges.iter().zip(edges.iter().skip(1)) {
        if units < hi {
            return format!("{lo:.2}..{hi:.2}");
        }
    }
    ">=256.00".to_string()
}

fn l3_section_gm3b(leaves: &[LeafSolid], dcel: &[SlitDcelVertex], tau_in: f64) -> Json {
    let mut triples: Vec<Json> = Vec::new();
    let mut histogram: BTreeMap<String, usize> = BTreeMap::new();
    let mut histogram_boundary_inclusive: BTreeMap<String, usize> = BTreeMap::new();
    let mut parametric_histogram: BTreeMap<String, usize> = BTreeMap::new();
    let mut geometric_histogram: BTreeMap<String, usize> = BTreeMap::new();
    let mut arc_degree_histogram: BTreeMap<String, usize> = BTreeMap::new();
    let mut bad_faces: BTreeSet<(usize, u32)> = BTreeSet::new();
    let mut e2_faces: BTreeSet<(usize, u32)> = BTreeSet::new();
    let mut e3_faces: BTreeSet<(usize, u32)> = BTreeSet::new();
    let mut free_faces: BTreeSet<(usize, u32)> = BTreeSet::new();
    let mut chosen: BTreeMap<(usize, u32, u64), &SlitDcelVertex> = BTreeMap::new();
    for vertex in dcel {
        if !vertex.arc_end {
            continue;
        }
        chosen
            .entry((vertex.leaf, vertex.face, vertex.id))
            .or_insert(vertex);
    }
    for vertex in chosen.values() {
        let Some(chart) = face_chart(leaves, (vertex.leaf, vertex.face)) else {
            continue;
        };
        let Some((side, side_gap)) = nearest_side_uv(&chart, vertex.uv) else {
            continue;
        };
        if side_gap > POINT_TOL {
            continue;
        }
        let image = end_image(
            leaves,
            dcel,
            (vertex.leaf, vertex.face),
            vertex.uv,
            vertex.model,
            vertex.id,
            tau_in,
        );
        let _ = side;
        *histogram
            .entry(format!("{}|{}|{}", image.e, image.e3, image.v))
            .or_insert(0) += 1;
        *histogram_boundary_inclusive
            .entry(format!(
                "{}|{}|{}",
                image.e, image.e3, image.v_boundary_inclusive
            ))
            .or_insert(0) += 1;
        if let Some(gap) = image.parametric_gap {
            *parametric_histogram
                .entry(tau_bin(gap / tau_in))
                .or_insert(0) += 1;
        }
        if let Some(gap) = image.geometric_gap {
            *geometric_histogram
                .entry(tau_bin(gap / tau_in))
                .or_insert(0) += 1;
        }
        let arc_degree = image.arc_degree;
        *arc_degree_histogram
            .entry(arc_degree.map_or("none".to_string(), |value| value.to_string()))
            .or_insert(0) += 1;
        if image.e == "E2" {
            e2_faces.insert((vertex.leaf, vertex.face));
        }
        if image.e3 != "id" {
            e3_faces.insert((vertex.leaf, vertex.face));
        }
        if image.v == "free" {
            free_faces.insert((vertex.leaf, vertex.face));
        }
        if image.e == "E2" || image.e3 != "id" || image.v == "free" {
            bad_faces.insert((vertex.leaf, vertex.face));
        }
        triples.push(json!({
            "leaf": vertex.leaf,
            "face": vertex.face,
            "arc_id": vertex.id,
            "uv": vertex.uv,
            "model": vertex.model,
            "image": end_image_json(&image, tau_in),
        }));
    }
    let face_list = |faces: &BTreeSet<(usize, u32)>| {
        faces
            .iter()
            .map(|(leaf, face)| json!({"leaf": *leaf, "face": *face}))
            .collect::<Vec<Json>>()
    };
    json!({
        "count": triples.len(),
        "histogram": histogram,
        "histogram_boundary_inclusive": histogram_boundary_inclusive,
        "arc_degree_histogram": arc_degree_histogram,
        "parametric_gap_tau_histogram": parametric_histogram,
        "geometric_gap_tau_histogram": geometric_histogram,
        "faces_with_E2": face_list(&e2_faces),
        "faces_with_E3": face_list(&e3_faces),
        "faces_with_free": face_list(&free_faces),
        "faces_with_E2_E3_or_free": face_list(&bad_faces),
        "triples": triples,
    })
}

fn synthetic_unit_surface() -> NurbsSurface<Vector4> {
    let homogeneous = |x: f64, y: f64, z: f64| Vector4::new(x, y, z, 1.0);
    let control = vec![
        vec![homogeneous(0.0, 0.0, 0.0), homogeneous(0.0, 1.0, 0.0)],
        vec![homogeneous(1.0, 0.0, 0.0), homogeneous(1.0, 1.0, 0.0)],
    ];
    NurbsSurface::new(BSplineSurface::new(
        (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
        control,
    ))
}

fn l4_controls(tau_in: f64) -> (Json, bool) {
    let surface = synthetic_unit_surface();
    let uv_lo = [0.0, 0.0];
    let uv_hi = [1.0, 0.0];
    let edge_lo = [0.0, 0.0, 0.0];
    let edge_hi = [1.0, 0.0, 0.0];
    let canonical_loop = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];

    let measure = |squared: bool, offset: Point| -> Option<(f64, f64)> {
        let side = side_samples(&surface, uv_lo, uv_hi)?;
        let edge = edge_samples(edge_lo, edge_hi, squared, offset);
        gaps_from_samples(&side, &edge)
    };

    let mut controls: Vec<Json> = Vec::new();
    let mut all_pass = true;

    let mut push = |name: &str, expected: &str, actual: &str, measure: Json, extra: Json| {
        let pass = expected == actual;
        if !pass {
            all_pass = false;
        }
        controls.push(json!({
            "control": name,
            "expected": expected,
            "actual": actual,
            "pass": pass,
            "measure": measure,
            "extra": extra,
        }));
    };

    let (parametric, geometric) = measure(false, [0.0, 0.0, 0.0]).unwrap_or((f64::NAN, f64::NAN));
    let actual = classify_e(parametric, geometric, tau_in);
    push(
        "E0",
        "E0",
        actual,
        json!({
            "parametric_gap": parametric,
            "geometric_gap": geometric,
            "parametric_gap_tau": parametric / tau_in,
            "geometric_gap_tau": geometric / tau_in,
        }),
        Json::Null,
    );

    let (parametric, geometric) = measure(true, [0.0, 0.0, 0.0]).unwrap_or((f64::NAN, f64::NAN));
    let actual = classify_e(parametric, geometric, tau_in);
    push(
        "E1",
        "E1",
        actual,
        json!({
            "parametric_gap": parametric,
            "geometric_gap": geometric,
            "parametric_gap_tau": parametric / tau_in,
            "geometric_gap_tau": geometric / tau_in,
        }),
        Json::Null,
    );

    let (parametric, geometric) = measure(false, [0.0, 0.0, 0.5]).unwrap_or((f64::NAN, f64::NAN));
    let actual = classify_e(parametric, geometric, tau_in);
    push(
        "E2",
        "E2",
        actual,
        json!({
            "parametric_gap": parametric,
            "geometric_gap": geometric,
            "parametric_gap_tau": parametric / tau_in,
            "geometric_gap_tau": geometric / tau_in,
        }),
        Json::Null,
    );

    let transposed_loop = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];
    let chart = classify_chart_pairs(&transposed_loop, &canonical_loop);
    let (relation, residual, ambiguous) = chart.as_ref().map_or(
        ("none", f64::NAN, true),
        |(name, residual, ambiguous, _)| (name.as_str(), *residual, *ambiguous),
    );
    let actual = if ambiguous { "AMBIG" } else { relation };
    push(
        "E3",
        "transpose",
        actual,
        json!({"chart_residual": residual}),
        json!({
            "relation": relation,
            "ambiguous": ambiguous,
        }),
    );

    (
        json!({
            "controls": controls,
            "all_pass": all_pass,
            "note": "known-answer controls; any misbin stops the GM-3B claim",
        }),
        all_pass,
    )
}

/// GM-3B: the edge/surface image measurement document for one realization row.
pub fn gm3b_measure(leaves: &[LeafSolid], _raw_leaves: &[LeafSolid]) -> Result<String, String> {
    let tau_in = truck_epistemics::Policy::default_construction().tau_in;
    let contacts = nary_contact(leaves).map_err(|cause| format!("R2 refused: {cause:?}"))?;
    let upgraded = upgrade_contacts(leaves, &contacts);
    let fragments =
        nary_split(leaves, &upgraded).map_err(|cause| format!("R3 refused: {cause:?}"))?;
    let state = trace_state(leaves, contacts.pairs());
    let chains = slit_chains(leaves, contacts.pairs(), &state);
    let rows = slit_census(leaves, &fragments, &chains);
    let dcel = slit_dcel_vertices(leaves, contacts.pairs(), &state);
    let (l4, controls_pass) = l4_controls(tau_in);
    let mut map: BTreeMap<String, Json> = BTreeMap::new();
    map.insert("packet".to_string(), json!("GM-3B"));
    map.insert("tau_in".to_string(), json!(tau_in));
    map.insert("L1".to_string(), l1_section_gm3b(leaves, &rows, tau_in));
    map.insert(
        "L2".to_string(),
        l2_section_gm3b(leaves, &rows, &dcel, tau_in),
    );
    map.insert("L3".to_string(), l3_section_gm3b(leaves, &dcel, tau_in));
    map.insert("L4".to_string(), l4);
    map.insert("controls_pass".to_string(), json!(controls_pass));
    Ok(Json::Object(map).render_document())
}

// ---------------------------------------------------------------------------
// GM-4: R4 graph and BFS assignment record (read-only).
// ---------------------------------------------------------------------------

/// One adjacency edge of the production R4 fragment graph.
#[derive(Clone, Debug, PartialEq)]
pub struct Gm4R4Edge {
    /// The fragment whose adjacency list carries the edge.
    pub fragment: usize,
    /// The neighbour fragment.
    pub neighbor: usize,
    /// The 1-cell kind (`authored` or `trace`).
    pub kind: &'static str,
    /// The undirected 1-cell identity `(lo, hi)` with `lo < hi`.
    pub cell: (u64, u64),
    /// The recorded `CellSegmentSource` of the edge (after the float relabel).
    pub source: &'static str,
}

/// One certified seed of the production R4 seed rule.
#[derive(Clone, Debug, PartialEq)]
pub struct Gm4R4Seed {
    /// The seeded fragment.
    pub fragment: usize,
    /// The side bit seeded to `false`.
    pub bit: usize,
}

/// One bit assigned by the BFS propagation, with the fragment and edge that
/// first set it (`from` is `None` for a seed).
#[derive(Clone, Debug, PartialEq)]
pub struct Gm4R4Assignment {
    /// The fragment that received the bit.
    pub fragment: usize,
    /// The side bit.
    pub bit: usize,
    /// The fragment the bit propagated from (`None` for a seed).
    pub from: Option<usize>,
    /// The crossed 1-cell (`None` for a seed).
    pub cell: Option<(u64, u64)>,
    /// The crossed 1-cell kind (`None` for a seed).
    pub kind: Option<&'static str>,
}

/// The production R4 graph, its seeds, and the BFS assignment record.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gm4R4Graph {
    /// Every adjacency entry of `fragment_graph`.
    pub edges: Vec<Gm4R4Edge>,
    /// Every certified seed.
    pub seeds: Vec<Gm4R4Seed>,
    /// Every bit assignment in first-set order.
    pub assignments: Vec<Gm4R4Assignment>,
}

fn gm4_source_label(source: CellSegmentSource) -> &'static str {
    match source {
        CellSegmentSource::Trace => "trace",
        CellSegmentSource::FaceBoundary => "face_boundary",
        CellSegmentSource::Cut => "cut",
    }
}

/// Read-only: the production R4 adjacency, seeds, and BFS assignment record.
pub fn gm4_r4_graph(fragments: &Fragments, leaves: &[LeafSolid]) -> Gm4R4Graph {
    let leaf_count = leaves.len();
    let mut owners: Vec<usize> = Vec::with_capacity(fragments.len());
    for fragment in fragments.fragments() {
        owners.push(
            fragment
                .geometry()
                .map_or(0, |geometry| geometry.provenance().leaf()),
        );
    }
    let (adjacency, _authored, _trace, _unpaired) = fragment_graph(fragments);
    let mut source_of: BTreeMap<(usize, u64, u64), CellSegmentSource> = BTreeMap::new();
    for fragment in fragments.fragments() {
        let Some(geometry) = fragment.geometry() else {
            continue;
        };
        let owner = geometry.provenance().leaf();
        for ((from, to), source) in geometry
            .edges()
            .into_iter()
            .zip(geometry.edge_sources().iter().copied())
        {
            if from == to {
                continue;
            }
            let key = if from < to {
                (owner, from, to)
            } else {
                (owner, to, from)
            };
            source_of.entry(key).or_insert(source);
        }
    }
    let mut out = Gm4R4Graph::default();
    for (fragment, edges) in adjacency.iter().enumerate() {
        for &(neighbor, kind, cell, _) in edges {
            let owner = owners.get(fragment).copied().unwrap_or(0);
            let source = source_of
                .get(&(owner, cell.0, cell.1))
                .copied()
                .unwrap_or(CellSegmentSource::FaceBoundary);
            out.edges.push(Gm4R4Edge {
                fragment,
                neighbor,
                kind: kind.label(),
                cell,
                source: gm4_source_label(source),
            });
        }
    }
    out.edges.sort_by_key(|edge| {
        (
            edge.fragment,
            edge.neighbor,
            edge.cell.0,
            edge.cell.1,
            edge.kind,
        )
    });

    let enclosures: Vec<Option<[[f64; 3]; 2]>> = leaves.iter().map(leaf_enclosure).collect();
    let components = fragment_components(&owners, &adjacency, leaf_count);
    let mut labels: Vec<Vec<Option<bool>>> = Vec::with_capacity(fragments.len());
    for owner in &owners {
        let mut bits = vec![None; leaf_count];
        if let Some(bit) = bits.get_mut(*owner) {
            *bit = Some(true);
        }
        labels.push(bits);
    }
    for (component_index, component) in components.iter().enumerate() {
        let Some(&first) = component.first() else {
            continue;
        };
        let owner = owners.get(first).copied().unwrap_or(0);
        for other in 0..leaf_count {
            if other == owner {
                continue;
            }
            let Some(enclosure) = enclosures.get(other).copied().flatten() else {
                continue;
            };
            let mut chosen = None;
            for &fragment in component {
                let Some(geometry) = fragments
                    .get(fragment)
                    .and_then(|fragment| fragment.geometry())
                else {
                    continue;
                };
                let face = geometry.provenance().face() as usize;
                let Some(own) = leaves
                    .get(owner)
                    .and_then(|leaf| leaf.boundary().face_bbox(face))
                else {
                    continue;
                };
                if disjoint_enclosures(own, enclosure) {
                    chosen = Some(fragment);
                    break;
                }
            }
            let Some(fragment) = chosen else {
                let _ = component_index;
                continue;
            };
            if let Some(bit) = labels
                .get_mut(fragment)
                .and_then(|bits| bits.get_mut(other))
            {
                if *bit == Some(true) {
                    continue;
                }
                *bit = Some(false);
                out.seeds.push(Gm4R4Seed {
                    fragment,
                    bit: other,
                });
                out.assignments.push(Gm4R4Assignment {
                    fragment,
                    bit: other,
                    from: None,
                    cell: None,
                    kind: None,
                });
            }
        }
    }
    let mut queue: VecDeque<usize> = out.seeds.iter().map(|seed| seed.fragment).collect();
    while let Some(fragment) = queue.pop_front() {
        let Some(source) = labels.get(fragment).cloned() else {
            continue;
        };
        let owner = owners.get(fragment).copied().unwrap_or(0);
        for &(neighbor, kind, cell, partner) in adjacency.get(fragment).into_iter().flatten() {
            let flip = if kind == EdgeKind::Trace {
                match partner {
                    Some(partner) => Some(partner),
                    None if leaf_count == 2 => Some(1 - owner),
                    None => None,
                }
            } else {
                None
            };
            let incoming: Vec<Option<bool>> = source
                .iter()
                .enumerate()
                .map(|(bit, value)| {
                    value.map(|inside| if flip == Some(bit) { !inside } else { inside })
                })
                .collect();
            let mut changed = false;
            for (bit, value) in incoming.iter().enumerate() {
                let Some(value) = value else {
                    continue;
                };
                let Some(slot) = labels.get_mut(neighbor).and_then(|bits| bits.get_mut(bit)) else {
                    continue;
                };
                match *slot {
                    Some(existing) if existing != *value => {
                        continue;
                    }
                    None => {
                        *slot = Some(*value);
                        out.assignments.push(Gm4R4Assignment {
                            fragment: neighbor,
                            bit,
                            from: Some(fragment),
                            cell: Some(cell),
                            kind: Some(kind.label()),
                        });
                        changed = true;
                    }
                    Some(_) => {}
                }
            }
            if changed {
                queue.push_back(neighbor);
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// GM-4: the cover dump (read-only measurement).
// ---------------------------------------------------------------------------

fn carrier_text(carrier: CarrierClass) -> &'static str {
    match carrier {
        CarrierClass::Line => "line",
        CarrierClass::Circle => "circle",
        CarrierClass::Conic => "conic",
        CarrierClass::Spline => "spline_span",
    }
}

pub(crate) fn gm4_faces_section(leaves: &[LeafSolid], crossed: &[(usize, u32)]) -> Vec<Json> {
    let mut keys: BTreeSet<(usize, u32)> = crossed.iter().copied().collect();
    for leaf in 0..leaves.len() {
        if let Some(solid) = leaves.get(leaf) {
            for face in 0..solid.boundary().faces().len() {
                keys.insert((leaf, face as u32));
            }
        }
    }
    let mut out = Vec::new();
    for key in keys {
        let Some(leaf_solid) = leaves.get(key.0) else {
            continue;
        };
        let Some(face) = leaf_solid.boundary().faces().get(key.1 as usize) else {
            continue;
        };
        let surface = surface_of(leaves, key);
        let surface_json = json!({
            "degrees": face.net().map(|net| [net.degrees().0, net.degrees().1]),
            "closed_u": surface.as_ref().is_some_and(|surface| surface.u_period().is_some()),
            "closed_v": surface.as_ref().is_some_and(|surface| surface.v_period().is_some()),
        });
        let Some(chart) = face_chart(leaves, key) else {
            out.push(json!({
                "leaf": key.0,
                "face": key.1,
                "kind": face_kind(face),
                "surface": surface_json,
                "loop": face.loop_().to_vec(),
                "loop_uv": Json::Null,
                "d4": Json::Null,
                "reason": "the face is not a four-sided chart with an exact surface",
                "edges": [],
                "proxy_deviation": Json::Null,
                "bbox": leaf_solid.boundary().face_bbox(key.1 as usize).map(|b| json!({"lo": b[0], "hi": b[1]})),
                "net_hull_excess": Json::Null,
                "degeneracy": Json::Null,
            }));
            continue;
        };
        let count = chart.loop_uv.len();
        let mut edges = Vec::new();
        for side in 0..count {
            let (Some(&a), Some(&b)) = (
                chart.loop_vertices.get(side),
                chart.loop_vertices.get((side + 1) % count),
            ) else {
                continue;
            };
            let partner_face = edge_incidence(leaves, key.0, a, b)
                .into_iter()
                .find(|(face, _)| *face != key.1)
                .map(|(face, _)| face);
            let sagitta = match (
                chart.loop_points.get(side),
                chart.loop_points.get((side + 1) % count),
                chart.surface_corners.get(side),
                chart.surface_corners.get((side + 1) % count),
            ) {
                (Some(&pa), Some(&pb), Some(&lo), Some(&hi)) => {
                    side_samples(&chart.surface, lo, hi).map(|samples| {
                        samples
                            .iter()
                            .map(|point| point_segment_distance(*point, pa, pb))
                            .fold(0.0f64, f64::max)
                    })
                }
                _ => None,
            };
            edges.push(json!({
                "v0": a,
                "v1": b,
                "curve": carrier_text(*face.carriers().get(side).unwrap_or(&CarrierClass::Line)),
                "partner_face": partner_face,
                "chord_sagitta": sagitta,
            }));
        }
        let mut proxy = 0.0f64;
        let mut proxy_any = false;
        if let Some(centroid) = chart.loop_points.first().copied() {
            let mut center = [0.0f64; 3];
            for point in &chart.loop_points {
                for (c, p) in center.iter_mut().zip(point.iter()) {
                    *c += *p;
                }
            }
            let scale_ = chart.loop_points.len().max(1) as f64;
            for c in &mut center {
                *c /= scale_;
            }
            let _ = centroid;
            for i in 0..9 {
                for j in 0..9 {
                    let uv = [i as f64 / 8.0, j as f64 / 8.0];
                    let Some(point) = eval_surface(&chart.surface, uv) else {
                        continue;
                    };
                    let mut best = f64::INFINITY;
                    for index in 0..chart.loop_points.len() {
                        let (Some(&pa), Some(&pb)) = (
                            chart.loop_points.get(index),
                            chart.loop_points.get((index + 1) % chart.loop_points.len()),
                        ) else {
                            continue;
                        };
                        best = best.min(point_triangle_distance(point, center, pa, pb));
                    }
                    if best.is_finite() {
                        proxy = proxy.max(best);
                        proxy_any = true;
                    }
                }
            }
        }
        let net_excess = match (face.net(), leaf_solid.boundary().face_bbox(key.1 as usize)) {
            (Some(net), Some(bbox)) => {
                let mut lo = [f64::INFINITY; 3];
                let mut hi = [f64::NEG_INFINITY; 3];
                for point in net.points() {
                    for ((l, h), p) in lo.iter_mut().zip(hi.iter_mut()).zip(point.iter()) {
                        *l = l.min(*p);
                        *h = h.max(*p);
                    }
                }
                let mut excess = 0.0f64;
                let [box_lo, box_hi] = bbox;
                for ((l, h), (bl, bh)) in lo
                    .iter()
                    .zip(hi.iter())
                    .zip(box_lo.iter().zip(box_hi.iter()))
                {
                    excess = excess.max(l - bl);
                    excess = excess.max(bh - h);
                }
                Some(excess)
            }
            _ => None,
        };
        let mut degeneracy = f64::INFINITY;
        for i in 0..9 {
            for j in 0..9 {
                let uv = [0.05 + 0.9 * i as f64 / 8.0, 0.05 + 0.9 * j as f64 / 8.0];
                if let Some(normal) = surface_normal(&chart.surface, uv) {
                    degeneracy = degeneracy.min(normal.magnitude());
                }
            }
        }
        out.push(json!({
            "leaf": key.0,
            "face": key.1,
            "kind": face_kind(face),
            "surface": surface_json,
            "loop": chart.loop_vertices.clone(),
            "loop_uv": chart.loop_uv.clone(),
            "d4": chart.chart_relation.clone(),
            "edges": edges,
            "proxy_deviation": proxy_any.then_some(proxy),
            "bbox": leaf_solid.boundary().face_bbox(key.1 as usize).map(|b| json!({"lo": b[0], "hi": b[1]})),
            "net_hull_excess": net_excess,
            "degeneracy": degeneracy.is_finite().then_some(degeneracy),
        }));
    }
    out.sort_by_key(|face| {
        (
            face.get("leaf").and_then(Json::as_usize).unwrap_or(0),
            face.get("face").and_then(Json::as_usize).unwrap_or(0),
        )
    });
    out
}

pub(crate) fn gm4_vertices_section(leaves: &[LeafSolid]) -> Vec<Json> {
    let mut out = Vec::new();
    for (leaf_index, leaf_solid) in leaves.iter().enumerate() {
        let boundary = leaf_solid.boundary();
        for (vertex_index, stored) in boundary.vertices().iter().enumerate() {
            let mut on_faces = Vec::new();
            let mut edge_map: BTreeMap<(usize, usize), Json> = BTreeMap::new();
            for (face_index, face) in boundary.faces().iter().enumerate() {
                let key = (leaf_index, face_index as u32);
                let chart = face_chart(leaves, key);
                if let Some(position) = face.loop_().iter().position(|v| *v == vertex_index) {
                    let uv = chart
                        .as_ref()
                        .and_then(|chart| chart.loop_uv.get(position).copied());
                    let model = chart
                        .as_ref()
                        .and_then(|chart| uv.and_then(|uv| eval_surface(&chart.surface, uv)));
                    on_faces.push(json!({
                        "face": face_index,
                        "uv": uv,
                        "model_from_surface": model,
                    }));
                }
                let count = face.loop_().len();
                for side in 0..count {
                    let (Some(&a), Some(&b)) =
                        (face.loop_().get(side), face.loop_().get((side + 1) % count))
                    else {
                        continue;
                    };
                    if a != vertex_index && b != vertex_index {
                        continue;
                    }
                    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                    let uv = chart.as_ref().and_then(|chart| {
                        let position = if a == vertex_index {
                            side
                        } else {
                            (side + 1) % count
                        };
                        chart.loop_uv.get(position).copied()
                    });
                    let curve_end = chart
                        .as_ref()
                        .and_then(|chart| uv.and_then(|uv| eval_surface(&chart.surface, uv)));
                    edge_map.entry((lo, hi)).or_insert_with(|| {
                        json!({
                            "edge": [lo, hi],
                            "curve_end": curve_end,
                            "chord_end": *stored,
                        })
                    });
                }
            }
            out.push(json!({
                "leaf": leaf_index,
                "v": vertex_index,
                "stored": *stored,
                "on_faces": on_faces,
                "on_edges": edge_map.into_values().collect::<Vec<Json>>(),
            }));
        }
    }
    out
}

pub(crate) fn gm4_shared_edges_section(leaves: &[LeafSolid]) -> Vec<Json> {
    let mut out = Vec::new();
    for (leaf_index, leaf_solid) in leaves.iter().enumerate() {
        let boundary = leaf_solid.boundary();
        let mut uses: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
        for (face_index, face) in boundary.faces().iter().enumerate() {
            if face.net().is_none() {
                continue;
            }
            let count = face.loop_().len();
            for side in 0..count {
                let (Some(&a), Some(&b)) =
                    (face.loop_().get(side), face.loop_().get((side + 1) % count))
                else {
                    continue;
                };
                let key = if a <= b { (a, b) } else { (b, a) };
                uses.entry(key).or_default().push(face_index);
            }
        }
        for (key, faces) in uses {
            let &[face_a, face_b] = faces.as_slice() else {
                continue;
            };
            if face_a == face_b {
                continue;
            }
            let gap = edge_side_gap(leaf_solid, face_a, face_b, key, true);
            out.push(json!({
                "leaf": leaf_index,
                "v0": key.0,
                "v1": key.1,
                "faces": [face_a, face_b],
                "side_gap_surface_to_surface": gap,
            }));
        }
    }
    out
}

/// One authored edge side, in model space and in the face's own `(u, v)`.
///
/// GM-2A measurement only: the span's recorded spline is the surface image of
/// the side's `loop_uv` segment, and its control points are read from the
/// face's authored net when that net covers the side.
#[derive(Clone, Debug)]
struct Gm4EdgeSide {
    side: usize,
    carrier: CarrierClass,
    from_uv: [f64; 2],
    to_uv: [f64; 2],
    curve: Vec<Point>,
    controls: Vec<Point>,
}

fn gm4_net_side_controls(
    net: &RationalNet,
    from_uv: [f64; 2],
    to_uv: [f64; 2],
    start: Point,
    end: Point,
) -> Vec<Point> {
    let (degree_u, degree_v) = net.degrees();
    let Some(control_u) = net.knots_u().len().checked_sub(degree_u + 1) else {
        return Vec::new();
    };
    let Some(control_v) = net.knots_v().len().checked_sub(degree_v + 1) else {
        return Vec::new();
    };
    let points = net.points();
    if points.len() != control_u.saturating_mul(control_v) {
        return Vec::new();
    }
    let vary_u = (to_uv[0] - from_uv[0]).abs() >= (to_uv[1] - from_uv[1]).abs();
    type PolylineScore = Option<(f64, Vec<Point>)>;
    let mut best: PolylineScore = None;
    let consider = |candidate: Vec<Point>, best: &mut PolylineScore| {
        let (Some(&first), Some(&last)) = (candidate.first(), candidate.last()) else {
            return;
        };
        let score = distance(first, start) + distance(last, end);
        if best.as_ref().is_none_or(|(current, _)| score < *current) {
            *best = Some((score, candidate));
        }
    };
    if vary_u {
        for j in 0..control_v {
            let base = control_u.saturating_mul(j);
            let row: Vec<Point> = (0..control_u)
                .filter_map(|i| points.get(base + i).copied())
                .collect();
            if row.len() != control_u {
                continue;
            }
            consider(row.clone(), &mut best);
            let mut reversed = row;
            reversed.reverse();
            consider(reversed, &mut best);
        }
    } else {
        for i in 0..control_u {
            let column: Vec<Point> = (0..control_v)
                .filter_map(|j| {
                    control_u
                        .saturating_mul(j)
                        .checked_add(i)
                        .and_then(|index| points.get(index).copied())
                })
                .collect();
            if column.len() != control_v {
                continue;
            }
            consider(column.clone(), &mut best);
            let mut reversed = column;
            reversed.reverse();
            consider(reversed, &mut best);
        }
    }
    best.map_or_else(Vec::new, |(_, controls)| controls)
}

fn gm4_edge_side(
    leaves: &[LeafSolid],
    leaf_index: usize,
    face_index: u32,
    lo: usize,
    hi: usize,
) -> Option<Gm4EdgeSide> {
    let leaf = leaves.get(leaf_index)?;
    let face = leaf.boundary().faces().get(face_index as usize)?;
    let loop_ = face.loop_();
    let loop_uv = face_uv(leaf.boundary(), face)?;
    if loop_uv.len() != loop_.len() {
        return None;
    }
    let mut found: Option<(usize, [f64; 2], [f64; 2])> = None;
    for side in 0..loop_.len() {
        let a = *loop_.get(side)?;
        let b = *loop_.get((side + 1) % loop_.len())?;
        if (a == lo && b == hi) || (a == hi && b == lo) {
            let p0 = *loop_uv.get(side)?;
            let p1 = *loop_uv.get((side + 1) % loop_uv.len())?;
            let (from, to) = if a == lo { (p0, p1) } else { (p1, p0) };
            found = Some((side, from, to));
            break;
        }
    }
    let (side, from_uv, to_uv) = found?;
    let carrier = *face.carriers().get(side)?;
    let surface = surface_of(leaves, (leaf_index, face_index))?;
    let mut curve = Vec::with_capacity(GM3B_SAMPLES);
    for index in 0..GM3B_SAMPLES {
        let t = index as f64 / (GM3B_SAMPLES - 1) as f64;
        curve.push(eval_surface(&surface, lerp2(from_uv, to_uv, t))?);
    }
    let controls = match (face.net(), curve.first(), curve.last()) {
        (Some(net), Some(&start), Some(&end)) => {
            gm4_net_side_controls(net, from_uv, to_uv, start, end)
        }
        _ => Vec::new(),
    };
    Some(Gm4EdgeSide {
        side,
        carrier,
        from_uv,
        to_uv,
        curve,
        controls,
    })
}

fn gm4_edge_tangent(
    surface: &NurbsSurface<Vector4>,
    side: &Gm4EdgeSide,
    tau: f64,
) -> Option<Point> {
    let delta = [
        side.to_uv[0] - side.from_uv[0],
        side.to_uv[1] - side.from_uv[1],
    ];
    let uv = [
        side.from_uv[0] + tau * delta[0],
        side.from_uv[1] + tau * delta[1],
    ];
    let ders = surface.ders(1, uv[0], uv[1]);
    let mut rows = ders.slice_iter();
    let dv = *rows.next()?.get(1)?;
    let du = *rows.next()?.first()?;
    normalize([
        du.x * delta[0] + dv.x * delta[1],
        du.y * delta[0] + dv.y * delta[1],
        du.z * delta[0] + dv.z * delta[1],
    ])
}

fn gm4_nearest_on_polyline(point: Point, polyline: &[Point]) -> Option<(f64, usize, Point)> {
    let mut best: Option<(f64, usize, Point)> = None;
    for (index, (&a, &b)) in polyline.iter().zip(polyline.iter().skip(1)).enumerate() {
        let ab = sub(b, a);
        let length2 = dot(ab, ab);
        let t = if length2 > 0.0 {
            (dot(sub(point, a), ab) / length2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let nearest = add(a, scale(ab, t));
        let gap = distance(point, nearest);
        if best.as_ref().is_none_or(|(current, _, _)| gap < *current) {
            best = Some((gap, index, nearest));
        }
    }
    best
}

fn gm4_inflections(curve: &[Point]) -> Vec<Point> {
    if curve.len() < 5 {
        return Vec::new();
    }
    let mut curvature = Vec::with_capacity(curve.len());
    for index in 0..curve.len() {
        let Some(&a) = index.checked_sub(1).and_then(|i| curve.get(i)) else {
            curvature.push(0.0);
            continue;
        };
        let Some(&b) = curve.get(index) else {
            curvature.push(0.0);
            continue;
        };
        let Some(&c) = curve.get(index + 1) else {
            curvature.push(0.0);
            continue;
        };
        let ab = sub(b, a);
        let bc = sub(c, b);
        let ca = sub(a, c);
        let area = 0.5 * dot(cross(ab, bc), cross(ab, bc)).sqrt();
        let product = dot(ab, ab).sqrt() * dot(bc, bc).sqrt() * dot(ca, ca).sqrt();
        curvature.push(if product > 0.0 {
            2.0 * area / product
        } else {
            0.0
        });
    }
    let maximum = curvature.iter().copied().fold(0.0f64, f64::max);
    let curvature_floor = 1.0e-14; // H-3: dimensionless curvature-zero floor (GM-2A span_position), measurement only
    if maximum <= curvature_floor {
        return Vec::new();
    }
    let mut out = Vec::new();
    for index in 1..curvature.len().saturating_sub(1) {
        let (Some(&previous), Some(&current), Some(&next)) = (
            curvature.get(index.saturating_sub(1)),
            curvature.get(index),
            curvature.get(index + 1),
        ) else {
            continue;
        };
        if current <= previous && current <= next && current < 0.25 * maximum {
            if let Some(&point) = curve.get(index) {
                out.push(point);
            }
        }
    }
    out
}

fn gm4_span_position(model: Point, side: &Gm4EdgeSide, tau: f64) -> Json {
    let control_distance = side
        .controls
        .iter()
        .map(|control| distance(model, *control))
        .fold(None::<f64>, |best, gap| {
            Some(best.map_or(gap, |current| current.min(gap)))
        });
    let inflection_distance = gm4_inflections(&side.curve)
        .iter()
        .map(|point| distance(model, *point))
        .fold(None::<f64>, |best, gap| {
            Some(best.map_or(gap, |current| current.min(gap)))
        });
    let feature_distance = match (control_distance, inflection_distance) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    json!({
        "tau": tau,
        "nearest_control_point_distance": control_distance,
        "nearest_inflection_distance": inflection_distance,
        "nearest_feature_distance": feature_distance,
        "control_points": side.controls.clone(),
    })
}

fn gm4_face_interior_point(leaves: &[LeafSolid], key: (usize, u32), uv: [f64; 2]) -> Option<Point> {
    let leaf = leaves.get(key.0)?;
    let face = leaf.boundary().faces().get(key.1 as usize)?;
    let loop_uv = face_uv(leaf.boundary(), face)?;
    if loop_uv.is_empty() {
        return None;
    }
    let mut center = [0.0f64; 2];
    for point in &loop_uv {
        for (slot, value) in center.iter_mut().zip(point.iter()) {
            *slot += *value;
        }
    }
    let count = loop_uv.len() as f64;
    for slot in &mut center {
        *slot /= count;
    }
    let surface = surface_of(leaves, key)?;
    eval_surface(&surface, lerp2(uv, center, 0.05))
}

fn gm4_bulge_toward(curve: &[Point], lo: Point, hi: Point, partner: Option<Point>) -> Option<bool> {
    let partner = partner?;
    let &middle = curve.get(curve.len() / 2)?;
    let (chord_middle, _) = nearest_chord_point(middle, lo, hi);
    let (partner_on_chord, _) = nearest_chord_point(partner, lo, hi);
    let bulge = sub(middle, chord_middle);
    let partner_side = sub(partner, partner_on_chord);
    if dot(bulge, bulge) <= 0.0 || dot(partner_side, partner_side) <= 0.0 {
        return None;
    }
    Some(dot(bulge, partner_side) > 0.0)
}

fn gm4_in_sliver(arc: &[Point], curve: &[Point], lo: Point, hi: Point) -> bool {
    if arc.len() < 6 || curve.len() < 2 {
        return false;
    }
    let mut best: Option<(f64, usize, Point, Point)> = None;
    for point in arc.iter().skip(2).take(arc.len().saturating_sub(4)) {
        let Some((gap, index, nearest)) = gm4_nearest_on_polyline(*point, curve) else {
            continue;
        };
        if best
            .as_ref()
            .is_none_or(|(current, _, _, _)| gap < *current)
        {
            best = Some((gap, index, nearest, *point));
        }
    }
    let Some((_, index, edge_point, arc_point)) = best else {
        return false;
    };
    let t = index as f64 / curve.len().saturating_sub(1).max(1) as f64;
    let chord_point = lerp3(lo, hi, t);
    let width = sub(edge_point, chord_point);
    let denominator = dot(width, width);
    if denominator <= 0.0 {
        return false;
    }
    // The closest arc point, expressed as a fraction across the chord-curve
    // sliver: strictly inside means the SSI curve ran between the two.
    let fraction = dot(sub(arc_point, chord_point), width) / denominator;
    fraction > 1.0e-6 && fraction < 1.0 - 1.0e-6 // H-3: dimensionless sliver-fraction margin (GM-2A in_sliver), measurement only
}

fn gm4_arc_model_on_face(
    leaves: &[LeafSolid],
    arc: &TraceArc,
    key: (usize, u32),
) -> Option<Vec<Point>> {
    let (uvs, surface_key) = if key == arc.pair.0 {
        (&arc.left_points, arc.pair.0)
    } else if key == arc.pair.1 {
        (&arc.right_points, arc.pair.1)
    } else {
        return None;
    };
    let surface = surface_of(leaves, surface_key)?;
    Some(
        uvs.iter()
            .filter_map(|uv| eval_surface(&surface, *uv))
            .collect(),
    )
}

fn gm4_arc_model_for_seed(
    leaves: &[LeafSolid],
    trace: &TraceOutcome,
    seed: &super::float_trace::EdgeFaceSeed,
    key: (usize, u32),
    other: (usize, u32),
) -> Option<Vec<Point>> {
    for arc in &trace.arcs {
        let touches =
            arc.start.is_some_and(|id| id == seed.id) || arc.end.is_some_and(|id| id == seed.id);
        if !touches {
            continue;
        }
        let matched = (arc.pair.0 == key && arc.pair.1 == other)
            || (arc.pair.0 == other && arc.pair.1 == key);
        if !matched {
            continue;
        }
        if let Some(points) = gm4_arc_model_on_face(leaves, arc, key) {
            return Some(points);
        }
    }
    None
}

struct Gm4SeedFaceInput<'a> {
    key: (usize, u32),
    other: (usize, u32),
    uv: [f64; 2],
    uv_other: [f64; 2],
    identity: u64,
    model: Point,
    side: Option<&'a Gm4EdgeSide>,
    arc_model: Option<&'a [Point]>,
    tau: f64,
    lo_model: Point,
    hi_model: Point,
}

fn gm4_seed_face_measure(leaves: &[LeafSolid], input: &Gm4SeedFaceInput<'_>) -> Json {
    let &Gm4SeedFaceInput {
        key,
        other,
        uv,
        uv_other,
        identity,
        model,
        side,
        arc_model,
        tau,
        lo_model,
        hi_model,
    } = input;
    let surface = surface_of(leaves, key);
    let other_surface = surface_of(leaves, other);
    let normal = surface
        .as_ref()
        .and_then(|surface| surface_normal(surface, uv))
        .and_then(|normal| normalize([normal.x, normal.y, normal.z]));
    let normal_other = other_surface
        .as_ref()
        .and_then(|surface| surface_normal(surface, uv_other))
        .and_then(|normal| normalize([normal.x, normal.y, normal.z]));
    let cross = match (normal, normal_other) {
        (Some(a), Some(b)) => cross(a, b),
        _ => [0.0; 3],
    };
    let cross_norm = dot(cross, cross).sqrt();
    let tangent = normalize(cross);
    let edge_tangent = surface
        .as_ref()
        .and_then(|surface| side.and_then(|side| gm4_edge_tangent(surface, side, tau)));
    let chord_tangent = normalize(sub(hi_model, lo_model));
    let angle = |candidate: Option<Point>| {
        candidate.and_then(|edge| {
            tangent.map(|t| dot(t, edge).abs().clamp(0.0, 1.0).acos().to_degrees())
        })
    };
    let angle_deg = angle(edge_tangent);
    let angle_deg_chord = angle(chord_tangent);
    let span_position = side.map(|side| gm4_span_position(model, side, tau));
    let in_sliver = match (arc_model, side) {
        (Some(arc), Some(side)) => gm4_in_sliver(arc, &side.curve, lo_model, hi_model),
        _ => false,
    };
    let partner = gm4_face_interior_point(leaves, other, uv_other);
    let bulge_toward_partner = side
        .and_then(|side| gm4_bulge_toward(&side.curve, lo_model, hi_model, partner))
        .unwrap_or(false);
    let carrier = side.map_or("none", |side| carrier_text(side.carrier));
    let carrier_label = side.map(|side| {
        if side.carrier == CarrierClass::Spline {
            "band"
        } else {
            "cap"
        }
    });
    json!({
        "uv": uv,
        "model_from_surface": surface.as_ref().and_then(|s| eval_surface(s, uv)),
        "identity": identity,
        "normal": normal,
        "normal_other": normal_other,
        "ssi_tangent": tangent,
        "ssi_cross_norm": cross_norm,
        "edge_tangent_curve": edge_tangent,
        "edge_tangent_chord": chord_tangent,
        "angle_deg": angle_deg,
        "angle_deg_chord": angle_deg_chord,
        "tau_along_edge": tau,
        "bulge_toward_partner": bulge_toward_partner,
        "in_sliver": in_sliver,
        "carrier": carrier,
        "carrier_label": carrier_label,
        "side_index": side.map(|side| side.side),
        "edge_curve_model": side.map(|side| side.curve.clone()),
        "span_position": span_position,
    })
}

pub(crate) fn gm4_seeds_section(
    leaves: &[LeafSolid],
    trace: &TraceOutcome,
    rows: &[SlitChainCensus],
    audit: &Gm4IdentityAudit,
) -> Vec<Json> {
    let mut identity_of_seed: BTreeMap<usize, (u64, [f64; 3])> = BTreeMap::new();
    for seed in &audit.seed_ids {
        identity_of_seed.insert(seed.seed, (seed.identity, seed.model));
    }
    type SeedLookupKey = (usize, usize, usize, usize, u32, usize);
    let mut key_of_seed: BTreeMap<SeedLookupKey, usize> = BTreeMap::new();
    for (index, seed) in trace.seeds.iter().enumerate() {
        key_of_seed.entry(seed.id.key()).or_insert(index);
    }
    let mut slit_ids: BTreeSet<(usize, u32, u64)> = BTreeSet::new();
    for row in rows {
        for id in &row.vertex_ids {
            slit_ids.insert((row.leaf, row.face, *id));
            slit_ids.insert((row.partner_leaf, row.partner_face, *id));
        }
    }
    let mut out = Vec::new();
    for (index, seed) in trace.seeds.iter().enumerate() {
        let (identity, identity_model) = identity_of_seed
            .get(&index)
            .copied()
            .unwrap_or((0, seed.model));
        let mut faces = edge_incidence(leaves, seed.id.edge_leaf, seed.id.edge_lo, seed.id.edge_hi)
            .into_iter()
            .map(|(face, _)| (seed.id.edge_leaf, face))
            .collect::<Vec<(usize, u32)>>();
        faces.sort_unstable();
        faces.dedup();
        if faces.is_empty() {
            faces.push((seed.id.edge_leaf, seed.id.other_face));
        }
        let Some(&f) = faces.first() else {
            continue;
        };
        let g = faces
            .get(1)
            .copied()
            .unwrap_or((seed.id.other_leaf, seed.id.other_face));
        let (Some(&va), Some(&vb)) = (
            leaves
                .get(seed.id.edge_leaf)
                .and_then(|leaf| leaf.boundary().vertices().get(seed.id.edge_lo)),
            leaves
                .get(seed.id.edge_leaf)
                .and_then(|leaf| leaf.boundary().vertices().get(seed.id.edge_hi)),
        ) else {
            continue;
        };
        let other = (seed.id.other_leaf, seed.id.other_face);
        let side_f = gm4_edge_side(
            leaves,
            seed.id.edge_leaf,
            f.1,
            seed.id.edge_lo,
            seed.id.edge_hi,
        );
        let side_g = gm4_edge_side(
            leaves,
            seed.id.edge_leaf,
            g.1,
            seed.id.edge_lo,
            seed.id.edge_hi,
        );
        let arc_f = if seed.uv_on(f).is_some() {
            gm4_arc_model_for_seed(leaves, trace, seed, f, other)
        } else {
            None
        };
        let arc_g = if seed.uv_on(g).is_some() {
            gm4_arc_model_for_seed(leaves, trace, seed, g, other)
        } else {
            None
        };
        let face_block = |key: (usize, u32), side: Option<&Gm4EdgeSide>, arc: Option<&[Point]>| {
            let Some(uv) = seed.uv_on(key) else {
                return json!({
                    "uv": Json::Null,
                    "model_from_surface": Json::Null,
                    "identity": identity,
                });
            };
            gm4_seed_face_measure(
                leaves,
                &Gm4SeedFaceInput {
                    key,
                    other,
                    uv,
                    uv_other: seed.uv_other,
                    identity,
                    model: seed.model,
                    side,
                    arc_model: arc,
                    tau: seed.tau,
                    lo_model: va,
                    hi_model: vb,
                },
            )
        };
        let f_block = face_block(f, side_f.as_ref(), arc_f.as_deref());
        let g_block = face_block(g, side_g.as_ref(), arc_g.as_deref());
        let f_field = |name: &str| f_block.get(name).cloned().unwrap_or(Json::Null);
        let normal_f = f_field("normal");
        let normal_other = f_field("normal_other");
        let ssi_tangent = f_field("ssi_tangent");
        let ssi_cross_norm = f_field("ssi_cross_norm");
        let edge_tangent_curve = f_field("edge_tangent_curve");
        let edge_tangent_chord = f_field("edge_tangent_chord");
        let angle_deg = f_field("angle_deg");
        let angle_deg_chord = f_field("angle_deg_chord");
        let bulge_toward_partner = f_field("bulge_toward_partner");
        let in_sliver = f_field("in_sliver");
        let carrier_label_f = f_field("carrier_label");
        let carrier_label_g = g_block.get("carrier_label").cloned().unwrap_or(Json::Null);
        let span_position = f_field("span_position");
        let (model_on_chord, chord_distance) = nearest_chord_point(seed.model, va, vb);
        let nearest_vertex = distance(seed.model, va).min(distance(seed.model, vb));
        let mut arcs = Vec::new();
        let mut degree = 0usize;
        for (arc_index, arc) in trace.arcs.iter().enumerate() {
            let hit_start =
                arc.start.and_then(|id| key_of_seed.get(&id.key()).copied()) == Some(index);
            let hit_end = arc.end.and_then(|id| key_of_seed.get(&id.key()).copied()) == Some(index);
            let hits = usize::from(hit_start) + usize::from(hit_end);
            if hits > 0 {
                degree += hits;
                arcs.push(arc_index);
            }
        }
        let _ = slit_ids;
        let _ = identity_model;
        out.push(json!({
            "id": identity,
            "seed_index": index,
            "leaf": seed.id.edge_leaf,
            "edge": [seed.id.edge_lo, seed.id.edge_hi],
            "faces": [f.1, g.1],
            "on_face_f": f_block,
            "on_face_g": g_block,
            "model": seed.model,
            "model_on_chord": model_on_chord,
            "chord_distance": chord_distance,
            "dist_to_nearest_vertex": nearest_vertex,
            "degree": degree,
            "arcs": arcs,
            "partner_leaf_face": [seed.id.other_leaf, seed.id.other_face],
            "normal_f": normal_f,
            "normal_other": normal_other,
            "ssi_tangent": ssi_tangent,
            "ssi_cross_norm": ssi_cross_norm,
            "edge_tangent_curve": edge_tangent_curve,
            "edge_tangent_chord": edge_tangent_chord,
            "angle_deg": angle_deg,
            "angle_deg_chord": angle_deg_chord,
            "tau_along_edge": seed.tau,
            "bulge_toward_partner": bulge_toward_partner,
            "in_sliver": in_sliver,
            "carrier_label_f": carrier_label_f,
            "carrier_label_g": carrier_label_g,
            "span_position": span_position,
        }));
    }
    out
}

fn nearest_chord_point(point: Point, a: Point, b: Point) -> (Point, f64) {
    let ab = sub(b, a);
    let length2 = dot(ab, ab);
    let t = if length2 > 0.0 {
        (dot(sub(point, a), ab) / length2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let nearest = add(a, scale(ab, t));
    (nearest, distance(point, nearest))
}

pub(crate) fn gm4_arcs_section(
    leaves: &[LeafSolid],
    trace: &TraceOutcome,
    rows: &[SlitChainCensus],
    audit: &Gm4IdentityAudit,
) -> Vec<Json> {
    let mut identity_of_seed: BTreeMap<usize, u64> = BTreeMap::new();
    for seed in &audit.seed_ids {
        identity_of_seed.insert(seed.seed, seed.identity);
    }
    type SeedLookupKey = (usize, usize, usize, usize, u32, usize);
    let mut key_of_seed: BTreeMap<SeedLookupKey, usize> = BTreeMap::new();
    for (index, seed) in trace.seeds.iter().enumerate() {
        key_of_seed.entry(seed.id.key()).or_insert(index);
    }
    let mut slit_ids: BTreeSet<(usize, u32, u64)> = BTreeSet::new();
    for row in rows {
        for id in &row.vertex_ids {
            slit_ids.insert((row.leaf, row.face, *id));
            slit_ids.insert((row.partner_leaf, row.partner_face, *id));
        }
    }
    let mut out = Vec::new();
    for (arc_index, arc) in trace.arcs.iter().enumerate() {
        let left_key = arc.pair.0;
        let right_key = arc.pair.1;
        let length = arc
            .left_points
            .iter()
            .zip(arc.left_points.iter().skip(1))
            .filter_map(|(&uva, &uvb)| {
                let (a, b) = (
                    surface_of(leaves, left_key).and_then(|s| eval_surface(&s, uva)),
                    surface_of(leaves, left_key).and_then(|s| eval_surface(&s, uvb)),
                );
                Some(distance(a?, b?))
            })
            .sum::<f64>();
        let start_id = arc
            .start
            .and_then(|id| key_of_seed.get(&id.key()).copied())
            .and_then(|index| identity_of_seed.get(&index).copied());
        let end_id = arc
            .end
            .and_then(|id| key_of_seed.get(&id.key()).copied())
            .and_then(|index| identity_of_seed.get(&index).copied());
        let slit = [start_id, end_id].into_iter().flatten().any(|id| {
            slit_ids.contains(&(left_key.0, left_key.1, id))
                || slit_ids.contains(&(right_key.0, right_key.1, id))
        });
        let left_surface = surface_of(leaves, left_key);
        let right_surface = surface_of(leaves, right_key);
        let mut residual_max = 0.0f64;
        let mut lift_to_polyline_left = 0.0f64;
        let mut lift_to_polyline_right = 0.0f64;
        let mut residual_any = false;
        for (left_uv, right_uv) in arc.left_points.iter().zip(arc.right_points.iter()) {
            let (Some(left_point), Some(right_point)) = (
                left_surface
                    .as_ref()
                    .and_then(|s| eval_surface(s, *left_uv)),
                right_surface
                    .as_ref()
                    .and_then(|s| eval_surface(s, *right_uv)),
            ) else {
                continue;
            };
            residual_max = residual_max.max(distance(left_point, right_point));
            residual_any = true;
            let left_polyline: Vec<Point> = arc
                .right_points
                .iter()
                .filter_map(|uv| right_surface.as_ref().and_then(|s| eval_surface(s, *uv)))
                .collect();
            let right_polyline: Vec<Point> = arc
                .left_points
                .iter()
                .filter_map(|uv| left_surface.as_ref().and_then(|s| eval_surface(s, *uv)))
                .collect();
            if let Some(gap) = point_polyline_distance_3d(left_point, &left_polyline) {
                lift_to_polyline_left = lift_to_polyline_left.max(gap);
            }
            if let Some(gap) = point_polyline_distance_3d(right_point, &right_polyline) {
                lift_to_polyline_right = lift_to_polyline_right.max(gap);
            }
        }
        let mut polyline_model = Vec::new();
        for (left_uv, right_uv) in arc.left_points.iter().zip(arc.right_points.iter()) {
            let left_point = left_surface
                .as_ref()
                .and_then(|s| eval_surface(s, *left_uv));
            let right_point = right_surface
                .as_ref()
                .and_then(|s| eval_surface(s, *right_uv));
            match (left_point, right_point) {
                (Some(a), Some(b)) => polyline_model.push(scale(add(a, b), 0.5)),
                (Some(a), None) => polyline_model.push(a),
                (None, Some(b)) => polyline_model.push(b),
                (None, None) => {}
            }
        }
        out.push(json!({
            "id": arc_index,
            "leaf": left_key.0,
            "face": left_key.1,
            "partner": {"leaf": right_key.0, "face": right_key.1},
            "end_seeds": [start_id, end_id],
            "segments": arc.left_points.len().saturating_sub(1),
            "length": length,
            "slit": slit,
            "polyline_model": polyline_model,
            "uv_left": arc.left_points.clone(),
            "uv_right": arc.right_points.clone(),
            "residual_left": residual_any.then_some(residual_max),
            "residual_right": residual_any.then_some(residual_max),
            "uv_lift_to_polyline_left": residual_any.then_some(lift_to_polyline_left),
            "uv_lift_to_polyline_right": residual_any.then_some(lift_to_polyline_right),
        }));
    }
    out
}

pub(crate) fn gm4_dcel_section(
    leaves: &[LeafSolid],
    dcel: &[SlitDcelVertex],
    fragments: &Fragments,
) -> Vec<Json> {
    let mut by_face: BTreeMap<(usize, u32), Vec<&SlitDcelVertex>> = BTreeMap::new();
    for vertex in dcel {
        by_face
            .entry((vertex.leaf, vertex.face))
            .or_default()
            .push(vertex);
    }
    type CellEdgeKey = (usize, u32, u64, u64);
    let mut fragment_of_cell: BTreeMap<CellEdgeKey, Vec<usize>> = BTreeMap::new();
    for (index, fragment) in fragments.fragments().iter().enumerate() {
        let Some(geometry) = fragment.geometry() else {
            continue;
        };
        let owner = geometry.provenance().leaf();
        let face = geometry.provenance().face();
        for (from, to) in geometry.edges() {
            if from == to {
                continue;
            }
            let (lo, hi) = if from < to { (from, to) } else { (to, from) };
            fragment_of_cell
                .entry((owner, face, lo, hi))
                .or_default()
                .push(index);
        }
    }
    let mut out = Vec::new();
    for ((leaf_index, face), vertices) in by_face {
        let index_to_id: BTreeMap<usize, u64> = vertices
            .iter()
            .map(|vertex| (vertex.index, vertex.id))
            .collect();
        let authored_count = leaves
            .get(leaf_index)
            .map_or(0, |leaf| leaf.boundary().vertices().len());
        let authored_directed: BTreeSet<(u64, u64)> = leaves
            .get(leaf_index)
            .and_then(|leaf| leaf.boundary().faces().get(face as usize))
            .map(|face_def| {
                let loop_ = face_def.loop_();
                let count = loop_.len();
                (0..count)
                    .filter_map(|step| {
                        let from = *loop_.get(step)?;
                        let to = *loop_.get((step + 1) % count)?;
                        Some((from as u64, to as u64))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut vertex_rows = Vec::new();
        for vertex in &vertices {
            let degree_arc_only = vertex
                .incident
                .iter()
                .filter(|edge| edge.arc.is_some())
                .count();
            let authored_source = if vertex.id < authored_count as u64 {
                leaves
                    .get(leaf_index)
                    .and_then(|leaf| leaf.boundary().vertices().get(vertex.id as usize))
                    .map(|point| distance(vertex.model, *point))
            } else {
                None
            };
            vertex_rows.push(json!({
                "id": vertex.id,
                "index": vertex.index,
                "uv": vertex.uv,
                "model": vertex.model,
                "identity": vertex.id,
                "degree": vertex.degree,
                "degree_arc_only": degree_arc_only,
                "lift_residual": authored_source,
                "lift_residual_reason": if authored_source.is_some() {
                    Json::Null
                } else {
                    json!("the identity is not an authored vertex index")
                },
            }));
        }
        type SeenDcelEdge = (usize, usize, Option<usize>, usize);
        let mut seen: BTreeSet<SeenDcelEdge> = BTreeSet::new();
        let mut edge_rows = Vec::new();
        for vertex in &vertices {
            for edge in &vertex.incident {
                let key = (
                    edge.from.min(edge.to),
                    edge.from.max(edge.to),
                    edge.arc,
                    edge.segment,
                );
                if !seen.insert(key) {
                    continue;
                }
                let (Some(&from_id), Some(&to_id)) =
                    (index_to_id.get(&edge.from), index_to_id.get(&edge.to))
                else {
                    continue;
                };
                let (lo, hi) = if from_id <= to_id {
                    (from_id, to_id)
                } else {
                    (to_id, from_id)
                };
                let kind = if edge.arc.is_some() {
                    "arc"
                } else if from_id < authored_count as u64
                    && to_id < authored_count as u64
                    && (authored_directed.contains(&(from_id, to_id))
                        || authored_directed.contains(&(to_id, from_id)))
                {
                    "authored"
                } else {
                    "boundary"
                };
                let cells = fragment_of_cell
                    .get(&(leaf_index, face, lo, hi))
                    .cloned()
                    .unwrap_or_default();
                edge_rows.push(json!({
                    "from": from_id,
                    "to": to_id,
                    "kind": kind,
                    "left_cell": cells.first().copied(),
                    "right_cell": cells.get(1).copied(),
                }));
            }
        }
        out.push(json!({
            "leaf": leaf_index,
            "face": face,
            "vertices": vertex_rows,
            "edges": edge_rows,
        }));
    }
    out
}

fn stl_contains(point: Point, triangles: &[[Point; 3]]) -> Option<bool> {
    let mut hits = 0usize;
    for [a, b, c] in triangles {
        if ray_hits_triangle(point, RAY_DIRECTION, *a, *b, *c) {
            hits += 1;
        }
    }
    Some(hits % 2 == 1)
}

pub(crate) fn gm4_fragments_section(
    leaves: &[LeafSolid],
    fragments: &Fragments,
    census: &super::nclassify::ConflictCensus,
) -> Vec<Json> {
    let stl = reference_stl_path()
        .and_then(|path| std::fs::read(path).ok())
        .map_or_default(|data| parse_stl(&data));
    let stl_tolerance = 1.0e-3; // H-3: GM-4 packet M3 threshold (occ_stl null within 1e-3 of the reference STL), measurement only
    let conflict = census.conflict.as_ref();
    let mut out = Vec::new();
    for (index, fragment) in fragments.fragments().iter().enumerate() {
        let Some(geometry) = fragment.geometry() else {
            out.push(json!({"id": index, "reason": "the fragment carries no R3 geometry"}));
            continue;
        };
        let key = (geometry.provenance().leaf(), geometry.provenance().face());
        let area_model = fragment_area(geometry.vertices(), geometry.loops());
        let (area_uv, _chordal) = fragment_uv_area(leaves, geometry);
        let mut jacobian_sum = 0.0f64;
        let mut jacobian_count = 0usize;
        if let Some(surface) = surface_of(leaves, key) {
            for i in 0..9 {
                for j in 0..9 {
                    let uv = [i as f64 / 8.0, j as f64 / 8.0];
                    if let Some(normal) = surface_normal(&surface, uv) {
                        jacobian_sum += normal.magnitude();
                        jacobian_count += 1;
                    }
                }
            }
        }
        let jacobian_mean = (jacobian_count > 0).then(|| jacobian_sum / jacobian_count as f64);
        let sample = fragment_sample_point(geometry);
        let inradius = sample.and_then(|point| fragment_inradius(geometry, point));
        let other_leaf = (0..leaves.len()).find(|leaf| *leaf != key.0);
        let (pip_label, pip_axes) = match (sample, other_leaf.and_then(|leaf| leaves.get(leaf))) {
            (Some(point), Some(other)) => point_in_solid(point, other),
            _ => (None, [None; 3]),
        };
        let stl_distance = sample.and_then(|point| {
            stl.iter()
                .map(|[a, b, c]| point_triangle_distance(point, *a, *b, *c))
                .fold(None::<f64>, |best, value| {
                    Some(best.map_or(value, |current| current.min(value)))
                })
        });
        let occ_stl = match (sample, stl_distance) {
            (Some(point), Some(gap)) if gap > stl_tolerance => stl_contains(point, &stl),
            _ => None,
        };
        let propagated = census.labels.get(index).cloned().unwrap_or_default();
        let conflict_flag = conflict.is_some_and(|site| site.left == index || site.right == index);
        let area_uv_times_jacobian = area_uv
            .zip(jacobian_mean)
            .map(|(area, factor)| area * factor);
        out.push(json!({
            "id": index,
            "leaf": key.0,
            "face": key.1,
            "area_model": area_model,
            "area_uv": area_uv,
            "area_uv_times_jacobian": area_uv_times_jacobian,
            "sample": sample,
            "inradius": inradius,
            "labels": {
                "propagated": propagated,
                "conflict": conflict_flag,
                "pip_axes": pip_axes,
                "pip_unanimous": pip_label,
                "occ_stl": occ_stl,
            },
        }));
    }
    out
}

pub(crate) fn gm4_symmetry_section(leaves: &[LeafSolid], rows: &[SlitChainCensus]) -> Json {
    let mut faces: Vec<(usize, u32)> = rows.iter().map(|row| (row.leaf, row.face)).collect();
    faces.sort_unstable();
    faces.dedup();
    let (Some(&face_a), Some(&face_b)) = (faces.first(), faces.get(1)) else {
        return json!({"detected": false, "reason": "fewer than two slit faces"});
    };
    let mirror = best_reflection(leaves, face_a, face_b);
    let plane = mirror.get("plane_point").and_then(json_point);
    let normal = mirror.get("plane_normal").and_then(json_point);
    let (Some(plane), Some(normal)) = (plane, normal) else {
        return json!({"detected": false, "reason": "no mirror plane"});
    };
    let reflect = |point: Point| {
        let offset = sub(point, plane);
        sub(point, scale(normal, 2.0 * dot(offset, normal)))
    };
    let mut all_faces: Vec<(usize, u32)> = Vec::new();
    let mut centroids: Vec<((usize, u32), Point)> = Vec::new();
    for (leaf_index, leaf_solid) in leaves.iter().enumerate() {
        for face_index in 0..leaf_solid.boundary().faces().len() {
            let key = (leaf_index, face_index as u32);
            all_faces.push(key);
            let points = sampled_face_points(leaves, key);
            if points.is_empty() {
                continue;
            }
            let mut centroid = [0.0f64; 3];
            for point in &points {
                for (c, p) in centroid.iter_mut().zip(point.iter()) {
                    *c += *p;
                }
            }
            for c in &mut centroid {
                *c /= points.len() as f64;
            }
            centroids.push((key, centroid));
        }
    }
    let mut images = Vec::new();
    for (key, centroid) in &centroids {
        let target = reflect(*centroid);
        let mut best: Option<((usize, u32), f64)> = None;
        for (other_key, other_centroid) in &centroids {
            if other_key == key {
                continue;
            }
            let gap = distance(target, *other_centroid);
            if best.is_none_or(|(_, current)| gap < current) {
                best = Some((*other_key, gap));
            }
        }
        let Some((image_key, _)) = best else {
            continue;
        };
        let mut residual = 0.0f64;
        let mut any = false;
        if let Some(surface) = surface_of(leaves, image_key) {
            for point in sampled_face_points(leaves, *key) {
                let reflected = reflect(point);
                let target = Point3::new(reflected[0], reflected[1], reflected[2]);
                if let Some((u, v)) = surface.search_nearest_parameter(target, None, 20) {
                    if let Some(on_surface) = eval_surface(&surface, [u, v]) {
                        residual = residual.max(distance(reflected, on_surface));
                        any = true;
                    }
                }
            }
        }
        images.push(json!({
            "leaf": key.0,
            "face": key.1,
            "image_leaf": image_key.0,
            "image_face": image_key.1,
            "residual": any.then_some(residual),
        }));
    }
    images.sort_by_key(|image| {
        (
            image.get("leaf").and_then(Json::as_usize).unwrap_or(0),
            image.get("face").and_then(Json::as_usize).unwrap_or(0),
        )
    });
    json!({
        "detected": true,
        "plane_point": plane,
        "plane_normal": normal,
        "face_residual_max": mirror.get("face_residual_max").cloned().unwrap_or(Json::Null),
        "faces": images,
        "face_count": all_faces.len(),
    })
}

pub(crate) fn gm4_identity_audit_section(
    audit: &Gm4IdentityAudit,
    graph: &Gm4R4Graph,
    fragments: &Fragments,
) -> Json {
    let owner_of: Vec<usize> = fragments
        .fragments()
        .iter()
        .map(|fragment| {
            fragment
                .geometry()
                .map_or(0, |geometry| geometry.provenance().leaf())
        })
        .collect();
    let relabel_of: BTreeMap<(usize, u64, u64), &super::float_cover::Gm4Relabel> = audit
        .relabels
        .iter()
        .map(|relabel| ((relabel.leaf, relabel.cell.0, relabel.cell.1), relabel))
        .collect();
    let edges: Vec<Json> = graph
        .edges
        .iter()
        .map(|edge| {
            let owner = owner_of.get(edge.fragment).copied().unwrap_or(0);
            let relabel = relabel_of.get(&(owner, edge.cell.0, edge.cell.1));
            let local_fallback = audit.local_fallback_ids.contains(&edge.cell.0)
                || audit.local_fallback_ids.contains(&edge.cell.1);
            let rebuild = audit
                .rebuild_cells
                .contains(&(owner, edge.cell.0, edge.cell.1));
            json!({
                "fragment": edge.fragment,
                "neighbor": edge.neighbor,
                "kind": edge.kind,
                "cell": [edge.cell.0, edge.cell.1],
                "source_after": edge.source,
                "source_before": relabel.map(|item| item.source_before).or(Some(edge.source)),
                "relabel_case": relabel.map(|item| item.case),
                "local_fallback": local_fallback,
                "rebuild_fallback": rebuild,
            })
        })
        .collect();
    let assignments: Vec<Json> = graph
        .assignments
        .iter()
        .map(|assignment| {
            json!({
                "fragment": assignment.fragment,
                "bit": assignment.bit,
                "from": assignment.from,
                "cell": assignment.cell.map(|cell| [cell.0, cell.1]),
                "kind": assignment.kind,
            })
        })
        .collect();
    json!({
        "seed_groups": audit.seed_groups.iter().map(|group| json!({
            "root": group.root,
            "members": group.members.iter().map(|member| json!({
                "seed": member.seed,
                "identity": member.identity,
                "model": member.model,
                "to_root": member.to_root,
            })).collect::<Vec<Json>>(),
            "max_member_to_root": group.max_member_to_root,
            "diameter": group.diameter,
        })).collect::<Vec<Json>>(),
        "seed_ids": audit.seed_ids.iter().map(|seed| json!({
            "seed": seed.seed,
            "identity": seed.identity,
            "model": seed.model,
            "root": seed.root,
        })).collect::<Vec<Json>>(),
        "identity_drops": audit.identity_drops.iter().map(|drop| json!({
            "leaf": drop.leaf,
            "face": drop.face,
            "arc": drop.arc,
            "vertex": drop.vertex,
            "uv": drop.uv,
            "id": drop.id,
        })).collect::<Vec<Json>>(),
        "identity_conflicts": audit.identity_conflicts.iter().map(|conflict| json!({
            "leaf": conflict.leaf,
            "face": conflict.face,
            "dcel_vertex": conflict.dcel_vertex,
            "kept_id": conflict.kept_id,
            "dropped_id": conflict.dropped_id,
            "kept_model": conflict.kept_model,
            "dropped_model": conflict.dropped_model,
        })).collect::<Vec<Json>>(),
        "fallback_hits": {
            "authored": audit.fallback_hits.authored,
            "canonical": audit.fallback_hits.canonical,
            "local_vertex": audit.fallback_hits.local_vertex,
            "local_position": audit.fallback_hits.local_position,
        },
        "local_id_collisions": audit.local_id_collisions.iter().map(|item| json!({
            "leaf": item.leaf,
            "face": item.face,
            "local_id": item.local_id,
            "a_uv": item.a_uv,
            "b_uv": item.b_uv,
            "a_model": item.a_model,
            "b_model": item.b_model,
            "distance": item.distance,
        })).collect::<Vec<Json>>(),
        "relabels": audit.relabels.iter().map(|item| json!({
            "leaf": item.leaf,
            "face": item.face,
            "cell": [item.cell.0, item.cell.1],
            "from": item.from,
            "to": item.to,
            "from_id": item.from_id,
            "to_id": item.to_id,
            "case": item.case,
            "bits_miss_endpoints": item.bits_miss_endpoints,
            "off_boundary_endpoints": item.off_boundary_endpoints,
            "source_before": item.source_before,
            "source_after": item.source_after,
        })).collect::<Vec<Json>>(),
        "slit_drops": audit.slit_drops.iter().map(|item| json!({
            "leaf": item.leaf,
            "face": item.face,
            "id_a": item.id_a,
            "id_b": item.id_b,
            "fallback": item.fallback,
        })).collect::<Vec<Json>>(),
        "rebuild_fallbacks": audit.rebuild_fallbacks.iter().map(|item| json!({
            "leaf": item.leaf,
            "face": item.face,
            "ids": item.ids.clone(),
        })).collect::<Vec<Json>>(),
        "r4_graph": {
            "edges": edges,
            "seeds": graph.seeds.iter().map(|seed| json!({
                "fragment": seed.fragment,
                "bit": seed.bit,
            })).collect::<Vec<Json>>(),
            "assignments": assignments,
        },
    })
}

/// WIT-1: the deterministic runtime-witness snapshot embedded in the GM-4 dump.
pub(crate) fn gm4_witness_section() -> Json {
    let snapshot = super::witness::snapshot();
    let events: Vec<Json> = snapshot
        .events
        .iter()
        .map(|((site, what), count)| {
            json!({
                "site": *site,
                "what": *what,
                "count": *count,
            })
        })
        .collect();
    let margins: Vec<Json> = snapshot
        .margins
        .iter()
        .map(|(site, record)| {
            let [b0, b1, b2, b3] = record.bins;
            json!({
                "site": *site,
                "bins": [b0, b1, b2, b3],
                "decisions": record.decisions,
                "min_cliff": record.min_cliff,
            })
        })
        .collect();
    json!({
        "events": events,
        "margins": margins,
    })
}

/// GM-2B: the row-generic layered dump (see [`super::geomap_rows`]).
pub fn gm2_row_dump(leaves: &[LeafSolid], raw_leaves: &[LeafSolid]) -> String {
    super::geomap_rows::row_dump(leaves, raw_leaves)
}

/// GM-4: the read-only cover dump for one realization row.
pub fn gm4_cover_dump(leaves: &[LeafSolid], raw_leaves: &[LeafSolid]) -> Result<String, String> {
    let tau_in = truck_epistemics::Policy::default_construction().tau_in;
    let contacts = nary_contact(leaves).map_err(|cause| format!("R2 refused: {cause:?}"))?;
    let upgraded = upgrade_contacts(leaves, &contacts);
    let fragments =
        nary_split(leaves, &upgraded).map_err(|cause| format!("R3 refused: {cause:?}"))?;
    let state = trace_state(leaves, contacts.pairs());
    let trace = trace_operands(leaves, contacts.pairs(), &state);
    let chains = slit_chains(leaves, contacts.pairs(), &state);
    let rows = slit_census(leaves, &fragments, &chains);
    let dcel = slit_dcel_vertices(leaves, contacts.pairs(), &state);
    let conflict_census = nary_conflict_census(&fragments, leaves);
    let conflict = r4_conflict_site(leaves, &fragments, &rows);
    let audit = gm4_identity_audit(leaves, contacts.pairs(), &state);
    let graph = gm4_r4_graph(&fragments, leaves);

    let mut crossed: Vec<(usize, u32)> = Vec::new();
    for (leaf, row) in state.iter().enumerate() {
        for (face, mark) in row.iter().enumerate() {
            if *mark != 0 {
                crossed.push((leaf, face as u32));
            }
        }
    }
    crossed.sort_unstable();

    let leaves_json: Vec<Json> = leaves
        .iter()
        .enumerate()
        .map(|(index, leaf)| {
            json!({
                "leaf": index,
                "name": leaf.witness().to_string(),
                "raw_name": raw_leaves.get(index).map(|raw| raw.witness().to_string()),
            })
        })
        .collect();

    let r4_json = match &conflict {
        Some(site) => json!({
            "measured": true,
            "conflict": {
                "left": site.site.left,
                "right": site.site.right,
                "cell": [site.site.cell.0, site.site.cell.1],
                "cell_kind": site.site.kind,
                "left_leaf": site.site.left_leaf,
                "left_face": site.site.left_face,
                "right_leaf": site.site.right_leaf,
                "right_face": site.site.right_face,
                "left_root": site.site.left_root,
                "right_root": site.site.right_root,
                "left_labels": site.site.left_labels.clone(),
                "right_labels": site.site.right_labels.clone(),
                "incoming_labels": site.site.incoming_labels.clone(),
                "path_left": path_steps(&site.site.path_left),
                "path_right": path_steps(&site.site.path_right),
            },
            "row": site.row,
        }),
        None => json!({"measured": false, "reason": "R4 passes"}),
    };

    let mut map: BTreeMap<String, Json> = BTreeMap::new();
    map.insert("schema".to_string(), json!("gm4/1.1"));
    map.insert("packet".to_string(), json!("GM-4"));
    map.insert("tau_in".to_string(), json!(tau_in));
    map.insert("leaves".to_string(), json!(leaves_json));
    map.insert(
        "faces".to_string(),
        json!(gm4_faces_section(leaves, &crossed)),
    );
    map.insert("vertices".to_string(), json!(gm4_vertices_section(leaves)));
    map.insert(
        "shared_edges".to_string(),
        json!(gm4_shared_edges_section(leaves)),
    );
    map.insert(
        "seeds".to_string(),
        json!(gm4_seeds_section(leaves, &trace, &rows, &audit)),
    );
    map.insert(
        "arcs".to_string(),
        json!(gm4_arcs_section(leaves, &trace, &rows, &audit)),
    );
    map.insert(
        "dcel".to_string(),
        json!(gm4_dcel_section(leaves, &dcel, &fragments)),
    );
    map.insert(
        "fragments".to_string(),
        json!(gm4_fragments_section(leaves, &fragments, &conflict_census)),
    );
    map.insert("r4".to_string(), r4_json);
    map.insert("symmetry".to_string(), gm4_symmetry_section(leaves, &rows));
    map.insert(
        "identity_audit".to_string(),
        gm4_identity_audit_section(&audit, &graph, &fragments),
    );
    map.insert("witness".to_string(), gm4_witness_section());
    map.insert(
        "notes".to_string(),
        json!({
            "grade": "FloatDecided diagnostics; no value is certified",
            "r4_graph": "R4 adjacency and BFS assignment record from gm4_r4_graph",
            "atlas": "every representation the dump can produce; unproducible fields are null",
            "gm2a": "gm4/1.1 adds per-seed normals, SSI/edge tangents, carrier labels, sliver and span fields, and per-arc model/uv polylines",
        }),
    );
    Ok(Json::Object(map).render_document())
}

fn fragment_uv_area(
    leaves: &[LeafSolid],
    geometry: &super::nary::FragmentGeometry,
) -> (Option<f64>, Option<f64>) {
    let key = (geometry.provenance().leaf(), geometry.provenance().face());
    let Some(surface) = surface_of(leaves, key) else {
        return (None, None);
    };
    let mut uv_vertices: Vec<[f64; 2]> = Vec::with_capacity(geometry.vertices().len());
    for vertex in geometry.vertices() {
        let target = Point3::new(vertex[0], vertex[1], vertex[2]);
        match surface.search_nearest_parameter(target, None, 20) {
            Some((u, v)) => uv_vertices.push([u, v]),
            None => return (None, None),
        }
    }
    let Some(outer) = geometry.loops().first() else {
        return (None, None);
    };
    let mut uv_area = 0.0;
    for index in 1..outer.len().saturating_sub(1) {
        let (Some(&a), Some(&b), Some(&c)) = (
            outer.first().and_then(|&i| uv_vertices.get(i)),
            outer.get(index).and_then(|&i| uv_vertices.get(i)),
            outer.get(index + 1).and_then(|&i| uv_vertices.get(i)),
        ) else {
            continue;
        };
        uv_area += 0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs();
    }
    let mut chordal = 0.0f64;
    for index in 1..outer.len().saturating_sub(1) {
        let (Some(ia), Some(ib), Some(ic)) = (
            outer.first().copied(),
            outer.get(index).copied(),
            outer.get(index + 1).copied(),
        ) else {
            continue;
        };
        let (Some(&a), Some(&b), Some(&c), Some(&ua), Some(&ub), Some(&uc)) = (
            geometry.vertices().get(ia),
            geometry.vertices().get(ib),
            geometry.vertices().get(ic),
            uv_vertices.get(ia),
            uv_vertices.get(ib),
            uv_vertices.get(ic),
        ) else {
            continue;
        };
        let centroid = [
            (a[0] + b[0] + c[0]) / 3.0,
            (a[1] + b[1] + c[1]) / 3.0,
            (a[2] + b[2] + c[2]) / 3.0,
        ];
        let uv_centroid = [(ua[0] + ub[0] + uc[0]) / 3.0, (ua[1] + ub[1] + uc[1]) / 3.0];
        if let Some(point) = eval_surface(&surface, uv_centroid) {
            chordal = chordal.max(distance(centroid, point));
        }
    }
    (
        uv_area.is_finite().then_some(uv_area),
        chordal.is_finite().then_some(chordal),
    )
}

fn fragment_row(leaves: &[LeafSolid], fragments: &Fragments, index: usize) -> Value {
    let Some(geometry) = fragments
        .get(index)
        .and_then(|fragment| fragment.geometry())
    else {
        return json!({"fragment": index});
    };
    let model_area = fragment_area(geometry.vertices(), geometry.loops());
    let (uv_area, chordal) = fragment_uv_area(leaves, geometry);
    json!({
        "fragment": index,
        "leaf": geometry.provenance().leaf(),
        "face": geometry.provenance().face(),
        "area_model": model_area,
        "area_uv": uv_area,
        "triangulation": "outer-loop fan; area_model is the exact Newell fan area, area_uv is the planar fan in the face parameterization",
        "chordal_bound": chordal,
        "vertices": geometry.vertices().len(),
        "loops": geometry.loops().len(),
        "ids": geometry.ids().to_vec(),
    })
}

fn path_steps(steps: &[super::nclassify::ConflictStep]) -> Value {
    json!(steps
        .iter()
        .map(|step| json!({
            "fragment": step.fragment,
            "leaf": step.leaf,
            "face": step.face,
            "crossed_cell": [step.crossed_cell.0, step.crossed_cell.1],
            "cell_kind": step.kind,
        }))
        .collect::<Vec<Value>>())
}

fn l1_section(
    leaves: &[LeafSolid],
    fragments: &Fragments,
    conflict: Option<&ConflictSite>,
    row: Option<&'static str>,
) -> Value {
    let Some(site) = conflict else {
        return json!({
            "conflict": Value::Null,
            "row": "none",
            "meaning": "R4 passes; no conflict site",
        });
    };
    json!({
        "conflict": {
            "left": fragment_row(leaves, fragments, site.left),
            "right": fragment_row(leaves, fragments, site.right),
            "cell": [site.cell.0, site.cell.1],
            "cell_kind": site.kind,
            "path_left": {
                "root": site.left_root,
                "steps": path_steps(&site.path_left),
            },
            "path_right": {
                "root": site.right_root,
                "steps": path_steps(&site.path_right),
            },
            "left_labels": site.left_labels.clone(),
            "right_labels": site.right_labels.clone(),
            "incoming_labels": site.incoming_labels.clone(),
        },
        "row": row.unwrap_or("C5"),
    })
}

fn l2_section(rows: &[SlitChainCensus]) -> Value {
    let mut by_face: BTreeMap<(usize, u32), usize> = BTreeMap::new();
    let mut by_row: BTreeMap<&'static str, usize> = BTreeMap::new();
    for row in rows {
        *by_face.entry((row.leaf, row.face)).or_insert(0) += 1;
        *by_row.entry(row.row).or_insert(0) += 1;
    }
    let chains: Vec<Value> = rows
        .iter()
        .map(|row| {
            json!({
                "leaf": row.leaf,
                "face": row.face,
                "partner_leaf": row.partner_leaf,
                "partner_face": row.partner_face,
                "segments": row.segments,
                "row": row.row,
                "duplicate_arc": row.duplicate_arc,
                "arc_records": row.arc_records,
                "records_with_shared_ends": row.records_with_shared_ends,
                "surface": {
                    "kind": row.surface_kind,
                    "degrees": row.degrees.map(|(u, v)| vec![u, v]),
                    "periodic_u": row.periodic_u,
                    "periodic_v": row.periodic_v,
                    "closed_u": row.closed_u,
                    "closed_v": row.closed_v,
                    "seam_u": row.seam_u,
                    "seam_v": row.seam_v,
                },
                "length": row.length,
                "chord": row.chord,
                "vertex_ids": row.vertex_ids.clone(),
                "straightness": row.straightness,
                "min_cross": row.min_cross,
                "max_cross": row.max_cross,
                "trim": {
                    "max_own": row.trim_max_own,
                    "max_partner": row.trim_max_partner,
                    "fraction_within_tau": row.trim_fraction_within_tau,
                },
                "ruling_angle_deg": {
                    "own": row.ruling_angle_own_deg,
                    "partner": row.ruling_angle_partner_deg,
                },
                "ends": row.ends.iter().map(|end| json!({
                    "model": end.model,
                    "uv": end.uv,
                    "side_distance_uv": end.side_distance_uv,
                    "side_distance_model": end.side_distance_model,
                    "other_arc_distance": end.other_arc_distance,
                    "partner_trim_distance": end.partner_trim_distance,
                    "partner_leaf": end.partner_leaf,
                    "partner_face": end.partner_face,
                    "arc_id": end.arc_id,
                    "seed": end.seed.map(|seed| json!({
                        "edge_leaf": seed.0,
                        "edge_lo": seed.1,
                        "edge_hi": seed.2,
                        "other_leaf": seed.3,
                        "other_face": seed.4,
                        "root": seed.5,
                    })),
                    "is_seed": end.is_seed,
                    "cross": end.cross,
                })).collect::<Vec<Value>>(),
            })
        })
        .collect();
    json!({
        "chains": rows.len(),
        "by_face": by_face.iter().map(|((leaf, face), count)| json!({
            "leaf": *leaf,
            "face": *face,
            "chains": *count,
        })).collect::<Vec<Value>>(),
        "by_row": by_row,
        "rows": chains,
    })
}

fn sampled_face_points(leaves: &[LeafSolid], key: (usize, u32)) -> Vec<Point> {
    let Some(surface) = surface_of(leaves, key) else {
        return Vec::new();
    };
    let mut points = Vec::new();
    for i in 0..5 {
        for j in 0..5 {
            let uv = [i as f64 / 4.0, j as f64 / 4.0];
            if let Some(point) = eval_surface(&surface, uv) {
                points.push(point);
            }
        }
    }
    points
}

fn best_reflection(leaves: &[LeafSolid], left: (usize, u32), right: (usize, u32)) -> Value {
    let source = sampled_face_points(leaves, left);
    let target = sampled_face_points(leaves, right);
    if source.is_empty() || target.is_empty() {
        return json!({"measured": false});
    }
    let centroid = |points: &[Point]| {
        let mut sum = [0.0; 3];
        for point in points {
            sum = [sum[0] + point[0], sum[1] + point[1], sum[2] + point[2]];
        }
        let scale = points.len() as f64;
        [sum[0] / scale, sum[1] / scale, sum[2] / scale]
    };
    let source_centroid = centroid(&source);
    let target_centroid = centroid(&target);
    let Some(normal) = normalize(sub(target_centroid, source_centroid)) else {
        return json!({"measured": false});
    };
    let plane_point = scale(add(source_centroid, target_centroid), 0.5);
    let reflect = |point: Point| {
        let offset = sub(point, plane_point);
        sub(point, scale(normal, 2.0 * dot(offset, normal)))
    };
    let mut residual_max = 0.0f64;
    let mut residuals = Vec::new();
    if let Some(surface) = surface_of(leaves, right) {
        for point in &source {
            let reflected = reflect(*point);
            let target_point = Point3::new(reflected[0], reflected[1], reflected[2]);
            if let Some((u, v)) = surface.search_nearest_parameter(target_point, None, 20) {
                if let Some(on_surface) = eval_surface(&surface, [u, v]) {
                    let residual = distance(reflected, on_surface);
                    residual_max = residual_max.max(residual);
                    residuals.push(residual);
                }
            }
        }
    }
    json!({
        "measured": true,
        "plane_point": plane_point,
        "plane_normal": normal,
        "face_residual_max": residual_max,
        "face_residual_count": residuals.len(),
    })
}

fn json_point(value: &Json) -> Option<Point> {
    let values = value.as_array()?;
    if values.len() != 3 {
        return None;
    }
    Some([
        values.first().and_then(Json::as_f64)?,
        values.get(1).and_then(Json::as_f64)?,
        values.get(2).and_then(Json::as_f64)?,
    ])
}

fn l3_section(leaves: &[LeafSolid], rows: &[SlitChainCensus]) -> Value {
    let mut faces: Vec<(usize, u32)> = rows.iter().map(|row| (row.leaf, row.face)).collect();
    faces.sort_unstable();
    faces.dedup();
    let [left, right, ..] = *faces.as_slice() else {
        return json!({"measured": false, "reason": "fewer than two slit faces"});
    };
    let face_mirror = best_reflection(leaves, left, right);
    let left_row = rows.iter().find(|row| (row.leaf, row.face) == left);
    let right_row = rows.iter().find(|row| (row.leaf, row.face) == right);
    let plane = face_mirror.get("plane_point").and_then(json_point);
    let normal = face_mirror.get("plane_normal").and_then(json_point);
    let chain_residual = match (left_row, right_row, plane, normal) {
        (Some(left_row), Some(right_row), Some(plane), Some(normal)) => {
            let mut max = 0.0f64;
            for end in &left_row.ends {
                let offset = sub(end.model, plane);
                let reflected = sub(end.model, scale(normal, 2.0 * dot(offset, normal)));
                let minimum = right_row
                    .ends
                    .iter()
                    .map(|other| distance(reflected, other.model))
                    .fold(f64::INFINITY, f64::min);
                if minimum.is_finite() {
                    max = max.max(minimum);
                }
            }
            Some(max)
        }
        _ => None,
    };
    let same_row = match (left_row, right_row) {
        (Some(left), Some(right)) => left.row == right.row,
        _ => false,
    };
    json!({
        "faces": Value::Array(vec![
            json!({"leaf": left.0, "face": left.1}),
            json!({"leaf": right.0, "face": right.1}),
        ]),
        "face_mirror": face_mirror,
        "chain_mirror_residual_max": chain_residual,
        "same_row": same_row,
        "left_row": left_row.map(|row| row.row),
        "right_row": right_row.map(|row| row.row),
    })
}

fn face_inside(leaves: &[LeafSolid], key: (usize, u32)) -> impl Fn([f64; 2]) -> bool {
    let trim = leaves
        .get(key.0)
        .and_then(|leaf| face_trim(leaf, FaceRef::new(key.0, key.1)));
    move |uv| trim.as_ref().is_some_and(|trim| trim.contains_strict(uv))
}

fn adjacent_partner_face(leaves: &[LeafSolid], key: (usize, u32), uv: [f64; 2]) -> Option<u32> {
    let leaf = leaves.get(key.0)?;
    let face = leaf.boundary().faces().get(key.1 as usize)?;
    let polygon = face_uv(leaf.boundary(), face)?;
    let mut best: Option<(f64, usize)> = None;
    for index in 0..polygon.len() {
        let a = *polygon.get(index)?;
        let b = *polygon.get((index + 1) % polygon.len())?;
        let distance = point_segment_distance_2d(a, b, uv);
        if best.is_none_or(|(current, _)| distance < current) {
            best = Some((distance, index));
        }
    }
    let (_, index) = best?;
    let loop_ = face.loop_();
    let a = *loop_.get(index)?;
    let b = *loop_.get((index + 1) % loop_.len())?;
    for (candidate, other) in leaf.boundary().faces().iter().enumerate() {
        if candidate == key.1 as usize {
            continue;
        }
        let other_loop = other.loop_();
        for step in 0..other_loop.len() {
            let (Some(&from), Some(&to)) = (
                other_loop.get(step),
                other_loop.get((step + 1) % other_loop.len()),
            ) else {
                continue;
            };
            if (from == a && to == b) || (from == b && to == a) {
                return Some(candidate as u32);
            }
        }
    }
    None
}

fn march_stop_label(stop: MarchStop) -> &'static str {
    stop.label()
}

fn l4_section(
    leaves: &[LeafSolid],
    _pairs: &[super::nary::FacePairContact],
    trace: &TraceOutcome,
    rows: &[SlitChainCensus],
) -> Value {
    let tau_in = truck_epistemics::Policy::default_construction().tau_in;
    let mut items = Vec::new();
    for row in rows {
        let own = (row.leaf, row.face);
        for (slot, end) in row.ends.iter().enumerate() {
            let Some(own_surface) = surface_of(leaves, own) else {
                continue;
            };
            let end_partner = (end.partner_leaf, end.partner_face);
            let mut partner = end_partner;
            let mut own_uv = end.uv;
            let direction = {
                let opposite = if slot == 0 {
                    row.ends.get(1)
                } else {
                    row.ends.first()
                };
                opposite
                    .and_then(|other| normalize(sub(end.model, other.model)))
                    .unwrap_or([1.0, 0.0, 0.0])
            };
            let mut model = end.model;
            let mut stops: Vec<&'static str> = Vec::new();
            let mut total_length = 0.0f64;
            let mut max_eta = 0.0f64;
            let mut points = 0usize;
            let mut finished = false;
            for _hop in 0..8 {
                let Some(partner_surface) = surface_of(leaves, partner) else {
                    break;
                };
                let Some((pu, pv)) = partner_surface.search_nearest_parameter(
                    Point3::new(model[0], model[1], model[2]),
                    None,
                    20,
                ) else {
                    break;
                };
                let partner_uv = [pu, pv];
                let own_inside = face_inside(leaves, own);
                let partner_inside = face_inside(leaves, partner);
                let outcome = march_intersection(
                    &own_surface,
                    &partner_surface,
                    (own_uv, partner_uv),
                    Vector3::new(direction[0], direction[1], direction[2]),
                    own_inside,
                    partner_inside,
                    |_| false,
                    tau_in,
                );
                stops.push(march_stop_label(outcome.stop));
                total_length += outcome.length;
                max_eta = max_eta.max(outcome.eta);
                points += outcome.points.len();
                let Some(last) = outcome.points.last() else {
                    finished = true;
                    break;
                };
                own_uv = last.uv0;
                let last_partner_uv = last.uv1;
                if let Some(point) = eval_surface(&own_surface, own_uv) {
                    model = point;
                }
                if outcome.stop != MarchStop::PartnerDomain {
                    finished = true;
                    break;
                }
                let Some(next_face) = adjacent_partner_face(leaves, partner, last_partner_uv)
                else {
                    finished = true;
                    break;
                };
                partner = (partner.0, next_face);
                if let Some(next_surface) = surface_of(leaves, partner) {
                    if let Some((u, v)) = next_surface.search_nearest_parameter(
                        Point3::new(model[0], model[1], model[2]),
                        None,
                        20,
                    ) {
                        let _ = (u, v);
                    }
                }
            }
            let seed_hit = trace
                .seeds
                .iter()
                .any(|seed| distance(seed.model, model) <= tau_in);
            let terminated = if seed_hit {
                "seed"
            } else if stops.last() == Some(&"singular") {
                "singular"
            } else if stops.last() == Some(&"met_arc") {
                "existing_arc"
            } else if finished {
                "face_side_or_stop"
            } else {
                "hop_limit"
            };
            items.push(json!({
                "leaf": row.leaf,
                "face": row.face,
                "end": slot,
                "start": {"model": end.model, "uv": end.uv},
                "partner": {"leaf": end_partner.0, "face": end_partner.1},
                "stops": stops,
                "length": total_length,
                "max_newton_residual": max_eta,
                "points": points,
                "end_model": model,
                "termination": terminated,
                "grade": "FloatDecided",
            }));
        }
    }
    json!({
        "marches": items,
        "note": "diagnostic only; never feeds the cover or any production structure",
    })
}

fn parse_stl(data: &[u8]) -> Vec<[Point; 3]> {
    let Some(header_count) = data.get(80..84) else {
        return Vec::new();
    };
    let Ok(count_bytes) = <[u8; 4]>::try_from(header_count) else {
        return Vec::new();
    };
    let count = u32::from_le_bytes(count_bytes) as usize;
    let mut triangles = Vec::with_capacity(count);
    for index in 0..count {
        let base = 84 + index * 50;
        if base + 50 > data.len() {
            break;
        }
        let mut corners = [[0.0f64; 3]; 3];
        let mut valid = true;
        for (corner_idx, corner) in corners.iter_mut().enumerate() {
            for (axis_idx, coord) in corner.iter_mut().enumerate() {
                let offset = base + 12 + corner_idx * 12 + axis_idx * 4;
                let Some(bytes) = data.get(offset..offset + 4) else {
                    valid = false;
                    break;
                };
                let Ok(float_bytes) = <[u8; 4]>::try_from(bytes) else {
                    valid = false;
                    break;
                };
                let value = f32::from_le_bytes(float_bytes) as f64;
                if !value.is_finite() {
                    valid = false;
                    break;
                }
                *coord = value;
            }
        }
        if valid {
            triangles.push(corners);
        }
    }
    triangles
}

fn reference_stl_path() -> Option<std::path::PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    let candidates = [
        cwd.join("loop/references/f1_monocoque_cut_occ.stl"),
        cwd.join("../loop/references/f1_monocoque_cut_occ.stl"),
        cwd.join("../../loop/references/f1_monocoque_cut_occ.stl"),
    ];
    candidates.into_iter().find(|path| path.exists())
}

fn l5_section(
    leaves: &[LeafSolid],
    fragments: &Fragments,
    census: &super::nclassify::ConflictCensus,
) -> Value {
    let Some(site) = census.conflict.as_ref() else {
        return json!({"measured": false, "reason": "R4 passes"});
    };
    let start = site.right;
    let owner = fragments
        .get(start)
        .and_then(|fragment| fragment.geometry())
        .map_or(site.right_leaf, |geometry| geometry.provenance().leaf());
    type OwnerEdgeUseMap = BTreeMap<(usize, u64, u64), Vec<usize>>;
    let mut uses: OwnerEdgeUseMap = BTreeMap::new();
    for (index, fragment) in fragments.fragments().iter().enumerate() {
        let Some(geometry) = fragment.geometry() else {
            continue;
        };
        if geometry.provenance().leaf() != owner {
            continue;
        }
        for (from, to) in geometry.edges() {
            if from == to {
                continue;
            }
            let key = if from < to {
                (owner, from, to)
            } else {
                (owner, to, from)
            };
            uses.entry(key).or_default().push(index);
        }
    }
    let mut adjacency: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for members in uses.values() {
        for &left in members {
            for &right in members {
                if left != right {
                    adjacency.entry(left).or_default().insert(right);
                }
            }
        }
    }
    let mut component = Vec::new();
    let mut visited = BTreeSet::new();
    let mut stack = vec![start];
    visited.insert(start);
    while let Some(index) = stack.pop() {
        component.push(index);
        if let Some(neighbors) = adjacency.get(&index) {
            for &neighbor in neighbors {
                if visited.insert(neighbor) {
                    stack.push(neighbor);
                }
            }
        }
    }
    component.sort_unstable();

    let partner_leaf = leaves
        .iter()
        .enumerate()
        .find(|(index, _)| *index != owner)
        .map(|(index, _)| index);
    let stl = reference_stl_path()
        .and_then(|path| std::fs::read(path).ok())
        .map_or_default(|data| parse_stl(&data));
    let stl_tolerance = 1.0e-3; // REF-1 bbox_abs tolerance

    let mut items = Vec::new();
    let mut at_risk_area = 0.0f64;
    let mut component_area = 0.0f64;
    for &index in &component {
        let Some(geometry) = fragments
            .get(index)
            .and_then(|fragment| fragment.geometry())
        else {
            continue;
        };
        let area = fragment_area(geometry.vertices(), geometry.loops());
        component_area += area;
        let label_before = census.labels.get(index).cloned().unwrap_or_default();
        let label_after = census
            .alternate_labels
            .get(index)
            .cloned()
            .unwrap_or_default();
        let mut point_label = None;
        let mut rays = [None; 3];
        let mut boundary_distance = None;
        let mut sample = None;
        let mut inradius = None;
        if let Some(other) = partner_leaf.and_then(|other| leaves.get(other)) {
            if let Some(point) = fragment_sample_point(geometry) {
                sample = Some(point);
                inradius = fragment_inradius(geometry, point);
                let (agree, ray_values) = point_in_solid(point, other);
                point_label = agree;
                rays = ray_values;
                boundary_distance = fan_distance_within(point, other, 1.0e6);
            }
        }
        let stl_distance = sample.and_then(|point| {
            stl.iter()
                .map(|[a, b, c]| point_triangle_distance(point, *a, *b, *c))
                .fold(None::<f64>, |best, value| {
                    Some(best.map_or(value, |current| current.min(value)))
                })
        });
        let stl_on_boundary = stl_distance.is_some_and(|value| value <= stl_tolerance);
        let partner_bit = partner_leaf;
        let disagreement = label_before != label_after
            || partner_bit.is_some_and(|bit| {
                label_before.get(bit).copied().flatten() != point_label
                    || label_after.get(bit).copied().flatten() != point_label
            });
        if disagreement {
            at_risk_area += area;
        }
        items.push(json!({
            "fragment": index,
            "leaf": geometry.provenance().leaf(),
            "face": geometry.provenance().face(),
            "area_model": area,
            "label_before": label_before,
            "label_after": label_after,
            "point_label": point_label,
            "rays": rays,
            "sample": sample,
            "inradius": inradius,
            "sample_distance_to_partner_boundary": boundary_distance,
            "stl_distance": stl_distance,
            "stl_on_boundary": stl_on_boundary,
            "disagrees": disagreement,
        }));
    }
    let total_area: f64 = fragments
        .fragments()
        .iter()
        .filter_map(|fragment| fragment.geometry())
        .map(|geometry| fragment_area(geometry.vertices(), geometry.loops()))
        .sum();
    let component_count = component.len();
    json!({
        "start": start,
        "owner": owner,
        "component_fragments": component,
        "component_count": component_count,
        "component_area_model": component_area,
        "at_risk_area_model": at_risk_area,
        "cut_surface_area_model": total_area,
        "at_risk_ratio": if total_area > 0.0 { at_risk_area / total_area } else { 0.0 },
        "reference_stl": {
            "read": !stl.is_empty(),
            "triangles": stl.len(),
            "tolerance": stl_tolerance,
        },
        "note": "labels and point-in-solid are FloatDecided diagnostics; nothing is certified",
        "fragments": items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    trait TestExpect<T> {
        #[track_caller]
        fn must(self, msg: &str) -> T;
    }

    impl<T> TestExpect<T> for Option<T> {
        #[track_caller]
        fn must(self, msg: &str) -> T {
            match self {
                Some(v) => v,
                None => panic!("{msg}"),
            }
        }
    }

    impl<T, E: std::fmt::Debug> TestExpect<T> for Result<T, E> {
        #[track_caller]
        fn must(self, msg: &str) -> T {
            match self {
                Ok(v) => v,
                Err(err) => panic!("{msg}: {err:?}"),
            }
        }
    }
    fn cube_vertices() -> Vec<[f64; 3]> {
        vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ]
    }

    fn cube_loops() -> Vec<Vec<usize>> {
        vec![
            vec![0, 3, 2, 1],
            vec![4, 5, 6, 7],
            vec![0, 1, 5, 4],
            vec![1, 2, 6, 5],
            vec![2, 3, 7, 6],
            vec![3, 0, 4, 7],
        ]
    }

    fn plain_cube() -> LeafSolid {
        let faces: Vec<(Vec<usize>, Vec<CarrierClass>)> = cube_loops()
            .into_iter()
            .map(|loop_| (loop_, vec![CarrierClass::Line; 4]))
            .collect();
        let boundary = LeafBoundary::from_parts(cube_vertices(), faces)
            .must("the outward unit cube is closed and oriented");
        LeafSolid::from_boundary(1, boundary)
    }

    /// A cube whose every face carries the exact planar net; `permute` names a
    /// face whose `loop_uv` is deliberately transposed, `flip` names a face
    /// whose net parameterization is deliberately reversed.
    fn netted_cube(permute: Option<usize>, flip: Option<usize>) -> LeafSolid {
        let vertices = cube_vertices();
        let mut faces = Vec::new();
        for (index, loop_) in cube_loops().into_iter().enumerate() {
            let corners: Vec<[f64; 3]> = loop_.iter().map(|i| vertices[*i]).collect();
            let points = if flip == Some(index) {
                vec![corners[0], corners[3], corners[1], corners[2]]
            } else {
                vec![corners[0], corners[1], corners[3], corners[2]]
            };
            let loop_uv = if permute == Some(index) {
                vec![[1.0, 0.0], [0.0, 0.0], [0.0, 1.0], [1.0, 1.0]]
            } else {
                vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
            };
            let net = RationalNet::from_parts(
                1,
                1,
                vec![0.0, 0.0, 1.0, 1.0],
                vec![0.0, 0.0, 1.0, 1.0],
                points,
                vec![1.0; 4],
                loop_uv,
            )
            .must("the planar net is well formed");
            faces.push((loop_, vec![CarrierClass::Line; 4], Some(net)));
        }
        let boundary = LeafBoundary::from_parts_with_nets(vertices, faces)
            .must("the netted cube is closed and oriented");
        LeafSolid::from_boundary(2, boundary)
    }

    fn cylinder() -> LeafSolid {
        const SIDES: usize = 8;
        let mut vertices = Vec::with_capacity(2 * SIDES);
        for z in [0.0, 1.0] {
            for side in 0..SIDES {
                let angle = std::f64::consts::TAU * side as f64 / SIDES as f64;
                vertices.push([angle.cos(), angle.sin(), z]);
            }
        }
        let mut faces: Vec<(Vec<usize>, Vec<CarrierClass>)> = Vec::new();
        let bottom: Vec<usize> = (0..SIDES).rev().collect();
        faces.push((bottom, vec![CarrierClass::Line; SIDES]));
        let top: Vec<usize> = (SIDES..2 * SIDES).collect();
        faces.push((top, vec![CarrierClass::Line; SIDES]));
        for side in 0..SIDES {
            let next = (side + 1) % SIDES;
            faces.push((
                vec![side, next, SIDES + next, SIDES + side],
                vec![CarrierClass::Line; 4],
            ));
        }
        let boundary = LeafBoundary::from_parts(vertices, faces)
            .must("the faceted cylinder is closed and oriented");
        LeafSolid::from_boundary(3, boundary)
    }

    fn chain(
        leaf: usize,
        face: u32,
        partner_face: u32,
        points: &[([f64; 2], [f64; 3])],
        duplicate: bool,
    ) -> SlitChainObservation {
        SlitChainObservation {
            leaf,
            face,
            partner_leaf: leaf,
            partner_face,
            segments: points.len().saturating_sub(1),
            vertices: points
                .iter()
                .enumerate()
                .map(
                    |(index, (uv, model))| super::super::float_cover::SlitVertex {
                        id: 100 + index as u64,
                        uv: *uv,
                        model: *model,
                    },
                )
                .collect(),
            duplicate_arc: duplicate,
            arc_records: 1,
            records_with_shared_ends: 0,
            endpoint_seeds: vec![None, None],
        }
    }

    fn translated_cube(offset: f64) -> LeafSolid {
        let vertices: Vec<[f64; 3]> = cube_vertices()
            .into_iter()
            .map(|vertex| [vertex[0] + offset, vertex[1] + offset, vertex[2] + offset])
            .collect();
        let faces: Vec<(Vec<usize>, Vec<CarrierClass>)> = cube_loops()
            .into_iter()
            .map(|loop_| (loop_, vec![CarrierClass::Line; 4]))
            .collect();
        let boundary = LeafBoundary::from_parts(vertices, faces)
            .must("the outward translated cube is closed and oriented");
        LeafSolid::from_boundary(2, boundary)
    }

    fn synthetic_fragment(
        owner: usize,
        leaves: usize,
        face: u32,
        coords: &[[f64; 3]],
        loops: Vec<Vec<usize>>,
        ids: &[u64],
        sources: &[CellSegmentSource],
    ) -> super::super::select::Fragment {
        let partners = vec![None; sources.len()];
        let Some(geometry) =
            super::super::nary::FragmentGeometry::from_parts_with_sources_and_partners(
                FaceRef::new(owner, face),
                0,
                coords.to_vec(),
                loops,
                ids.to_vec(),
                sources.to_vec(),
                partners,
            )
        else {
            unreachable!("an audited cell geometry");
        };
        let mut bits = vec![false; leaves];
        if let Some(bit) = bits.get_mut(owner) {
            *bit = true;
        }
        super::super::select::Fragment::certified(
            super::super::boolfn::Signature::from_bits(&bits),
            geometry,
        )
    }

    #[test]
    fn r4_conflict_site_reads_a_synthetic_cycle_conflict() {
        let leaves = [plain_cube(), translated_cube(10.0)];
        let coords = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.2, 0.2, 0.0],
        ];
        let ids = [0, 1, 2, 100];
        let first = synthetic_fragment(
            0,
            2,
            0,
            &coords,
            vec![vec![0, 1, 3]],
            &ids,
            &[CellSegmentSource::FaceBoundary; 3],
        );
        let second = synthetic_fragment(
            0,
            2,
            0,
            &coords,
            vec![vec![1, 2, 3]],
            &ids,
            &[
                CellSegmentSource::FaceBoundary,
                CellSegmentSource::Trace,
                CellSegmentSource::FaceBoundary,
            ],
        );
        let third = synthetic_fragment(
            0,
            2,
            0,
            &coords,
            vec![vec![2, 0, 3]],
            &ids,
            &[
                CellSegmentSource::FaceBoundary,
                CellSegmentSource::FaceBoundary,
                CellSegmentSource::Trace,
            ],
        );
        let fragments = Fragments::new(vec![first, second, third]);
        let conflict =
            r4_conflict_site(&leaves, &fragments, &[]).must("the synthetic cycle conflicts");
        assert_eq!(conflict.site.kind, "trace");
        assert_eq!(conflict.site.cell, (2, 100));
        assert!(matches!(conflict.row, "C1" | "C2" | "C3" | "C4" | "C5"));
    }

    #[test]
    fn slit_census_places_a_dangling_out_and_back_chain_in_s1() {
        let leaves = [plain_cube()];
        let fragments = Fragments::new(Vec::new());
        let points = [
            ([0.3, 0.3], [0.3, 0.3, 0.0]),
            ([0.5, 0.4], [0.5, 0.4, 0.0]),
            ([0.6, 0.3], [0.6, 0.3, 0.0]),
        ];
        let chains = [chain(0, 0, 2, &points, false)];
        let census = slit_census(&leaves, &fragments, &chains);
        assert_eq!(census.len(), 1);
        assert_eq!(census[0].row, "S1");
    }

    #[test]
    fn slit_census_places_a_duplicate_arc_in_s4() {
        let leaves = [plain_cube()];
        let fragments = Fragments::new(Vec::new());
        let points = [([0.3, 0.3], [0.3, 0.3, 0.0]), ([0.6, 0.3], [0.6, 0.3, 0.0])];
        let chains = [chain(0, 0, 2, &points, true)];
        let census = slit_census(&leaves, &fragments, &chains);
        assert_eq!(census[0].row, "S4");
    }

    #[test]
    fn slit_census_places_a_trim_edge_arc_in_s8() {
        let leaves = [plain_cube()];
        let fragments = Fragments::new(Vec::new());
        let points = [([0.2, 0.0], [0.2, 0.0, 0.0]), ([0.8, 0.0], [0.8, 0.0, 0.0])];
        let chains = [chain(0, 0, 2, &points, false)];
        let census = slit_census(&leaves, &fragments, &chains);
        assert_eq!(census[0].row, "S8");
    }

    fn path<'a>(root: &'a Value, keys: &[&str]) -> &'a Value {
        let mut current = root;
        for key in keys {
            current = current.get(key).must("the control path exists");
        }
        current
    }

    fn count_map(value: &Value, key: &str) -> usize {
        value.get(key).and_then(Value::as_usize).unwrap_or(0)
    }

    #[test]
    fn unit_box_reads_its_known_answers() {
        let leaves = [plain_cube()];
        let faces = faces_section(&leaves, 0.1);
        assert_eq!(count_map(path(&faces, &["kind_histogram"]), "quad"), 6);
        assert_eq!(count_map(&faces["trim_is_simple"], "false"), 0);
        assert_eq!(count_map(&faces["collapsed_edges"], "count"), 0);
        assert_eq!(count_map(&faces["orientation"], "disagree"), 0);
        assert_eq!(count_map(&faces["orientation"], "agree"), 30);
        let jacobian = path(&faces, &["min_jacobian", "stats", "min"])
            .as_f64()
            .must("a jacobian minimum");
        assert!(jacobian > 0.0, "a unit box patch is regular: {jacobian}");

        let edges = edges_section(&leaves);
        let gap = path(&edges, &["side_gap", "stats", "max"])
            .as_f64()
            .must("a side gap maximum");
        assert!(gap < 1.0e-9, "the unit-box shared edges coincide: {gap}");
        let raw = path(&edges, &["raw_side_gap", "stats", "max"])
            .as_f64()
            .must("a raw side gap maximum");
        assert!(
            raw < 1.0e-9,
            "the unit-box loop_uv is not transposed: {raw}"
        );
        assert_eq!(count_map(&edges["orientation_agrees"], "false"), 0);

        let section = leaves_section(&leaves);
        let row = &section.as_array().must("a leaf array")[0];
        assert_eq!(row["closed"].as_bool(), Some(true));
        assert_eq!(row["euler_characteristic"].as_usize(), Some(2));
    }

    #[test]
    fn cylinder_reads_its_known_answers() {
        let leaves = [cylinder()];
        let section = leaves_section(&leaves);
        let row = &section.as_array().must("a leaf array")[0];
        assert_eq!(row["closed"].as_bool(), Some(true));
        assert_eq!(row["euler_characteristic"].as_usize(), Some(2));
        let faces = faces_section(&leaves, 0.1);
        assert_eq!(count_map(&faces["kind_histogram"], "quad"), 8);
        assert_eq!(count_map(&faces["kind_histogram"], "ngon"), 2);
        let edges = edges_section(&leaves);
        let gap = path(&edges, &["side_gap", "stats", "max"])
            .as_f64()
            .must("a side gap maximum");
        assert!(
            gap < 1.0e-9,
            "the cylinder side quads share their edges: {gap}"
        );
    }

    #[test]
    fn a_plane_cut_box_has_ninety_degree_contact_normals() {
        let leaves = [plain_cube()];
        let bottom = surface_of(&leaves, (0, 0)).must("the cut-plane face surface");
        let side = surface_of(&leaves, (0, 2)).must("the side face surface");
        let a = surface_normal(&bottom, [0.5, 0.5]).must("a bottom normal");
        let b = surface_normal(&side, [0.5, 0.5]).must("a side normal");
        let angle = a.cross(b).magnitude().atan2(a.dot(b)).to_degrees();
        assert!(
            (angle - 90.0).abs() < 1.0e-9,
            "the cut is transversal: {angle}"
        );
    }

    #[test]
    fn a_transposed_trim_loop_reads_a_large_corner_and_raw_side_gap() {
        let leaves = [netted_cube(Some(0), None)];
        let faces = faces_section(&leaves, 0.1);
        let corner = path(&faces, &["trim_surface_corner_gap", "stats", "max"])
            .as_f64()
            .must("a corner gap maximum");
        assert!(
            corner > 0.1,
            "the transposed loop reads a large gap: {corner}"
        );
        let edges = edges_section(&leaves);
        let raw = path(&edges, &["raw_side_gap", "stats", "max"])
            .as_f64()
            .must("a raw side gap maximum");
        assert!(
            raw > 0.1,
            "the raw shared edge reads the transposition: {raw}"
        );
        let corrected = path(&edges, &["side_gap", "stats", "max"])
            .as_f64()
            .must("a corrected side gap maximum");
        assert!(
            corrected < 1.0e-9,
            "the corrected shared edge still coincides: {corrected}"
        );
    }

    #[test]
    fn a_flipped_face_reads_orientation_disagreement() {
        let leaves = [netted_cube(None, Some(0))];
        let faces = faces_section(&leaves, 0.1);
        assert!(
            count_map(&faces["orientation"], "disagree") > 0,
            "the flipped face's parameter normal opposes its loop order"
        );
        let edges = edges_section(&leaves);
        assert!(
            count_map(&edges["orientation_agrees"], "false") > 0,
            "the shared edges around the flipped face disagree"
        );
    }
}
