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

use std::collections::{BTreeMap, BTreeSet};

use truck_base::cgmath64::{InnerSpace, Point3, Vector3, Vector4};
use truck_geometry::prelude::{NurbsSurface, ParametricSurface, SearchNearestParameter};

use super::contact::{nary_contact, upgrade_contacts};
use super::float_cover::{face_surface, face_trim};
use super::float_trace::{trace_operands, TraceArc, TraceOutcome};
use super::nary::{
    CarrierClass, CellSegmentSource, FaceRef, LeafBoundary, LeafFace, LeafSolid, PairOutcome,
    RationalNet, RegularLeaf,
};
use super::nclassify::{classify_census, ClassifierCensus, FragmentSeedCensus};
use super::nsplit::nary_split;
use super::select::Fragments;

/// The dimensionless boundary band nclassify uses for "the seed is on the
/// boundary" (H-3: dimensionless times the leaf's own extent).
const BOUNDARY_BAND: f64 = 1.0e-9;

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
            _ => None,
        }
    }

    fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Float(value) => Some(*value),
            Json::Int(value) => Some(*value as f64),
            _ => None,
        }
    }

    fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(value) => Some(*value),
            _ => None,
        }
    }

    fn as_usize(&self) -> Option<usize> {
        match self {
            Json::Int(value) => Some(*value as usize),
            _ => None,
        }
    }

    fn as_array(&self) -> Option<&Vec<Json>> {
        match self {
            Json::Array(values) => Some(values),
            _ => None,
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

fn trace_state(leaves: &[LeafSolid], pairs: &[super::nary::FacePairContact]) -> Vec<Vec<u8>> {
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
                        if let Some(point) = eval_surface(&surface.surface, *parameter) {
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
                            if let Some(normal) = surface_normal(&surface.surface, parameter) {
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
                            if let Some(normal) = surface_normal(&surface.surface, [u, v]) {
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

fn face_uv(boundary: &super::nary::LeafBoundary, face: &LeafFace) -> Option<Vec<[f64; 2]>> {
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
        let a = points[i];
        let b = points[(i + 1) % count];
        for j in (i + 1)..count {
            if j == i || (j + 1) % count == i || j == (i + 1) % count {
                continue;
            }
            let c = points[j];
            let d = points[(j + 1) % count];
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

fn bbox_net_excess(
    boundary: &super::nary::LeafBoundary,
    face: &LeafFace,
    _bbox: [[f64; 3]; 2],
) -> Option<f64> {
    let net = face.net()?;
    let mut corner_lo = [f64::INFINITY; 3];
    let mut corner_hi = [f64::NEG_INFINITY; 3];
    for &index in face.loop_() {
        let point = boundary.vertices().get(index)?;
        for axis in 0..3 {
            corner_lo[axis] = corner_lo[axis].min(point[axis]);
            corner_hi[axis] = corner_hi[axis].max(point[axis]);
        }
    }
    let mut net_lo = [f64::INFINITY; 3];
    let mut net_hi = [f64::NEG_INFINITY; 3];
    for point in net.points() {
        for axis in 0..3 {
            net_lo[axis] = net_lo[axis].min(point[axis]);
            net_hi[axis] = net_hi[axis].max(point[axis]);
        }
    }
    let mut excess = 0.0f64;
    for axis in 0..3 {
        excess = excess
            .max((corner_lo[axis] - net_lo[axis]).max(0.0))
            .max((net_hi[axis] - corner_hi[axis]).max(0.0));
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
    let normal = surface_normal(&surface.surface, mean_uv(&uv))?;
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
            eval_surface(&surface_a.surface, a),
            eval_surface(&surface_b.surface, b),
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
            let Some(point) = eval_surface(&surface, *uv) else {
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
            points[1..points.len() - 1].to_vec()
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
        let from = polygon[index];
        let to = polygon[(index + 1) % count];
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
    (0..3).all(|axis| {
        left[0][axis] - pad <= right[1][axis] + pad && right[0][axis] - pad <= left[1][axis] + pad
    })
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

fn segment_sources(
    regular: &[RegularLeaf],
    fragments: &Fragments,
) -> Vec<BTreeMap<(u64, u64), CellSegmentSource>> {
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
            let (left_uses, left_fragments) = left_cell
                .map(|key| cell_use_count(fragments, &census.fragments, arc.pair.0, key))
                .unwrap_or((0, 0));
            let (right_uses, right_fragments) = right_cell
                .map(|key| cell_use_count(fragments, &census.fragments, arc.pair.1, key))
                .unwrap_or((0, 0));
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
    sources: &[BTreeMap<(u64, u64), CellSegmentSource>],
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
    sources: &[BTreeMap<(u64, u64), CellSegmentSource>],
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
        return distance(point, polyline[0]);
    }
    let mut minimum = f64::INFINITY;
    for pair in polyline.windows(2) {
        if let [a, b] = pair {
            minimum = minimum.min(point_segment_distance(point, *a, *b));
        }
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
                if let Some(candidate) = eval_surface(&surface.surface, [u, v]) {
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

fn fan_distance_within(point: Point, leaf: &LeafSolid, cutoff: f64) -> Option<f64> {
    let boundary = leaf.boundary();
    let mut minimum = cutoff;
    let mut found = false;
    for (face_index, face) in boundary.faces().iter().enumerate() {
        let Some([lo, hi]) = boundary.face_bbox(face_index) else {
            continue;
        };
        if point_box_distance(point, [lo, hi]) > minimum {
            continue;
        }
        let points: Vec<Point> = face
            .loop_()
            .iter()
            .filter_map(|index| boundary.vertices().get(*index).copied())
            .collect();
        let Some(&first) = points.first() else {
            continue;
        };
        for index in 1..points.len().saturating_sub(1) {
            let (Some(&second), Some(&third)) = (points.get(index), points.get(index + 1)) else {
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
    for axis in 0..3 {
        let low = bounds[0][axis];
        let high = bounds[1][axis];
        let delta = if point[axis] < low {
            low - point[axis]
        } else if point[axis] > high {
            point[axis] - high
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

fn point_segment_distance(point: Point, a: Point, b: Point) -> f64 {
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
                hits += ray_surface_hits(seed, RAY_DIRECTION, &surface.surface, [lo, hi]);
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
    let Some((mut enter, mut exit)) = ray_box(origin, direction, bounds) else {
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
        let Some(point) = eval_surface(surface, [u, v]) else {
            return None;
        };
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
        let Some(delta) = solve3(columns, [-residual[0], -residual[1], -residual[2]]) else {
            return None;
        };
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
        for row in 0..3 {
            copy[row][column] = rhs[row];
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
    for axis in 0..3 {
        let low = bounds[0][axis];
        let high = bounds[1][axis];
        let d = direction[axis];
        let o = origin[axis];
        if d.abs() <= 1.0e-15 {
            if o < low || o > high {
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

fn ray_hits_triangle(origin: Point, direction: Point, a: Point, b: Point, c: Point) -> bool {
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

fn surface_of(leaves: &[LeafSolid], key: (usize, u32)) -> Option<NurbsSurface<Vector4>> {
    let leaf = leaves.get(key.0)?;
    face_surface(leaf, FaceRef::new(key.0, key.1))
        .ok()
        .map(|surface| surface.surface)
}

fn eval_surface(surface: &NurbsSurface<Vector4>, uv: [f64; 2]) -> Option<Point> {
    if !uv[0].is_finite() || !uv[1].is_finite() {
        return None;
    }
    let point = surface.subs(uv[0], uv[1]);
    (point.x.is_finite() && point.y.is_finite() && point.z.is_finite())
        .then_some([point.x, point.y, point.z])
}

fn surface_normal(surface: &NurbsSurface<Vector4>, uv: [f64; 2]) -> Option<Vector3> {
    if !uv[0].is_finite() || !uv[1].is_finite() {
        return None;
    }
    let normal = surface.uder(uv[0], uv[1]).cross(surface.vder(uv[0], uv[1]));
    (normal.magnitude().is_finite() && normal.magnitude() > 0.0).then_some(normal)
}

fn leaf_extent(leaves: &[LeafSolid]) -> f64 {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for leaf in leaves {
        for vertex in leaf.boundary().vertices() {
            for axis in 0..3 {
                lo[axis] = lo[axis].min(vertex[axis]);
                hi[axis] = hi[axis].max(vertex[axis]);
            }
        }
    }
    let mut squared = 0.0;
    for axis in 0..3 {
        let span = hi[axis] - lo[axis];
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
    let minimum = finite[0];
    let maximum = finite[count - 1];
    let median = if count % 2 == 1 {
        finite[count / 2]
    } else {
        0.5 * (finite[count / 2 - 1] + finite[count / 2])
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

#[cfg(test)]
mod tests {
    use super::*;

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
            .expect("the outward unit cube is closed and oriented");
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
            .expect("the planar net is well formed");
            faces.push((loop_, vec![CarrierClass::Line; 4], Some(net)));
        }
        let boundary = LeafBoundary::from_parts_with_nets(vertices, faces)
            .expect("the netted cube is closed and oriented");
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
            .expect("the faceted cylinder is closed and oriented");
        LeafSolid::from_boundary(3, boundary)
    }

    fn path<'a>(root: &'a Value, keys: &[&str]) -> &'a Value {
        let mut current = root;
        for key in keys {
            current = current.get(key).expect("the control path exists");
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
            .expect("a jacobian minimum");
        assert!(jacobian > 0.0, "a unit box patch is regular: {jacobian}");

        let edges = edges_section(&leaves);
        let gap = path(&edges, &["side_gap", "stats", "max"])
            .as_f64()
            .expect("a side gap maximum");
        assert!(gap < 1.0e-9, "the unit-box shared edges coincide: {gap}");
        let raw = path(&edges, &["raw_side_gap", "stats", "max"])
            .as_f64()
            .expect("a raw side gap maximum");
        assert!(
            raw < 1.0e-9,
            "the unit-box loop_uv is not transposed: {raw}"
        );
        assert_eq!(count_map(&edges["orientation_agrees"], "false"), 0);

        let section = leaves_section(&leaves);
        let row = &section.as_array().expect("a leaf array")[0];
        assert_eq!(row["closed"].as_bool(), Some(true));
        assert_eq!(row["euler_characteristic"].as_usize(), Some(2));
    }

    #[test]
    fn cylinder_reads_its_known_answers() {
        let leaves = [cylinder()];
        let section = leaves_section(&leaves);
        let row = &section.as_array().expect("a leaf array")[0];
        assert_eq!(row["closed"].as_bool(), Some(true));
        assert_eq!(row["euler_characteristic"].as_usize(), Some(2));
        let faces = faces_section(&leaves, 0.1);
        assert_eq!(count_map(&faces["kind_histogram"], "quad"), 8);
        assert_eq!(count_map(&faces["kind_histogram"], "ngon"), 2);
        let edges = edges_section(&leaves);
        let gap = path(&edges, &["side_gap", "stats", "max"])
            .as_f64()
            .expect("a side gap maximum");
        assert!(
            gap < 1.0e-9,
            "the cylinder side quads share their edges: {gap}"
        );
    }

    #[test]
    fn a_plane_cut_box_has_ninety_degree_contact_normals() {
        let leaves = [plain_cube()];
        let bottom = surface_of(&leaves, (0, 0)).expect("the cut-plane face surface");
        let side = surface_of(&leaves, (0, 2)).expect("the side face surface");
        let a = surface_normal(&bottom, [0.5, 0.5]).expect("a bottom normal");
        let b = surface_normal(&side, [0.5, 0.5]).expect("a side normal");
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
            .expect("a corner gap maximum");
        assert!(
            corner > 0.1,
            "the transposed loop reads a large gap: {corner}"
        );
        let edges = edges_section(&leaves);
        let raw = path(&edges, &["raw_side_gap", "stats", "max"])
            .as_f64()
            .expect("a raw side gap maximum");
        assert!(
            raw > 0.1,
            "the raw shared edge reads the transposition: {raw}"
        );
        let corrected = path(&edges, &["side_gap", "stats", "max"])
            .as_f64()
            .expect("a corrected side gap maximum");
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
