//! CENSUS-1: the per-cell contact / arc / point-test table for the refusing rows.
//!
//! Measurement only. This file does not change the realize path. It rebuilds the
//! population's leaves through the same R0/R1 collection chain `realize_tree`
//! uses, runs R2 (`nary_contact`), the G-2 upgrade, R3 (`nary_split`) and, where
//! R3 succeeds, R4 (`nary_classify`), then emits three tidy CSVs and a
//! `summary.json` under `loop/geomap/census1/`.
//!
//! ```console
//! cargo test --profile quick -p truck123d --test census1_cells -- --ignored --nocapture
//! ```
//!
//! The ray oracle below is written here, independently of the kernel seed path:
//! it casts the three positive axes from a cell sample against the *other*
//! leaves' triangle fans. A point on the boundary is `?`; odd/even crossings are
//! `+`/`-`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::too_many_arguments,
    clippy::type_complexity,
    clippy::redundant_closure,
    clippy::needless_range_loop,
    clippy::collapsible_if,
    clippy::manual_contains,
    clippy::unnecessary_sort_by
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde_json::{Value, json};
use truck_shapeops::boolean::contact::nary_contact;
use truck_shapeops::boolean::float_trace::{TraceOutcome, trace_operands};
use truck_shapeops::boolean::nary::{Contacts, PairOutcome, upgrade_contacts};
use truck_shapeops::boolean::nclassify::{nary_classify, nary_conflict_census};
use truck_shapeops::boolean::nsplit::nary_split;
use truck_shapeops::boolean::select::Fragments;
use truck123d::test_internals::csg::{self, Csg};
use truck123d::test_internals::leaf::{self, LeafSolid};
use truck123d::{BooleanNode, ModeValue, TreeNode};

// ---------------------------------------------------------------------------
// Population.
// ---------------------------------------------------------------------------

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("corpus")
        .join("ttc")
        .join("trees")
        .join("f1")
        .join("fixtures")
}

fn fixture(name: &str) -> TreeNode {
    let path = fixture_dir().join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str::<TreeNode>(&text).expect("a recorded corpus tree parses")
}

fn boolean(mode: ModeValue, a: TreeNode, b: TreeNode) -> TreeNode {
    TreeNode::Boolean {
        boolean: BooleanNode {
            mode,
            a: Box::new(a),
            b: Box::new(b),
        },
        placement: None,
    }
}

fn union(a: TreeNode, b: TreeNode) -> TreeNode {
    boolean(ModeValue::Add, a, b)
}

fn subtract(a: TreeNode, b: TreeNode) -> TreeNode {
    boolean(ModeValue::Subtract, a, b)
}

const LADDER: [&str; 17] = [
    "blister",
    "rim_bead",
    "headrest_shoulder",
    "headrest_shoulder_mirror",
    "wb_upper_fwd",
    "wb_upper_fwd_mirror",
    "wb_upper_aft",
    "wb_upper_aft_mirror",
    "wb_lower_fwd",
    "wb_lower_fwd_mirror",
    "wb_lower_aft",
    "wb_lower_aft_mirror",
    "rack",
    "rack_mirror",
    "hoop",
    "hoop_stay",
    "hoop_stay_mirror",
];

fn ladder_tree(through: usize) -> TreeNode {
    let cut = subtract(fixture("mono_skin.json"), fixture("mono_cavity.json"));
    let mut tree = cut;
    for body in LADDER.iter().take(through) {
        tree = union(tree, fixture(&format!("mono_downstream/{body}.json")));
    }
    tree
}

#[derive(Clone)]
struct RowSpec {
    name: &'static str,
    tree: TreeNode,
}

fn population() -> Vec<RowSpec> {
    vec![
        RowSpec {
            name: "f1/grown/blister_skin",
            tree: union(
                fixture("mono_skin.json"),
                fixture("mono_downstream/blister.json"),
            ),
        },
        RowSpec {
            name: "f1/grown/rim_bead_skin",
            tree: union(
                fixture("mono_skin.json"),
                fixture("mono_downstream/rim_bead.json"),
            ),
        },
        RowSpec {
            name: "f1/grown/headrest_shoulder_skin",
            tree: union(
                fixture("mono_skin.json"),
                fixture("mono_downstream/headrest_shoulder.json"),
            ),
        },
        RowSpec {
            name: "f1/ladder/01_blister",
            tree: ladder_tree(1),
        },
        RowSpec {
            name: "f1/ladder/02_rim_bead",
            tree: ladder_tree(2),
        },
        RowSpec {
            name: "f1/ladder/07_wb_upper_aft",
            tree: ladder_tree(7),
        },
        RowSpec {
            name: "f1/ladder/09_wb_lower_fwd",
            tree: ladder_tree(9),
        },
        RowSpec {
            name: "f1/ladder/15_hoop",
            tree: ladder_tree(15),
        },
        RowSpec {
            name: "f1/engine_cover_core",
            tree: fixture("engine_cover_core.json"),
        },
        RowSpec {
            name: "f1/engine_cover_sheets",
            tree: fixture("engine_cover_sheets.json"),
        },
        RowSpec {
            name: "f1/track_rod_left",
            tree: fixture("track_rod_left.json"),
        },
        RowSpec {
            name: "f1/mono_downstream/wb_upper_aft",
            tree: fixture("mono_downstream/wb_upper_aft.json"),
        },
        RowSpec {
            name: "f1/loft_cut_pair",
            tree: fixture("loft_cut_pair.json"),
        },
    ]
}

// ---------------------------------------------------------------------------
// R0/R1: collect leaves exactly as `realize_tree` does.
// ---------------------------------------------------------------------------

fn collect_uninterned(csg: &Csg, out: &mut Vec<LeafSolid>) -> Result<(), String> {
    match csg {
        Csg::Leaf { recipe, place, .. } => {
            out.push(
                leaf::build_leaf(recipe, place)
                    .map_err(|cause| format!("R1 leaf refused: {cause:?}"))?,
            );
            Ok(())
        }
        Csg::Op { args, .. } => {
            for arg in args {
                collect_uninterned(arg, out)?;
            }
            Ok(())
        }
        Csg::Compound { .. } => Err("a compound is peeled before leaf collection".to_string()),
    }
}

