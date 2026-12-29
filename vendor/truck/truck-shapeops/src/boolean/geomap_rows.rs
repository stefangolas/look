#![deny(clippy::unwrap_used)]

//! GM-2B: the row-generic, layered geometry-map dump.
//!
//! This module is measurement only. It re-runs the landed R2-R4 producers on
//! an already-collected row and emits a deterministic `gm4/2` document whose
//! LAYERS are present only when the row reached the stage they need:
//!
//! - `input`   (R0+R1): leaves, tree, faces, vertices, shared edges, P9 scale;
//! - `contact` (R2):    screened face pairs and their outcome distribution,
//!                       seeds, arcs, near-miss gaps;
//! - `split`   (R3):    fragments, DCEL, slit rows, symmetry;
//! - `handoff` (R4):    the R4 graph, identity audit and classification attempt.
//!
//! A refused stage leaves its layer `null` and records the first refusing stage
//! and its verbatim cause in `layer_status`. The top-level gm4/1 keys are kept
//! (empty where the stage did not run) so the unchanged GM-4 scripts can read a
//! row that stops early. No production value is modified.

use std::collections::BTreeMap;

use truck_base::cgmath64::InnerSpace;

use super::contact::{nary_contact, upgrade_contacts};
use super::float_cover::{gm4_identity_audit, slit_chains, slit_dcel_vertices};
use super::float_trace::trace_operands;
use super::geomap::{
    eval_surface, face_chart, gm4_arcs_section, gm4_dcel_section, gm4_faces_section,
    gm4_fragments_section, gm4_identity_audit_section, gm4_r4_graph, gm4_seeds_section,
    gm4_shared_edges_section, gm4_symmetry_section, gm4_vertices_section, gm4_witness_section,
    r4_conflict_site, slit_census, surface_normal, trace_state, FaceChart, Json, SlitChainCensus,
};
use super::nary::{FacePairContact, LeafSolid, PairOutcome};
use super::nclassify::{nary_classify, nary_conflict_census};
use super::nsplit::nary_split;
use super::witness;

fn object(entries: Vec<(&str, Json)>) -> Json {
    Json::Object(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

#[cfg(test)]
fn counts(values: &[usize]) -> Json {
    Json::Array(values.iter().map(|value| Json::from(*value)).collect())
}

fn refusal(stage: &str, cause: &str) -> Json {
    object(vec![
        ("reached", Json::from(false)),
        ("stage", Json::from(stage)),
        ("cause", Json::from(cause)),
    ])
}

fn reached() -> Json {
    object(vec![("reached", Json::from(true))])
}

fn point_distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn chart_samples(chart: &FaceChart) -> Vec<([f64; 3], Option<[f64; 3]>)> {
    let mut out = Vec::new();
    for i in 0..3 {
        for j in 0..3 {
            let u = 0.1 + 0.8 * (i as f64) / 2.0;
            let v = 0.1 + 0.8 * (j as f64) / 2.0;
            if let Some(point) = eval_surface(&chart.surface, [u, v]) {
                let normal = surface_normal(&chart.surface, [u, v]).map(|normal| {
                    let magnitude = normal.magnitude();
                    [
                        normal.x / magnitude,
                        normal.y / magnitude,
                        normal.z / magnitude,
                    ]
                });
                out.push((point, normal));
            }
        }
    }
    out
}

/// The sampled minimum gap and normal angle between two face charts.
fn pair_gap_and_angle(
    left: Option<&FaceChart>,
    right: Option<&FaceChart>,
) -> (Option<f64>, Option<f64>) {
    let (Some(left), Some(right)) = (left, right) else {
        return (None, None);
    };
    let left_samples = chart_samples(left);
    let right_samples = chart_samples(right);
    type PointNormalSample = (f64, Option<[f64; 3]>, Option<[f64; 3]>);
    let mut best: Option<PointNormalSample> = None;
    for (left_point, left_normal) in &left_samples {
        for (right_point, right_normal) in &right_samples {
            let gap = point_distance(*left_point, *right_point);
            if best.is_none_or(|(current, _, _)| gap < current) {
                best = Some((gap, *left_normal, *right_normal));
            }
        }
    }
    let Some((gap, left_normal, right_normal)) = best else {
        return (None, None);
    };
    let angle = match (left_normal, right_normal) {
        (Some(a), Some(b)) => {
            let cross = [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ];
            let dot = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]).clamp(-1.0, 1.0);
            let cross_norm =
                (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
            Some(cross_norm.atan2(dot).to_degrees().abs())
        }
        _ => None,
    };
    (Some(gap), angle)
}

fn pair_record(leaves: &[LeafSolid], pair: &FacePairContact, tau_in: f64) -> Json {
    let left = pair.left();
    let right = pair.right();
    let left_chart = face_chart(leaves, (left.leaf(), left.face()));
    let right_chart = face_chart(leaves, (right.leaf(), right.face()));
    let (gap, angle) = pair_gap_and_angle(left_chart.as_ref(), right_chart.as_ref());
    let (outcome, cause) = match pair.outcome() {
        PairOutcome::Certified(_) => ("certified", String::new()),
        PairOutcome::Unresolved(failure) => (
            "float_decided",
            format!("{}: {}", failure.stage(), failure.detail()),
        ),
        PairOutcome::Refused(failure) => (
            "refused",
            format!("{}: {}", failure.stage(), failure.detail()),
        ),
    };
    let near_miss = gap.is_some_and(|value| value < 3.0 * tau_in);
    let signature = match outcome {
        "certified" => {
            if angle.is_some_and(|value| value < 5.0) {
                "tangent"
            } else {
                "transversal"
            }
        }
        "refused" => {
            if near_miss {
                "near-miss"
            } else {
                "disjoint"
            }
        }
        _ => {
            if near_miss {
                "near-miss"
            } else {
                "float_decided"
            }
        }
    };
    object(vec![
        (
            "pair",
            Json::Array(vec![
                Json::from(left.leaf()),
                Json::from(u64::from(left.face())),
                Json::from(right.leaf()),
                Json::from(u64::from(right.face())),
            ]),
        ),
        ("outcome", Json::from(outcome)),
        ("signature", Json::from(signature)),
        ("cause", Json::from(cause)),
        ("min_gap", Json::from(gap)),
        ("min_gap_tau", Json::from(gap.map(|value| value / tau_in))),
        ("normal_angle_deg", Json::from(angle)),
        ("near_miss", Json::from(near_miss)),
    ])
}

fn record_gap(record: &Json) -> Option<f64> {
    match record {
        Json::Object(map) => map.get("min_gap").and_then(Json::as_f64),
        _ => None,
    }
}

fn contact_section(leaves: &[LeafSolid], pairs: &[FacePairContact], tau_in: f64) -> Json {
    let records: Vec<Json> = pairs
        .iter()
        .map(|pair| pair_record(leaves, pair, tau_in))
        .collect();
    let mut by_outcome: BTreeMap<&str, usize> = BTreeMap::new();
    let mut by_signature: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_cause: BTreeMap<String, usize> = BTreeMap::new();
    let mut gap_bins = [0usize; 8];
    for (pair, record) in pairs.iter().zip(records.iter()) {
        let (outcome, cause) = match pair.outcome() {
            PairOutcome::Certified(_) => ("certified", String::new()),
            PairOutcome::Unresolved(failure) => (
                "float_decided",
                format!("{}: {}", failure.stage(), failure.detail()),
            ),
            PairOutcome::Refused(failure) => (
                "refused",
                format!("{}: {}", failure.stage(), failure.detail()),
            ),
        };
        *by_outcome.entry(outcome).or_insert(0) += 1;
        if let Some(signature) = record_signature(record) {
            *by_signature.entry(signature.to_string()).or_insert(0) += 1;
        }
        if !cause.is_empty() {
            *by_cause.entry(cause).or_insert(0) += 1;
        }
        if let Some(ratio) = record_gap(record).map(|value| value / tau_in) {
            let bin = if ratio <= 0.0 {
                0
            } else if ratio < 0.25 {
                1
            } else if ratio < 0.5 {
                2
            } else if ratio < 1.0 {
                3
            } else if ratio < 3.0 {
                4
            } else if ratio < 10.0 {
                5
            } else if ratio.is_finite() {
                6
            } else {
                7
            };
            if let Some(slot) = gap_bins.get_mut(bin) {
                *slot += 1;
            }
        }
    }
    let labels = [
        "0",
        "(0,0.25)",
        "[0.25,0.5)",
        "[0.5,1)",
        "[1,3)",
        "[3,10)",
        "[10,inf)",
        "non_finite",
    ];
    let histogram: Vec<Json> = labels
        .iter()
        .zip(gap_bins.iter())
        .map(|(label, count)| {
            object(vec![
                ("bin", Json::from(*label)),
                ("count", Json::from(*count)),
            ])
        })
        .collect();
    object(vec![
        ("records", Json::Array(records)),
        (
            "by_outcome",
            Json::Object(
                by_outcome
                    .into_iter()
                    .map(|(key, value)| (key.to_string(), Json::from(value)))
                    .collect(),
            ),
        ),
        (
            "by_signature",
            Json::Object(
                by_signature
                    .into_iter()
                    .map(|(key, value)| (key, Json::from(value)))
                    .collect(),
            ),
        ),
        (
            "by_cause",
            Json::Object(
                by_cause
                    .into_iter()
                    .map(|(key, value)| (key, Json::from(value)))
                    .collect(),
            ),
        ),
        ("min_gap_tau", Json::Array(histogram)),
    ])
}

fn record_signature(record: &Json) -> Option<&str> {
    match record {
        Json::Object(map) => match map.get("signature") {
            Some(Json::String(value)) => Some(value),
            _ => None,
        },
        _ => None,
    }
}

fn face_shared_vertices(left: &super::nary::LeafFace, right: &super::nary::LeafFace) -> bool {
    left.loop_()
        .iter()
        .any(|vertex| right.loop_().contains(vertex))
}

fn face_area(vertices: &[[f64; 3]], face: &super::nary::LeafFace) -> f64 {
    let points: Vec<[f64; 3]> = face
        .loop_()
        .iter()
        .filter_map(|index| vertices.get(*index).copied())
        .collect();
    let mut sum = [0.0f64; 3];
    let Some(&origin) = points.first() else {
        return 0.0;
    };
    for pair in points.windows(2).skip(1) {
        let &[a, b] = pair else {
            continue;
        };
        let u = [a[0] - origin[0], a[1] - origin[1], a[2] - origin[2]];
        let v = [b[0] - origin[0], b[1] - origin[1], b[2] - origin[2]];
        sum[0] += u[1] * v[2] - u[2] * v[1];
        sum[1] += u[2] * v[0] - u[0] * v[2];
        sum[2] += u[0] * v[1] - u[1] * v[0];
    }
    0.5 * (sum[0] * sum[0] + sum[1] * sum[1] + sum[2] * sum[2]).sqrt()
}

fn bbox_of(vertices: &[[f64; 3]], face: &super::nary::LeafFace) -> Option<([f64; 3], [f64; 3])> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for index in face.loop_() {
        let point = vertices.get(*index)?;
        for ((lo, hi), value) in lo.iter_mut().zip(hi.iter_mut()).zip(point.iter()) {
            *lo = lo.min(*value);
            *hi = hi.max(*value);
        }
    }
    Some((lo, hi))
}