/// `realize` interns exact duplicate leaves by content digest (witness). The
/// population's rows are same-polarity unions/subtractions, so keeping the first
/// occurrence per witness reproduces the production leaf order and indices.
fn intern(leaves: Vec<LeafSolid>) -> Vec<LeafSolid> {
    let mut seen = BTreeSet::new();
    let mut unique = Vec::with_capacity(leaves.len());
    for leaf in leaves {
        if seen.insert(leaf.witness()) {
            unique.push(leaf);
        }
    }
    unique
}

fn member_leaves(csg: &Csg) -> Result<Vec<LeafSolid>, String> {
    let mut raw = Vec::new();
    collect_uninterned(csg, &mut raw)?;
    Ok(intern(raw))
}

// ---------------------------------------------------------------------------
// R2/R3/R4, the same order and upgrade the composed entry uses.
// ---------------------------------------------------------------------------

struct MemberRun {
    leaves: Vec<LeafSolid>,
    contacts: Option<Contacts>,
    trace: Option<TraceOutcome>,
    fragments: Option<Fragments>,
    stage: &'static str,
    detail: Option<String>,
}

fn trace_state(
    leaves: &[LeafSolid],
    pairs: &[truck_shapeops::boolean::nary::FacePairContact],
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

fn run_member(leaves: Vec<LeafSolid>) -> MemberRun {
    let contacts = match nary_contact(&leaves) {
        Ok(contacts) => contacts,
        Err(cause) => {
            return MemberRun {
                leaves,
                contacts: None,
                trace: None,
                fragments: None,
                stage: "R2-contact",
                detail: Some(format!("{cause:?}")),
            };
        }
    };
    // R3/R4 consume the G-2 upgraded cover, exactly as `realize_csg` does; the
    // pre-upgrade contact cover is only the R2 witness and is not the refusal's
    // excluded set.
    let upgraded = upgrade_contacts(&leaves, &contacts);
    let (fragments, stage, detail) = match nary_split(&leaves, &upgraded) {
        Ok(fragments) => match nary_classify(&fragments, &leaves) {
            Ok(_) => (Some(fragments), "constructed", None),
            Err(cause) => (Some(fragments), "R4-classify", Some(format!("{cause:?}"))),
        },
        Err(cause) => (None, "R3-split", Some(format!("{cause:?}"))),
    };
    // The independent per-face arc polylines are only needed where R3 actually
    // reached its identity verdict (the unpaired table) or R4 (the cycle table).
    // On a cover-completeness refusal the excluded cell is the whole authored
    // face; the certified contact charts are the arc witness, and re-tracing the
    // entire row would only duplicate the R2 work. Skipping it there keeps the
    // engine-cover rows inside the compute budget.
    let needs_trace = std::env::var("CENSUS1_TRACE_ALL").is_ok()
        || fragments.is_some()
        || detail
            .as_deref()
            .is_some_and(|text| text.contains("unpaired_cells"));
    let trace = if needs_trace {
        let state = trace_state(&leaves, upgraded.pairs());
        Some(trace_operands(&leaves, upgraded.pairs(), &state))
    } else {
        None
    };
    MemberRun {
        leaves,
        contacts: Some(upgraded),
        trace,
        fragments,
        stage,
        detail,
    }
}

fn run_csg(csg: &Csg) -> Result<MemberRun, String> {
    match csg {
        Csg::Compound { members, .. } => {
            eprintln!("CENSUS-1 compound members={}", members.len());
            for (index, member) in members.iter().enumerate() {
                let run = run_csg(member)?;
                let cells = run
                    .contacts
                    .as_ref()
                    .map(|contacts| {
                        contacts
                            .cover()
                            .excluded()
                            .iter()
                            .filter(|cell| cell.grade().is_none())
                            .count()
                    })
                    .unwrap_or(0);
                eprintln!(
                    "CENSUS-1 compound member {index} stage={} cells={cells}",
                    run.stage
                );
                if run.stage != "constructed" {
                    return Ok(run);
                }
            }
            let last = members
                .last()
                .ok_or_else(|| "an empty compound has no member".to_string())?;
            run_csg(last)
        }
        Csg::Leaf { .. } | Csg::Op { .. } => Ok(run_member(member_leaves(csg)?)),
    }
}

// ---------------------------------------------------------------------------
// The independent ray oracle.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Triangle {
    a: [f64; 3],
    b: [f64; 3],
    c: [f64; 3],
}