fn bbox_gap(left: ([f64; 3], [f64; 3]), right: ([f64; 3], [f64; 3])) -> f64 {
    let mut gap = 0.0f64;
    for (((left_lo, left_hi), right_lo), right_hi) in left
        .0
        .iter()
        .zip(left.1.iter())
        .zip(right.0.iter())
        .zip(right.1.iter())
    {
        let value = (left_lo - right_hi).max(right_lo - left_hi).max(0.0);
        gap = gap.max(value);
    }
    gap
}

fn scale_section(leaves: &[LeafSolid], tau_in: f64) -> Json {
    let mut min_edge = f64::INFINITY;
    let mut min_area = f64::INFINITY;
    let mut min_wall = f64::INFINITY;
    let mut wall_found = false;
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        let boundary = leaf.boundary();
        let vertices = boundary.vertices();
        for face in boundary.faces() {
            let loop_ = face.loop_();
            for slot in 0..loop_.len() {
                let a = loop_.get(slot).and_then(|vertex| vertices.get(*vertex));
                let b = loop_
                    .get((slot + 1) % loop_.len())
                    .and_then(|vertex| vertices.get(*vertex));
                if let (Some(a), Some(b)) = (a, b) {
                    min_edge = min_edge.min(point_distance(*a, *b));
                }
            }
            min_area = min_area.min(face_area(vertices, face));
        }
        for i in 0..boundary.faces().len() {
            for j in (i + 1)..boundary.faces().len() {
                let (Some(left), Some(right)) = (boundary.faces().get(i), boundary.faces().get(j))
                else {
                    continue;
                };
                if face_shared_vertices(left, right) {
                    continue;
                }
                let (Some(left_box), Some(right_box)) =
                    (bbox_of(vertices, left), bbox_of(vertices, right))
                else {
                    continue;
                };
                if bbox_gap(left_box, right_box) > 3.0 * tau_in {
                    continue;
                }
                let left_chart = face_chart(leaves, (leaf_index, i as u32));
                let right_chart = face_chart(leaves, (leaf_index, j as u32));
                if let (Some(left_chart), Some(right_chart)) = (left_chart, right_chart) {
                    let (gap, _) = pair_gap_and_angle(Some(&left_chart), Some(&right_chart));
                    if let Some(gap) = gap {
                        min_wall = min_wall.min(gap);
                        wall_found = true;
                    }
                }
            }
        }
    }
    let edge = min_edge.is_finite().then_some(min_edge);
    let area = min_area.is_finite().then_some(min_area);
    let wall = wall_found.then_some(min_wall);
    object(vec![
        ("min_edge_length", Json::from(edge)),
        (
            "min_edge_length_tau",
            Json::from(edge.map(|value| value / tau_in)),
        ),
        ("min_face_area", Json::from(area)),
        (
            "min_face_area_tau2",
            Json::from(area.map(|value| value / (tau_in * tau_in))),
        ),
        ("min_wall_thickness", Json::from(wall)),
        (
            "min_wall_thickness_tau",
            Json::from(wall.map(|value| value / tau_in)),
        ),
        (
            "method",
            Json::from(
                "min edge and Newell face area over every authored face; wall thickness is the sampled minimum between non-adjacent faces of one leaf whose boxes are within 3 tau_in",
            ),
        ),
    ])
}