fn triangles_of(leaf: &LeafSolid) -> Vec<Triangle> {
    let boundary = leaf.boundary();
    let vertices = boundary.vertices();
    let mut triangles = Vec::new();
    for face in boundary.faces() {
        let loop_ = face.loop_();
        if loop_.len() < 3 {
            continue;
        }
        let Some(first) = vertices.get(loop_[0]) else {
            continue;
        };
        for k in 1..loop_.len() - 1 {
            let (Some(b), Some(c)) = (vertices.get(loop_[k]), vertices.get(loop_[k + 1])) else {
                continue;
            };
            triangles.push(Triangle {
                a: *first,
                b: *b,
                c: *c,
            });
        }
    }
    triangles
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

/// Whether `p` lies on the triangle (within the model epsilon).
fn on_triangle(p: [f64; 3], tri: Triangle) -> bool {
    let e1 = sub(tri.b, tri.a);
    let e2 = sub(tri.c, tri.a);
    let normal = cross(e1, e2);
    let length = norm(normal);
    if length <= 1.0e-18 {
        return false;
    }
    let distance = dot(sub(p, tri.a), normal) / length;
    if distance.abs() > 1.0e-9 {
        return false;
    }
    // Barycentric coordinates of the plane projection.
    let v0 = sub(tri.c, tri.a);
    let v1 = sub(tri.b, tri.a);
    let v2 = sub(p, tri.a);
    let d00 = dot(v0, v0);
    let d01 = dot(v0, v1);
    let d11 = dot(v1, v1);
    let d20 = dot(v2, v0);
    let d21 = dot(v2, v1);
    let denom = d00 * d11 - d01 * d01;
    if denom.abs() <= 1.0e-24 {
        return false;
    }
    let v = (d11 * d20 - d01 * d21) / denom;
    let w = (d00 * d21 - d01 * d20) / denom;
    let u = 1.0 - v - w;
    let eps = 1.0e-9;
    u >= -eps && v >= -eps && w >= -eps
}

/// One positive-axis cast against every other leaf. Returns `+`, `-`, or `?`.
///
/// Intersections are deduplicated by their ray parameter: a fan triangulation
/// splits a quad along an interior diagonal, so crossing that diagonal is one
/// physical crossing, not two. A sample that lies on any triangle is `?`.
fn ray_votes(sample: [f64; 3], other_triangles: &[Vec<Triangle>]) -> [char; 3] {
    let mut votes = ['-'; 3];
    for axis in 0..3 {
        let mut dir = [0.0; 3];
        dir[axis] = 1.0;
        let mut ambiguous = false;
        let mut hits: Vec<f64> = Vec::new();
        for triangles in other_triangles {
            for &tri in triangles {
                if on_triangle(sample, tri) {
                    ambiguous = true;
                }
                let e1 = sub(tri.b, tri.a);
                let e2 = sub(tri.c, tri.a);
                let pvec = cross(dir, e2);
                let det = dot(e1, pvec);
                if det.abs() <= 1.0e-14 {
                    continue;
                }
                let inv = 1.0 / det;
                let tvec = sub(sample, tri.a);
                let u = dot(tvec, pvec) * inv;
                if u < -1.0e-9 || u > 1.0 + 1.0e-9 {
                    continue;
                }
                let qvec = cross(tvec, e1);
                let v = dot(dir, qvec) * inv;
                if v < -1.0e-9 || u + v > 1.0 + 1.0e-9 {
                    continue;
                }
                let t = dot(e2, qvec) * inv;
                if t > 1.0e-9 {
                    hits.push(t);
                }
            }
        }
        hits.sort_by(|a, b| a.total_cmp(b));
        let mut unique = 0usize;
        let mut previous = f64::NAN;
        for hit in hits {
            if !previous.is_nan() && (hit - previous).abs() <= 1.0e-9 * hit.abs().max(1.0) {
                continue;
            }
            unique += 1;
            previous = hit;
        }
        votes[axis] = if ambiguous {
            '?'
        } else if unique % 2 == 1 {
            '+'
        } else {
            '-'
        };
    }
    votes
}
// ---------------------------------------------------------------------------
// Cover / face helpers.
// ---------------------------------------------------------------------------

fn face_centroid(leaf: &LeafSolid, face: u32) -> Option<[f64; 3]> {
    let boundary = leaf.boundary();
    let record = boundary.faces().get(face as usize)?;
    let mut sum = [0.0; 3];
    let mut count = 0usize;
    for &index in record.loop_() {
        if let Some(point) = boundary.vertices().get(index) {
            for axis in 0..3 {
                sum[axis] += point[axis];
            }
            count += 1;
        }
    }
    if count == 0 {
        None
    } else {
        Some([
            sum[0] / count as f64,
            sum[1] / count as f64,
            sum[2] / count as f64,
        ])
    }
}

fn face_domain_polygon(leaf: &LeafSolid, face: u32) -> Option<Vec<[f64; 2]>> {
    let record = leaf.boundary().faces().get(face as usize)?;
    if let Some(net) = record.net() {
        let polygon = net.loop_uv().to_vec();
        if polygon.len() >= 3 {
            return Some(polygon);
        }
    }
    if record.loop_().len() == 4 {
        return Some(vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
    }
    None
}

fn point_in_polygon(point: [f64; 2], polygon: &[[f64; 2]]) -> bool {
    let mut inside = false;
    let n = polygon.len();
    for i in 0..n {
        let a = polygon[i];
        let b = polygon[(i + 1) % n];
        if (a[1] > point[1]) != (b[1] > point[1]) {
            let x = a[0] + (point[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if point[0] < x {
                inside = !inside;
            }
        }
    }
    inside
}

fn face_arcs<'a>(trace: Option<&'a TraceOutcome>, leaf: usize, face: u32) -> &'a [Vec<[f64; 2]>] {
    trace
        .and_then(|trace| trace.per_face.get(&(leaf, face)))
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

/// The certified contact charts the face carries: the arc witness when the row
/// stops before the identity verdict and the independent trace is not run.
fn certified_chart_count(contacts: &Contacts, leaf: usize, face: u32) -> usize {
    let mut charts = 0usize;
    for pair in contacts.pairs() {
        let touches = (pair.left().leaf() == leaf && pair.left().face() == face)
            || (pair.right().leaf() == leaf && pair.right().face() == face);
        if !touches {
            continue;
        }
        if let PairOutcome::Certified(chain) = pair.outcome() {
            charts += chain.charts().len();
        }
    }
    charts
}

fn face_has_crossing(
    contacts: &Contacts,
    trace: Option<&TraceOutcome>,
    leaf: usize,
    face: u32,
) -> bool {
    if !face_arcs(trace, leaf, face).is_empty() {
        return true;
    }
    certified_chart_count(contacts, leaf, face) > 0
}

fn arc_touches(leaf: &LeafSolid, face: u32, arcs: &[Vec<[f64; 2]>]) -> bool {
    let Some(polygon) = face_domain_polygon(leaf, face) else {
        return false;
    };
    for arc in arcs {
        for point in arc {
            if point_in_polygon(*point, &polygon) {
                return true;
            }
        }
        for pair in arc.windows(2) {
            let mid = [
                0.5 * (pair[0][0] + pair[1][0]),
                0.5 * (pair[0][1] + pair[1][1]),
            ];
            if point_in_polygon(mid, &polygon) {
                return true;
            }
        }
    }
    false
}

fn exclusion_class(detail: &str) -> &'static str {
    if detail.contains("trace crosses the cell") {
        "trace-crossed"
    } else if detail.contains("coincides with another input leaf") {
        "coincident"
    } else if detail.contains("disconnected cover component") {
        "disconnected"
    } else if detail.contains("singular") {
        "singular"
    } else {
        "carrier-refused"
    }
}

fn float_residual_kinds(detail: &str) -> Vec<String> {
    let Some(start) = detail.find("residuals=") else {
        return Vec::new();
    };
    let Some(open) = detail[start..].find('[').map(|offset| start + offset) else {
        return Vec::new();
    };
    let Some(close) = detail[open..].find(']').map(|offset| open + offset) else {
        return Vec::new();
    };
    detail[open + 1..close]
        .split(',')
        .filter_map(|part| {
            let label = part.split('=').next()?.trim();
            (!label.is_empty()).then(|| label.to_string())
        })
        .collect()
}

fn failure_kinds(detail: &str) -> String {
    let mut kinds = float_residual_kinds(detail);
    if kinds.is_empty() {
        // The cover's own typed cause can be a bare `no_arcs` / `trace-crossed`
        // witness rather than a float-residual histogram.
        let mut found = false;
        for label in [
            "no_arcs",
            "edge_side_gap",
            "off_intersection",
            "unmatched_exit",
            "trace-crossed",
            "disconnected",
            "singular",
            "coincident",
        ] {
            if detail.contains(label) {
                kinds.push(label.to_string());
                found = true;
            }
        }
        if !found {
            kinds.push(exclusion_class(detail).to_string());
        }
    }
    kinds.join(";")
}

// ---------------------------------------------------------------------------
// Unpaired 1-cells and parity cycles.
// ---------------------------------------------------------------------------

struct UnpairedRow {
    row: String,
    leaf: usize,
    from_id: u64,
    to_id: u64,
    uses: usize,
    face_a: u32,
    face_b: u32,
    partner_has_crossing: bool,
    crossing_distance_uv: Option<f64>,
    on_shared_authored_edge: bool,
}

#[derive(Clone, Copy)]
struct EdgeUse {
    face: u32,
    forward: bool,
    fragment: usize,
}

fn authored_edges(leaf: &LeafSolid) -> BTreeMap<(usize, usize), Vec<u32>> {
    let mut map: BTreeMap<(usize, usize), Vec<u32>> = BTreeMap::new();
    for (face_index, face) in leaf.boundary().faces().iter().enumerate() {
        let loop_ = face.loop_();
        for k in 0..loop_.len() {
            let a = loop_[k];
            let b = loop_[(k + 1) % loop_.len()];
            let key = if a <= b { (a, b) } else { (b, a) };
            map.entry(key).or_default().push(face_index as u32);
        }
    }
    map
}

fn face_uv_of_vertex(leaf: &LeafSolid, face: u32, vertex: usize) -> Option<[f64; 2]> {
    let record = leaf.boundary().faces().get(face as usize)?;
    let loop_ = record.loop_();
    let position = loop_.iter().position(|index| *index == vertex)?;
    let polygon = face_domain_polygon(leaf, face)?;
    polygon.get(position).copied()
}

fn uv_distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

fn unpaired_rows(row: &str, run: &MemberRun) -> Vec<UnpairedRow> {
    let Some(contacts) = &run.contacts else {
        return Vec::new();
    };
    let trace = run.trace.as_ref();
    let cover = contacts.cover();
    let mut uses: BTreeMap<(usize, u64, u64), Vec<EdgeUse>> = BTreeMap::new();
    for (index, cell) in cover.regular().iter().enumerate() {
        let leaf = cell.leaf();
        for loop_ in cell.loops() {
            let n = loop_.len();
            for k in 0..n {
                let (Some(&ia), Some(&ib)) = (loop_.get(k), loop_.get((k + 1) % n)) else {
                    continue;
                };
                let (Some(&from), Some(&to)) = (cell.ids().get(ia), cell.ids().get(ib)) else {
                    continue;
                };
                if from == to {
                    continue;
                }
                let (a, b, forward) = if from < to {
                    (from, to, true)
                } else {
                    (to, from, false)
                };
                uses.entry((leaf, a, b)).or_default().push(EdgeUse {
                    face: cell.face(),
                    forward,
                    fragment: index,
                });
            }
        }
    }
    let authored: Vec<BTreeMap<(usize, usize), Vec<u32>>> =
        run.leaves.iter().map(authored_edges).collect();
    let mut rows = Vec::new();
    for (&(leaf_index, a, b), members) in &uses {
        let two_fragments = members.len() == 2
            && members
                .first()
                .zip(members.last())
                .is_some_and(|(first, last)| first.fragment != last.fragment);
        let both_directions = members.iter().filter(|use_| use_.forward).count() == 1;
        if two_fragments && both_directions {
            continue;
        }
        let first_face = members.first().map(|use_| use_.face).unwrap_or(0);
        let adjacent = authored
            .get(leaf_index)
            .and_then(|map| map.get(&(a as usize, b as usize)))
            .map(|faces| {
                let mut unique = faces.clone();
                unique.sort_unstable();
                unique.dedup();
                unique
            })
            .unwrap_or_default();
        let adjacent_partner = adjacent.iter().copied().find(|face| *face != first_face);
        let second_member_face = members
            .iter()
            .map(|use_| use_.face)
            .find(|face| *face != first_face);
        let face_b = adjacent_partner
            .or(second_member_face)
            .unwrap_or(first_face);
        let on_shared = adjacent.len() >= 2;
        let partner_has_crossing = adjacent_partner
            .map(|partner| face_has_crossing(contacts, trace, leaf_index, partner))
            .unwrap_or(false);
        let crossing_distance_uv = if partner_has_crossing && trace.is_some() {
            let partner = adjacent_partner.unwrap_or(face_b);
            let leaf = &run.leaves[leaf_index];
            let ua = face_uv_of_vertex(leaf, partner, a as usize);
            let ub = face_uv_of_vertex(leaf, partner, b as usize);
            match (ua, ub) {
                (Some(ua), Some(ub)) => {
                    let mid = [0.5 * (ua[0] + ub[0]), 0.5 * (ua[1] + ub[1])];
                    let mut best = f64::INFINITY;
                    for arc in face_arcs(trace, leaf_index, partner) {
                        for point in arc {
                            best = best.min(uv_distance(mid, *point));
                        }
                    }
                    best.is_finite().then_some(best)
                }
                _ => None,
            }
        } else {
            None
        };
        rows.push(UnpairedRow {
            row: row.to_string(),
            leaf: leaf_index,
            from_id: a,
            to_id: b,
            uses: members.len(),
            face_a: first_face,
            face_b,
            partner_has_crossing,
            crossing_distance_uv,
            on_shared_authored_edge: on_shared,
        });
    }
    rows
}

struct CycleRow {
    row: String,
    fragment_a: usize,
    fragment_b: usize,
    leaf_face_a: String,
    leaf_face_b: String,
    trace_cell: String,
    bit: usize,
    existing: String,
    incoming: String,
    partner_has_crossing: bool,
    seed_answer_independent: String,
}

fn bool_label(value: Option<bool>) -> String {
    match value {
        Some(true) => "true".to_string(),
        Some(false) => "false".to_string(),
        None => "none".to_string(),
    }
}

fn cycle_rows(row: &str, run: &MemberRun) -> Vec<CycleRow> {
    let Some(fragments) = &run.fragments else {
        return Vec::new();
    };
    let trace = run.trace.as_ref();
    let census = nary_conflict_census(fragments, &run.leaves);
    let Some(site) = census.conflict else {
        return Vec::new();
    };
    let mut bit = 0usize;
    for index in 0..site.incoming_labels.len() {
        if site.incoming_labels.get(index).copied().flatten()
            != site.right_labels.get(index).copied().flatten()
        {
            bit = index;
            break;
        }
    }
    let existing = site.right_labels.get(bit).copied().flatten();
    let incoming = site.incoming_labels.get(bit).copied().flatten();
    let partner_has_crossing = site.right_face != site.left_face
        && run.contacts.as_ref().is_some_and(|contacts| {
            face_has_crossing(contacts, trace, site.right_leaf, site.right_face)
        });
    vec![CycleRow {
        row: row.to_string(),
        fragment_a: site.left,
        fragment_b: site.right,
        leaf_face_a: format!("{}:{}", site.left_leaf, site.left_face),
        leaf_face_b: format!("{}:{}", site.right_leaf, site.right_face),
        trace_cell: format!("{}:{}", site.cell.0, site.cell.1),
        bit,
        existing: bool_label(existing),
        incoming: bool_label(incoming),
        partner_has_crossing,
        seed_answer_independent: "not_measured".to_string(),
    }]
}

// ---------------------------------------------------------------------------
// Cells.
// ---------------------------------------------------------------------------

struct CellRow {
    row: String,
    leaf: usize,
    face: u32,
    class: String,
    failure_kinds: String,
    arc_count: usize,
    arc_touches_cell: bool,
    pair_contact_certified: usize,
    pair_contact_search_budget: usize,
    pair_no_contact: usize,
    sample_source: String,
    sample_model: String,
    ray_votes: String,
    ray_unanimous: bool,
    ray_answer: String,
    proposed_disposition: String,
}

fn pair_counts(contacts: &Contacts, leaf: usize, face: u32) -> (usize, usize, usize) {
    let mut certified = 0usize;
    let mut search_budget = 0usize;
    let mut no_contact = 0usize;
    for pair in contacts.pairs() {
        let touches = (pair.left().leaf() == leaf && pair.left().face() == face)
            || (pair.right().leaf() == leaf && pair.right().face() == face);
        if !touches {
            continue;
        }
        match pair.outcome() {
            PairOutcome::Certified(_) => certified += 1,
            PairOutcome::Unresolved(_) => search_budget += 1,
            PairOutcome::Refused(_) => no_contact += 1,
        }
    }
    (certified, search_budget, no_contact)
}

fn disposition(
    certified: usize,
    search_budget: usize,
    has_arc: bool,
    identity: bool,
    unanimous: bool,
    answer: char,
) -> String {
    let label = if has_arc && identity {
        "identity"
    } else if certified > 0 {
        "need_arc"
    } else if search_budget > 0 {
        "contact_search"
    } else if has_arc {
        "refuse_unknown"
    } else if unanimous {
        // No certified contact and no arc: COVER-1 can decide the whole authored
        // face from an independent, unanimous point answer (either sign).
        "cover_whole"
    } else {
        "refuse_unknown"
    };
    let _ = answer;
    label.to_string()
}

// ---------------------------------------------------------------------------
// Measurement driver.
// ---------------------------------------------------------------------------

struct RowMeasurement {
    name: String,
    stage: String,
    cells: Vec<CellRow>,
    unpaired: Vec<UnpairedRow>,
    cycles: Vec<CycleRow>,
}

struct Census {
    rows: Vec<RowMeasurement>,
}

fn selected_population() -> Vec<RowSpec> {
    let all = population();
    let Ok(only) = std::env::var("CENSUS1_ONLY") else {
        return all;
    };
    let filters: Vec<&str> = only
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    all.into_iter()
        .filter(|spec| filters.iter().any(|filter| spec.name.contains(filter)))
        .collect()
}

fn measure() -> Result<Census, String> {
    measure_specs(selected_population())
}

fn measure_specs(specs: Vec<RowSpec>) -> Result<Census, String> {
    let mut measurements = Vec::new();
    for spec in specs {
        eprintln!("CENSUS-1 begin {}", spec.name);
        let csg = match csg::normalize_tree(&spec.tree) {
            Ok(csg) => csg,
            Err(not_built) => {
                eprintln!(
                    "CENSUS-1 {} stage=R0-normalize refused={}",
                    spec.name,
                    not_built.link()
                );
                measurements.push(RowMeasurement {
                    name: spec.name.to_string(),
                    stage: "R0-normalize".to_string(),
                    cells: Vec::new(),
                    unpaired: Vec::new(),
                    cycles: Vec::new(),
                });
                continue;
            }
        };
        let run = match run_csg(&csg) {
            Ok(run) => run,
            Err(detail) => {
                eprintln!("CENSUS-1 {} stage=R1-leaf detail={detail}", spec.name);
                measurements.push(RowMeasurement {
                    name: spec.name.to_string(),
                    stage: "R1-leaf".to_string(),
                    cells: Vec::new(),
                    unpaired: Vec::new(),
                    cycles: Vec::new(),
                });
                continue;
            }
        };
        // The unpaired cells are the R3 identity refusal (`r3_incidence`); a
        // row that refuses earlier on cover completeness has no R3 identity
        // verdict, so its regular-leaf use counts are not this table's rows.
        let unpaired = if run
            .detail
            .as_deref()
            .is_some_and(|detail| detail.contains("unpaired_cells"))
        {
            unpaired_rows(spec.name, &run)
        } else {
            Vec::new()
        };
        let cycles = cycle_rows(spec.name, &run);
        let mut identity_faces: BTreeSet<(usize, u32)> = BTreeSet::new();
        for entry in &unpaired {
            identity_faces.insert((entry.leaf, entry.face_a));
            identity_faces.insert((entry.leaf, entry.face_b));
        }
        for cycle in &cycles {
            for part in [&cycle.leaf_face_a, &cycle.leaf_face_b] {
                let mut pieces = part.split(':');
                if let (Some(leaf), Some(face)) = (pieces.next(), pieces.next()) {
                    if let (Ok(leaf), Ok(face)) = (leaf.parse::<usize>(), face.parse::<u32>()) {
                        identity_faces.insert((leaf, face));
                    }
                }
            }
        }
        // The cell's own leaf is excluded below by index, so keep one triangle
        // list per leaf and select the complement inside the loop.
        let all_triangles: Vec<Vec<Triangle>> = run.leaves.iter().map(triangles_of).collect();
        let cells = if let Some(contacts) = &run.contacts {
            let trace = run.trace.as_ref();
            let mut rows = Vec::new();
            for cell in contacts
                .cover()
                .excluded()
                .iter()
                .filter(|cell| cell.grade().is_none())
            {
                let leaf_index = cell.leaf();
                let face = cell.face();
                let Some(leaf) = run.leaves.get(leaf_index) else {
                    continue;
                };
                let detail = cell.witness().detail();
                let (certified, search_budget, no_contact) =
                    pair_counts(contacts, leaf_index, face);
                let arcs = face_arcs(trace, leaf_index, face);
                // On a cover-completeness refusal the independent trace is not
                // re-run (budget); the arc columns are then unmeasured (0/false),
                // and the witness/contact columns carry the classification.
                let arc_count = if trace.is_some() { arcs.len() } else { 0 };
                let touches = if trace.is_some() {
                    arc_touches(leaf, face, arcs)
                } else {
                    false
                };
                let sample = face_centroid(leaf, face).unwrap_or([0.0; 3]); // H-3: no-centroid fallback
                let other: Vec<Vec<Triangle>> = all_triangles
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| *index != leaf_index)
                    .map(|(_, tris)| tris.clone())
                    .collect();
                let votes = ray_votes(sample, &other);
                let unanimous = votes[0] == votes[1] && votes[1] == votes[2] && votes[0] != '?';
                let answer = if unanimous { votes[0] } else { '?' };
                let identity = identity_faces.contains(&(leaf_index, face));
                let proposed = disposition(
                    certified,
                    search_budget,
                    arc_count > 0,
                    identity,
                    unanimous,
                    answer,
                );
                rows.push(CellRow {
                    row: spec.name.to_string(),
                    leaf: leaf_index,
                    face,
                    class: exclusion_class(detail).to_string(),
                    failure_kinds: failure_kinds(detail),
                    arc_count,
                    arc_touches_cell: touches,
                    pair_contact_certified: certified,
                    pair_contact_search_budget: search_budget,
                    pair_no_contact: no_contact,
                    sample_source: "face_centroid".to_string(),
                    sample_model: format!(
                        "{:.17e} {:.17e} {:.17e}",
                        sample[0], sample[1], sample[2]
                    ),
                    ray_votes: votes.iter().collect(),
                    ray_unanimous: unanimous,
                    ray_answer: if unanimous {
                        votes[0].to_string()
                    } else {
                        String::new()
                    },
                    proposed_disposition: proposed,
                });
            }

            rows
        } else {
            Vec::new()
        };
        measurements.push(RowMeasurement {
            name: spec.name.to_string(),
            stage: run.stage.to_string(),
            cells,
            unpaired,
            cycles,
        });
    }
    Ok(Census { rows: measurements })
}

// ---------------------------------------------------------------------------
// Emission.
// ---------------------------------------------------------------------------

fn csv_field(value: &str) -> String {
    if value.contains(',') || value.contains('"') || value.contains('\n') {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

fn csv(header: &[&str], rows: &[Vec<String>]) -> String {
    let mut out = String::new();
    out.push_str(
        &header
            .iter()
            .map(|field| csv_field(field))
            .collect::<Vec<_>>()
            .join(","),
    );
    out.push('\n');
    for row in rows {
        out.push_str(
            &row.iter()
                .map(|field| csv_field(field))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push('\n');
    }
    out
}

fn emit(census: &Census) -> (String, String, String, String) {
    let mut cells: Vec<&CellRow> = census.rows.iter().flat_map(|row| &row.cells).collect();
    cells.sort_by(|a, b| (a.row.as_str(), a.leaf, a.face).cmp(&(b.row.as_str(), b.leaf, b.face)));
    let cell_rows: Vec<Vec<String>> = cells
        .iter()
        .map(|row| {
            vec![
                row.row.clone(),
                row.leaf.to_string(),
                row.face.to_string(),
                row.class.clone(),
                row.failure_kinds.clone(),
                row.arc_count.to_string(),
                row.arc_touches_cell.to_string(),
                row.pair_contact_certified.to_string(),
                row.pair_contact_search_budget.to_string(),
                row.pair_no_contact.to_string(),
                row.sample_source.clone(),
                row.sample_model.clone(),
                row.ray_votes.clone(),
                row.ray_unanimous.to_string(),
                row.ray_answer.clone(),
                row.proposed_disposition.clone(),
            ]
        })
        .collect();
    let cells_csv = csv(
        &[
            "row",
            "leaf",
            "face",
            "class",
            "failure_kinds",
            "arc_count",
            "arc_touches_cell",
            "pair_contact_certified",
            "pair_contact_search_budget",
            "pair_no_contact",
            "sample_source",
            "sample_model",
            "ray_votes",
            "ray_unanimous",
            "ray_answer",
            "proposed_disposition",
        ],
        &cell_rows,
    );

    let mut unpaired: Vec<&UnpairedRow> =
        census.rows.iter().flat_map(|row| &row.unpaired).collect();
    unpaired.sort_by(|a, b| {
        (a.row.as_str(), a.leaf, a.from_id, a.to_id).cmp(&(
            b.row.as_str(),
            b.leaf,
            b.from_id,
            b.to_id,
        ))
    });
    let unpaired_rows: Vec<Vec<String>> = unpaired
        .iter()
        .map(|row| {
            vec![
                row.row.clone(),
                row.leaf.to_string(),
                row.from_id.to_string(),
                row.to_id.to_string(),
                row.uses.to_string(),
                row.face_a.to_string(),
                row.face_b.to_string(),
                row.partner_has_crossing.to_string(),
                row.crossing_distance_uv
                    .map(|value| format!("{value:.9e}"))
                    .unwrap_or_default(),
                row.on_shared_authored_edge.to_string(),
            ]
        })
        .collect();
    let unpaired_csv = csv(
        &[
            "row",
            "leaf",
            "from_id",
            "to_id",
            "uses",
            "face_a",
            "face_b",
            "partner_has_crossing",
            "crossing_distance_uv",
            "on_shared_authored_edge",
        ],
        &unpaired_rows,
    );

    let mut cycles: Vec<&CycleRow> = census.rows.iter().flat_map(|row| &row.cycles).collect();
    cycles.sort_by(|a, b| {
        (a.row.as_str(), a.fragment_a, a.fragment_b).cmp(&(
            b.row.as_str(),
            b.fragment_a,
            b.fragment_b,
        ))
    });
    let cycle_rows: Vec<Vec<String>> = cycles
        .iter()
        .map(|row| {
            vec![
                row.row.clone(),
                row.fragment_a.to_string(),
                row.fragment_b.to_string(),
                row.leaf_face_a.clone(),
                row.leaf_face_b.clone(),
                row.trace_cell.clone(),
                row.bit.to_string(),
                row.existing.clone(),
                row.incoming.clone(),
                row.partner_has_crossing.to_string(),
                row.seed_answer_independent.clone(),
            ]
        })
        .collect();
    let cycles_csv = csv(
        &[
            "row",
            "fragment_a",
            "fragment_b",
            "leaf_face_a",
            "leaf_face_b",
            "trace_cell",
            "bit",
            "existing",
            "incoming",
            "partner_has_crossing",
            "seed_answer_independent",
        ],
        &cycle_rows,
    );

    let mut totals: BTreeMap<String, usize> = BTreeMap::new();
    let mut per_row: BTreeMap<String, Value> = BTreeMap::new();
    for row in &census.rows {
        let mut dispositions: BTreeMap<String, usize> = BTreeMap::new();
        for cell in &row.cells {
            *dispositions
                .entry(cell.proposed_disposition.clone())
                .or_insert(0) += 1;
            *totals.entry(cell.proposed_disposition.clone()).or_insert(0) += 1;
        }
        per_row.insert(
            row.name.clone(),
            json!({
                "stage": row.stage,
                "cells": row.cells.len(),
                "dispositions": dispositions,
                "unpaired": row.unpaired.len(),
                "cycles": row.cycles.len(),
            }),
        );
    }
    let cell_count = cells.len();
    let summary = json!({
        "schema": "census1/1",
        "packet": "CENSUS-1",
        "rows": per_row,
        "totals": {
            "cells": cell_count,
            "unpaired": unpaired.len(),
            "cycles": cycles.len(),
            "dispositions": totals,
        },
        "reconciliation": {
            "headrest_shoulder_skin_cells": cell_count_for(&census, "f1/grown/headrest_shoulder_skin"),
            "mono_downstream_wb_upper_aft_cells": cell_count_for(&census, "f1/mono_downstream/wb_upper_aft"),
            "track_rod_left_cells": cell_count_for(&census, "f1/track_rod_left"),
            "engine_cover_sheets_cells": cell_count_for(&census, "f1/engine_cover_sheets"),
            "engine_cover_core_cells": cell_count_for(&census, "f1/engine_cover_core"),
            "ladder_02_rim_bead_unpaired": unpaired_count_for(&census, "f1/ladder/02_rim_bead"),
        },
        "notes": {
            "sample": "face vertex centroid (excluded cells carry no cell_seed)",
            "ray": "independent fan-triangle cast along +x,+y,+z against every other leaf; boundary -> ?",
            "cover_whole_requires": "no certified contact, no arc, and a unanimous (+ or -) point answer",
            "seed_answer_independent": "not_measured; nary_conflict_census exposes one conflict site, not a seeded rerun",
            "arc_measurement": "the independent per-face trace runs on every row that reaches the R3 identity verdict or R4; on a cover-completeness refusal the trace is skipped under the 2 h budget and arc_count/arc_touches_cell are unmeasured (0/false), with the witness failure_kinds and the pair-contact columns carrying the classification",
        },
    });
    let summary_json = serde_json::to_string_pretty(&summary).expect("the summary serializes");
    (cells_csv, unpaired_csv, cycles_csv, summary_json)
}

fn cell_count_for(census: &Census, row: &str) -> usize {
    census
        .rows
        .iter()
        .find(|entry| entry.name == row)
        .map(|entry| entry.cells.len())
        .unwrap_or(0)
}

fn unpaired_count_for(census: &Census, row: &str) -> usize {
    census
        .rows
        .iter()
        .find(|entry| entry.name == row)
        .map(|entry| entry.unpaired.len())
        .unwrap_or(0)
}

fn output_dir() -> PathBuf {
    if let Ok(path) = std::env::var("CENSUS1_OUT") {
        return PathBuf::from(path);
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("loop")
        .join("geomap")
        .join("census1")
}

fn write_outputs(census: &Census) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
    let first = emit(census);
    let second = emit(census);
    assert_eq!(first.0, second.0, "cells.csv emission is not deterministic");
    assert_eq!(
        first.1, second.1,
        "unpaired.csv emission is not deterministic"
    );
    assert_eq!(
        first.2, second.2,
        "cycles.csv emission is not deterministic"
    );
    assert_eq!(
        first.3, second.3,
        "summary.json emission is not deterministic"
    );
    let dir = output_dir();
    std::fs::create_dir_all(&dir).expect("the census output directory exists");
    let cells = dir.join("cells.csv");
    let unpaired = dir.join("unpaired.csv");
    let cycles = dir.join("cycles.csv");
    let summary = dir.join("summary.json");
    std::fs::write(&cells, first.0).expect("cells.csv writes");
    std::fs::write(&unpaired, first.1).expect("unpaired.csv writes");
    std::fs::write(&cycles, first.2).expect("cycles.csv writes");
    std::fs::write(&summary, first.3).expect("summary.json writes");
    (cells, unpaired, cycles, summary)
}

fn check_reconciliation(census: &Census) {
    let cases: [(&str, usize); 5] = [
        ("f1/grown/headrest_shoulder_skin", 3),
        ("f1/mono_downstream/wb_upper_aft", 18),
        ("f1/track_rod_left", 1),
        ("f1/engine_cover_sheets", 2),
        ("f1/engine_cover_core", 117),
    ];
    for (row, expected) in cases {
        let got = cell_count_for(census, row);
        assert_eq!(
            got, expected,
            "CENSUS-1 STOP: {row} excluded cells = {got}, sweep says {expected}"
        );
    }
    let unpaired = unpaired_count_for(census, "f1/ladder/02_rim_bead");
    assert_eq!(
        unpaired, 112,
        "CENSUS-1 STOP: f1/ladder/02_rim_bead unpaired cells = {unpaired}, sweep says 112"
    );
}

// ---------------------------------------------------------------------------
// Tests.
// ---------------------------------------------------------------------------

#[test]
fn the_ray_oracle_classifies_inside_outside_and_boundary() {
    let lo = [0.0, 0.0, 0.0]; // H-3: synthetic unit-box corner
    let hi = [1.0, 1.0, 1.0]; // H-3: synthetic unit-box corner
    let vertices = vec![
        [lo[0], lo[1], lo[2]],
        [hi[0], lo[1], lo[2]],
        [hi[0], hi[1], lo[2]],
        [lo[0], hi[1], lo[2]],
        [lo[0], lo[1], hi[2]],
        [hi[0], lo[1], hi[2]],
        [hi[0], hi[1], hi[2]],
        [lo[0], hi[1], hi[2]],
    ];
    let quads = [
        [0usize, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ];
    let boundary = truck_shapeops::boolean::nary::LeafBoundary::from_parts(
        vertices,
        quads
            .iter()
            .map(|quad| {
                (
                    quad.to_vec(),
                    vec![truck_shapeops::boolean::nary::CarrierClass::Line; 4],
                )
            })
            .collect(),
    )
    .expect("the synthetic box is closed and oriented");
    let leaf = LeafSolid::from_boundary(0, boundary);
    let triangles = vec![triangles_of(&leaf)];
    let inside = ray_votes([0.5, 0.5, 0.5], &triangles);
    assert_eq!(inside, ['+', '+', '+'], "inside -> all +");
    let outside = ray_votes([2.0, 2.0, 2.0], &triangles);
    assert_eq!(outside, ['-', '-', '-'], "outside -> all -");
    let boundary_point = ray_votes([0.5, 0.5, 0.0], &triangles);
    assert_eq!(boundary_point, ['?', '?', '?'], "on a face -> ?");
}

#[test]
#[ignore = "measurement tier: emits loop/geomap/census1"]
fn census1_measure() {
    let census = measure().expect("the population reaches the measurement");
    for row in &census.rows {
        eprintln!(
            "CENSUS-1 {} stage={} cells={} unpaired={} cycles={}",
            row.name,
            row.stage,
            row.cells.len(),
            row.unpaired.len(),
            row.cycles.len()
        );
    }
    let (cells, unpaired, cycles, summary) = write_outputs(&census);
    eprintln!(
        "CENSUS-1 wrote {} {} {} {}",
        cells.display(),
        unpaired.display(),
        cycles.display(),
        summary.display()
    );
    if std::env::var("CENSUS1_ONLY").is_err() {
        check_reconciliation(&census);
    }
}

#[test]
#[ignore = "measurement tier: re-runs the cheap thin rows twice"]
fn census1_determinism_cheap() {
    // Engine-cover and ladder rows dominate the two-hour budget; the emitter
    // is asserted deterministic over the full population in `write_outputs`,
    // and the thin rows are recomputed here end to end twice.
    let cheap_specs: Vec<RowSpec> = population()
        .into_iter()
        .filter(|spec| spec.name.contains("wb_upper_aft") || spec.name.contains("track_rod_left"))
        .collect();
    let first = measure_specs(cheap_specs.clone()).expect("the cheap population measures");
    let again = measure_specs(cheap_specs).expect("the cheap population measures again");
    let first_emit = emit(&first);
    let again_emit = emit(&again);
    assert_eq!(first_emit.0, again_emit.0, "two runs disagree on cells.csv");
    assert_eq!(
        first_emit.1, again_emit.1,
        "two runs disagree on unpaired.csv"
    );
    assert_eq!(
        first_emit.2, again_emit.2,
        "two runs disagree on cycles.csv"
    );
    assert_eq!(
        first_emit.3, again_emit.3,
        "two runs disagree on summary.json"
    );
}