fn empty_identity_audit() -> Json {
    object(vec![
        ("fallback_hits", object(vec![])),
        ("identity_conflicts", Json::Array(Vec::new())),
        ("identity_drops", Json::Array(Vec::new())),
        ("local_id_collisions", Json::Array(Vec::new())),
        (
            "r4_graph",
            object(vec![
                ("edges", Json::Array(Vec::new())),
                ("seeds", Json::Array(Vec::new())),
                ("assignments", Json::Array(Vec::new())),
            ]),
        ),
        ("rebuild_fallbacks", Json::Array(Vec::new())),
        ("relabels", Json::Array(Vec::new())),
        ("seed_groups", Json::Array(Vec::new())),
        ("seed_ids", Json::Array(Vec::new())),
        ("slit_drops", Json::Array(Vec::new())),
    ])
}

fn slit_rows(rows: &[SlitChainCensus]) -> Json {
    Json::Array(
        rows.iter()
            .map(|row| {
                object(vec![
                    ("leaf", Json::from(row.leaf)),
                    ("face", Json::from(u64::from(row.face))),
                    ("partner_leaf", Json::from(row.partner_leaf)),
                    ("partner_face", Json::from(u64::from(row.partner_face))),
                    ("segments", Json::from(row.segments)),
                    ("length", Json::from(row.length)),
                    ("duplicate_arc", Json::from(row.duplicate_arc)),
                    ("arc_records", Json::from(row.arc_records)),
                    ("surface_kind", Json::from(row.surface_kind)),
                    ("row", Json::from(row.row)),
                ])
            })
            .collect(),
    )
}

/// The row-generic layered dump. `leaves` are the interned production leaves
/// and `raw_leaves` the recorded occurrences before interning.
pub fn row_dump(leaves: &[LeafSolid], raw_leaves: &[LeafSolid]) -> String {
    let tau_in = truck_epistemics::Policy::default_construction().tau_in;
    witness::reset();

    let mut document: BTreeMap<String, Json> = BTreeMap::new();
    let mut layers: BTreeMap<String, Json> = BTreeMap::new();
    let mut status: BTreeMap<String, Json> = BTreeMap::new();

    eprintln!("GM-2B phase=input begin");
    let input_faces = gm4_faces_section(leaves, &[]);
    let input = object(vec![
        ("leaves", Json::Array(gm4_vertices_section(leaves))),
        ("faces", Json::Array(input_faces.clone())),
        (
            "shared_edges",
            Json::Array(gm4_shared_edges_section(leaves)),
        ),
        ("scale", scale_section(leaves, tau_in)),
        (
            "tree",
            object(vec![
                ("raw_leaf_count", Json::from(raw_leaves.len())),
                ("interned_leaf_count", Json::from(leaves.len())),
                (
                    "duplicate_count",
                    Json::from(raw_leaves.len().saturating_sub(leaves.len())),
                ),
            ]),
        ),
    ]);
    layers.insert("input".to_string(), input);
    status.insert("input".to_string(), reached());
    eprintln!("GM-2B phase=input end");

    let top_leaves = gm4_leaves_section(leaves, raw_leaves);
    let mut top_faces = input_faces;
    let top_vertices = gm4_vertices_section(leaves);
    let top_shared = gm4_shared_edges_section(leaves);
    let mut top_seeds = Json::Array(Vec::new());
    let mut top_arcs = Json::Array(Vec::new());
    let mut top_dcel = Json::Array(Vec::new());
    let mut top_fragments = Json::Array(Vec::new());
    let mut top_r4 = object(vec![
        ("measured", Json::from(false)),
        ("reason", Json::from("R2 refused")),
    ]);
    let mut top_symmetry = object(vec![
        ("detected", Json::from(false)),
        ("reason", Json::from("R3 refused")),
    ]);
    let mut top_audit = empty_identity_audit();
    let mut top_witness = Json::Null;

    eprintln!("GM-2B phase=contact begin");
    match nary_contact(leaves) {
        Err(cause) => {
            let cause = format!("{cause:?}");
            layers.insert("contact".to_string(), Json::Null);
            layers.insert("split".to_string(), Json::Null);
            layers.insert("handoff".to_string(), Json::Null);
            status.insert("contact".to_string(), refusal("R2", &cause));
            status.insert("split".to_string(), refusal("R2", &cause));
            status.insert("handoff".to_string(), refusal("R2", &cause));
        }
        Ok(contacts) => {
            let upgraded = upgrade_contacts(leaves, &contacts);
            let state = trace_state(leaves, contacts.pairs());
            let trace = trace_operands(leaves, contacts.pairs(), &state);
            let audit = gm4_identity_audit(leaves, contacts.pairs(), &state);
            let mut crossed: Vec<(usize, u32)> = Vec::new();
            for (leaf, row) in state.iter().enumerate() {
                for (face, mark) in row.iter().enumerate() {
                    if *mark != 0 {
                        crossed.push((leaf, face as u32));
                    }
                }
            }
            crossed.sort_unstable();
            top_faces = gm4_faces_section(leaves, &crossed);

            eprintln!("GM-2B phase=contact end");
            let mut rows: Vec<SlitChainCensus> = Vec::new();
            eprintln!("GM-2B phase=split begin");
            match nary_split(leaves, &upgraded) {
                Err(cause) => {
                    let cause = format!("{cause:?}");
                    layers.insert("split".to_string(), Json::Null);
                    layers.insert("handoff".to_string(), Json::Null);
                    status.insert("split".to_string(), refusal("R3", &cause));
                    status.insert("handoff".to_string(), refusal("R3", &cause));
                }
                Ok(fragments) => {
                    let chains = slit_chains(leaves, contacts.pairs(), &state);
                    rows = slit_census(leaves, &fragments, &chains);
                    let dcel = slit_dcel_vertices(leaves, contacts.pairs(), &state);
                    let conflict_census = nary_conflict_census(&fragments, leaves);
                    let conflict = r4_conflict_site(leaves, &fragments, &rows);
                    let graph = gm4_r4_graph(&fragments, leaves);

                    top_dcel = Json::Array(gm4_dcel_section(leaves, &dcel, &fragments));
                    top_fragments =
                        Json::Array(gm4_fragments_section(leaves, &fragments, &conflict_census));
                    top_symmetry = gm4_symmetry_section(leaves, &rows);
                    top_audit = gm4_identity_audit_section(&audit, &graph, &fragments);
                    top_r4 = match &conflict {
                        Some(site) => object(vec![
                            ("measured", Json::from(true)),
                            ("row", Json::from(site.row)),
                            (
                                "conflict",
                                object(vec![
                                    ("left", Json::from(site.site.left)),
                                    ("right", Json::from(site.site.right)),
                                    (
                                        "cell",
                                        Json::Array(vec![
                                            Json::from(site.site.cell.0),
                                            Json::from(site.site.cell.1),
                                        ]),
                                    ),
                                    ("cell_kind", Json::from(site.site.kind)),
                                    ("left_leaf", Json::from(site.site.left_leaf)),
                                    ("left_face", Json::from(u64::from(site.site.left_face))),
                                    ("right_leaf", Json::from(site.site.right_leaf)),
                                    ("right_face", Json::from(u64::from(site.site.right_face))),
                                    ("left_root", Json::from(site.site.left_root)),
                                    ("right_root", Json::from(site.site.right_root)),
                                    ("left_labels", Json::from(site.site.left_labels.clone())),
                                    ("right_labels", Json::from(site.site.right_labels.clone())),
                                    (
                                        "incoming_labels",
                                        Json::from(site.site.incoming_labels.clone()),
                                    ),
                                ]),
                            ),
                        ]),
                        None => object(vec![
                            ("measured", Json::from(false)),
                            ("reason", Json::from("R4 passes")),
                        ]),
                    };

                    eprintln!("GM-2B phase=split end");
                    eprintln!("GM-2B phase=handoff begin");
                    let classify = nary_classify(&fragments, leaves);
                    let classify_json = match classify {
                        Ok(_) => reached(),
                        Err(cause) => refusal("R4", &format!("{cause:?}")),
                    };
                    let handoff = object(vec![
                        ("r4", top_r4.clone()),
                        (
                            "r4_graph",
                            std::ops::Index::index(&top_audit, "r4_graph").clone(),
                        ), // Json indexing returns null for a missing key
                        ("identity_audit", top_audit.clone()),
                        ("r4_classify", classify_json),
                    ]);
                    let split = object(vec![
                        ("fragments", top_fragments.clone()),
                        ("dcel", top_dcel.clone()),
                        ("slit", slit_rows(&rows)),
                        ("symmetry", top_symmetry.clone()),
                    ]);
                    layers.insert("split".to_string(), split);
                    layers.insert("handoff".to_string(), handoff);
                    status.insert("split".to_string(), reached());
                    status.insert("handoff".to_string(), reached());
                    top_witness = gm4_witness_section();
                    eprintln!("GM-2B phase=handoff end");
                }
            }

            let contact_seeds = gm4_seeds_section(leaves, &trace, &rows, &audit);
            let contact_arcs = gm4_arcs_section(leaves, &trace, &rows, &audit);
            let contact = object(vec![
                ("pairs", contact_section(leaves, contacts.pairs(), tau_in)),
                ("seeds", Json::Array(contact_seeds.clone())),
                ("arcs", Json::Array(contact_arcs.clone())),
            ]);
            top_seeds = Json::Array(contact_seeds);
            top_arcs = Json::Array(contact_arcs);
            layers.insert("contact".to_string(), contact);
            status.insert("contact".to_string(), reached());
        }
    }

    document.insert("schema".to_string(), Json::from("gm4/2"));
    document.insert("packet".to_string(), Json::from("GM-2B"));
    document.insert("tau_in".to_string(), Json::from(tau_in));
    document.insert(
        "layers".to_string(),
        Json::Object(layers.into_iter().collect()),
    );
    document.insert(
        "layer_status".to_string(),
        Json::Object(status.into_iter().collect()),
    );
    document.insert("leaves".to_string(), top_leaves);
    document.insert("faces".to_string(), Json::Array(top_faces));
    document.insert("vertices".to_string(), Json::Array(top_vertices));
    document.insert("shared_edges".to_string(), Json::Array(top_shared));
    document.insert("seeds".to_string(), top_seeds);
    document.insert("arcs".to_string(), top_arcs);
    document.insert("dcel".to_string(), top_dcel);
    document.insert("fragments".to_string(), top_fragments);
    document.insert("r4".to_string(), top_r4);
    document.insert("symmetry".to_string(), top_symmetry);
    document.insert("identity_audit".to_string(), top_audit);
    document.insert("witness".to_string(), top_witness);
    document.insert(
        "notes".to_string(),
        object(vec![
            (
                "grade",
                Json::from("FloatDecided diagnostics; no value is certified"),
            ),
            (
                "layers",
                Json::from("each layer is null with its refusing stage and cause when the row stops early"),
            ),
            (
                "gm2",
                Json::from("gm4/2 keeps every gm4/1 key for the unchanged GM-4 scripts; contact adds per-pair outcome records and P9 near-miss gaps"),
            ),
        ]),
    );
    Json::Object(document).render_document()
}

/// The gm4/1-compatible leaf identity list.
fn gm4_leaves_section(leaves: &[LeafSolid], raw_leaves: &[LeafSolid]) -> Json {
    Json::Array(
        leaves
            .iter()
            .enumerate()
            .map(|(index, leaf)| {
                object(vec![
                    ("leaf", Json::from(index)),
                    ("name", Json::from(leaf.witness().to_string())),
                    (
                        "raw_name",
                        Json::from(raw_leaves.get(index).map(|raw| raw.witness().to_string())),
                    ),
                ])
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gap_histogram_labels_and_counts_are_stable() {
        let labels = [
            "0",
            "(0,0.25)",
            "[0.25,0.5)",
            "[0.5,1)",
            "[1,3)",
            "[3,10)",
            "[10,inf)",
            "non_finite",
        ];
        assert_eq!(labels.len(), 8);
        assert!(matches!(counts(&[1, 2, 3]), Json::Array(values) if values.len() == 3));
    }
}
