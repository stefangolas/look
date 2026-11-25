//! FLOW-1: the construction pipeline's refusing-cell data flow.
//!
//! Measurement only. It rebuilds the CENSUS-1 population through the same
//! R0/R1 collection chain `realize_tree` uses, runs R2 (`nary_contact`), the
//! G-2 upgrade, R3 (`nary_split`) and, where R3 succeeds, R4
//! (`nary_classify`), and records what each stage boundary carries and loses.
//!
//! Unlike CENSUS-1, the independent per-face trace is forced onto every face
//! the report names, so `arc_count == 0` on a cover-refused face is a
//! measurement, not a budget skip.
//!
//! ```console
//! cargo test --profile quick -p truck123d --test flow1_cells -- --ignored --nocapture
//! ```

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
use truck_base::cgmath64::{Point3, Vector4};
use truck_epistemics::P2Grade;
use truck_geometry::prelude::{
    BSplineSurface, KnotVec, NurbsSurface, ParametricSurface, SearchNearestParameter,
};
use truck_shapeops::boolean::contact::nary_contact;
use truck_shapeops::boolean::float_trace::{
    EdgeFaceSeed, TraceOutcome, edge_face_roots, trace_operands,
};
use truck_shapeops::boolean::nary::{
    Contacts, FacePairContact, FaceRef, PairOutcome, RationalNet, upgrade_contacts,
};
use truck_shapeops::boolean::nassemble::{LOCAL_ID_BASE, SHARED_ID_BASE, is_shared_identity};
use truck_shapeops::boolean::nclassify::{nary_classify, nary_conflict_census};
use truck_shapeops::boolean::nsplit::nary_split;
use truck_shapeops::boolean::select::Fragments;
use truck_shapeops::boolean::trace_ledger::TraceLedger;
use truck123d::test_internals::csg::{self, Csg};
use truck123d::test_internals::leaf::{self, LeafSolid};
use truck123d::{BooleanNode, ModeValue, TreeNode};

type FaceKey = (usize, u32);
type Box3 = [[f64; 3]; 2];

// ---------------------------------------------------------------------------
// Population: identical to CENSUS-1.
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
// R0/R1 collection, identical to `realize_tree`.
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
// R2 / G-2 / R3 / R4.
// ---------------------------------------------------------------------------

struct MemberRun {
    leaves: Vec<LeafSolid>,
    contacts: Option<Contacts>,
    fragments: Option<Fragments>,
    trace: Option<TraceOutcome>,
    trace_faces: BTreeSet<FaceKey>,
    conflict: Option<truck_shapeops::boolean::nclassify::ConflictCensus>,
    stage: &'static str,
    detail: Option<String>,
}

fn trace_state_from_faces(leaves: &[LeafSolid], faces: &BTreeSet<FaceKey>) -> Vec<Vec<u8>> {
    let mut state: Vec<Vec<u8>> = leaves
        .iter()
        .map(|leaf| vec![0u8; leaf.boundary().faces().len()])
        .collect();
    for &(leaf, face) in faces {
        if let Some(row) = state.get_mut(leaf) {
            if let Some(slot) = row.get_mut(face as usize) {
                *slot = 1;
            }
        }
    }
    state
}

fn tier_notes(trace: &TraceOutcome) -> String {
    format!(
        "seeds={} arcs={} unmatched_exit={} singular={} broadphase_misses={}",
        trace.report.seeds,
        trace.arcs.len(),
        trace.report.unmatched_exit,
        trace.report.singular,
        trace.report.broadphase_misses
    )
}

/// The independent trace, run once per named face.
///
/// The global `trace_operands` call tests every named face's edges against the
/// faces of every leaf that appears anywhere in the pair set. That is quadratic
/// on a 19-leaf row and outside the FLOW-1 compute budget. Running the same
/// seam once per face, with a leaf slice cut to that face's own leaf plus the
/// leaves of the pairs touching it, is equivalent for the face's own arc: an
/// arc on F from G needs G's box to meet an edge box of F, hence F's box, so
/// (F, G) is in R2's broadphase. The pair set is remapped into the slice and
/// the resulting `(0, face)` record is mapped back to `(L, face)`.
fn trace_face_locally(
    leaves: &[LeafSolid],
    pairs: &[FacePairContact],
    key: FaceKey,
) -> (
    Vec<Vec<[f64; 2]>>,
    Vec<truck_shapeops::boolean::float_trace::TraceResidual>,
    bool,
    Vec<EdgeFaceSeed>,
) {
    let mut partners: BTreeSet<usize> = BTreeSet::new();
    for pair in pairs {
        let left = (pair.left().leaf(), pair.left().face());
        let right = (pair.right().leaf(), pair.right().face());
        if left == key {
            partners.insert(right.0);
        } else if right == key {
            partners.insert(left.0);
        }
    }
    if partners.is_empty() {
        return (Vec::new(), Vec::new(), false, Vec::new());
    }
    let mut order: Vec<usize> = vec![key.0];
    order.extend(partners.iter().copied());
    let subset_leaves: Vec<LeafSolid> = order.iter().map(|&index| leaves[index].clone()).collect();
    let remap: BTreeMap<usize, usize> = order
        .iter()
        .enumerate()
        .map(|(position, &leaf)| (leaf, position))
        .collect();
    let mut subset_pairs: Vec<FacePairContact> = Vec::new();
    for pair in pairs {
        let left = (pair.left().leaf(), pair.left().face());
        let right = (pair.right().leaf(), pair.right().face());
        if left != key && right != key {
            continue;
        }
        let mapped_left = (remap.get(&left.0).copied().unwrap_or(0), left.1);
        let mapped_right = (remap.get(&right.0).copied().unwrap_or(0), right.1);
        subset_pairs.push(FacePairContact::new(
            FaceRef::new(mapped_left.0, mapped_left.1),
            FaceRef::new(mapped_right.0, mapped_right.1),
            pair.outcome().clone(),
        ));
    }
    let mut state: Vec<Vec<u8>> = subset_leaves
        .iter()
        .map(|leaf| vec![0u8; leaf.boundary().faces().len()])
        .collect();
    if let Some(row) = state.first_mut() {
        if let Some(slot) = row.get_mut(key.1 as usize) {
            *slot = 1;
        }
    }
    let outcome = trace_operands(&subset_leaves, &subset_pairs, &state);
    let own = (0usize, key.1);
    let seeds: Vec<EdgeFaceSeed> = outcome
        .seeds
        .iter()
        .map(|seed| {
            let mut remapped = seed.clone();
            remapped.id.edge_leaf = order
                .get(seed.id.edge_leaf)
                .copied()
                .unwrap_or(seed.id.edge_leaf);
            remapped.id.other_leaf = order
                .get(seed.id.other_leaf)
                .copied()
                .unwrap_or(seed.id.other_leaf);
            remapped
        })
        .collect();
    (
        outcome.per_face.get(&own).cloned().unwrap_or_default(),
        outcome
            .per_face_residuals
            .get(&own)
            .cloned()
            .unwrap_or_default(),
        outcome.bad_faces.contains(&own),
        seeds,
    )
}

fn progress_log(message: &str) {
    let Ok(dir) = std::env::var("FLOW1_OUT") else {
        return;
    };
    let dir = PathBuf::from(dir);
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("progress.log");
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        use std::io::Write;
        let _ = writeln!(file, "{message}");
    }
}

fn merged_face_trace(
    leaves: &[LeafSolid],
    pairs: &[FacePairContact],
    faces: &BTreeSet<FaceKey>,
) -> TraceOutcome {
    let mut merged = TraceOutcome::default();
    for &key in faces {
        progress_log(&format!("trace face {}:{} begin", key.0, key.1));
        let (arcs, residuals, bad, seeds) = trace_face_locally(leaves, pairs, key);
        if !arcs.is_empty() {
            merged.per_face.insert(key, arcs);
        }
        if !residuals.is_empty() {
            merged.per_face_residuals.insert(key, residuals);
        }
        if bad {
            merged.bad_faces.insert(key);
        }
        merged.seeds.extend(seeds);
        merged.report.seeds += 1;
        progress_log(&format!("trace face {}:{} done", key.0, key.1));
    }
    merged
}

fn run_member(leaves: Vec<LeafSolid>, coarse: bool) -> MemberRun {
    run_member_with_trace(leaves, coarse, true)
}

fn run_member_with_trace(leaves: Vec<LeafSolid>, coarse: bool, want_trace: bool) -> MemberRun {
    let contacts = match nary_contact(&leaves) {
        Ok(contacts) => contacts,
        Err(cause) => {
            return MemberRun {
                leaves,
                contacts: None,
                fragments: None,
                trace: None,
                trace_faces: BTreeSet::new(),
                conflict: None,
                stage: "R2-contact",
                detail: Some(format!("{cause:?}")),
            };
        }
    };
    let upgraded = upgrade_contacts(&leaves, &contacts);
    let (fragments, stage, detail) = match nary_split(&leaves, &upgraded) {
        Ok(fragments) => match nary_classify(&fragments, &leaves) {
            Ok(_) => (Some(fragments), "passed_R4", None),
            Err(cause) => (
                Some(fragments),
                "R4-classify",
                Some(format!(
                    "{cause:?} {:?}",
                    truck_epistemics::realize::CauseInfo::evidence(&cause)
                )),
            ),
        },
        Err(cause) => (None, "R3-split", Some(format!("{cause:?}"))),
    };

    // The faces this report will name are forced into the independent trace:
    // every excluded and singular cover cell, every face of an unpaired 1-cell,
    // and both faces of the R4 conflict site. This is what makes the arc count
    // a measurement rather than a consequence of the R2 pair outcome.
    let mut trace_faces: BTreeSet<FaceKey> = BTreeSet::new();
    let mut conflict = None;
    if !coarse {
        for cell in upgraded.cover().excluded() {
            trace_faces.insert((cell.leaf(), cell.face()));
        }
        for cell in upgraded.cover().singular() {
            trace_faces.insert((cell.leaf(), cell.face()));
        }
        if detail
            .as_deref()
            .is_some_and(|text| text.contains("unpaired_cells"))
        {
            for row in unpaired_rows("", &leaves, &upgraded, None) {
                trace_faces.insert((row.leaf, row.face_a));
                trace_faces.insert((row.leaf, row.face_b));
                if let Some(partner) = row.partner_face {
                    trace_faces.insert((row.leaf, partner));
                }
            }
        }
        conflict = fragments
            .as_ref()
            .map(|fragments| nary_conflict_census(fragments, &leaves));
        if let Some(census) = &conflict {
            if let Some(site) = &census.conflict {
                trace_faces.insert((site.left_leaf, site.left_face));
                trace_faces.insert((site.right_leaf, site.right_face));
            }
        }
    }
    let trace = if !want_trace || trace_faces.is_empty() {
        None
    } else {
        Some(merged_face_trace(&leaves, upgraded.pairs(), &trace_faces))
    };
    if let Some(trace) = &trace {
        eprintln!("FLOW-1 trace {}", tier_notes(trace));
    }
    MemberRun {
        leaves,
        contacts: Some(upgraded),
        fragments,
        trace,
        trace_faces,
        conflict,
        stage,
        detail,
    }
}

fn run_csg(csg: &Csg, coarse: bool) -> Result<MemberRun, String> {
    run_csg_with_trace(csg, coarse, true)
}

fn run_csg_with_trace(csg: &Csg, coarse: bool, want_trace: bool) -> Result<MemberRun, String> {
    match csg {
        Csg::Compound { members, .. } => {
            for member in members {
                let run = run_csg_with_trace(member, coarse, want_trace)?;
                if run.stage != "passed_R4" {
                    return Ok(run);
                }
            }
            let last = members
                .last()
                .ok_or_else(|| "an empty compound has no member".to_string())?;
            run_csg_with_trace(last, coarse, want_trace)
        }
        Csg::Leaf { .. } | Csg::Op { .. } => Ok(run_member_with_trace(
            member_leaves(csg)?,
            coarse,
            want_trace,
        )),
    }
}

// ---------------------------------------------------------------------------
// Geometry helpers.
// ---------------------------------------------------------------------------

fn bbox_of(leaf: &LeafSolid, face: u32) -> Option<Box3> {
    leaf.boundary().face_bbox(face as usize)
}

/// The INCLUSIVE AABB overlap R2's broadphase uses (`contact.rs:boxes_touch`).
fn boxes_touch(left: Box3, right: Box3) -> bool {
    left[0]
        .iter()
        .zip(right[1].iter())
        .all(|(low, high)| low <= high)
        && right[0]
            .iter()
            .zip(left[1].iter())
            .all(|(low, high)| low <= high)
}

fn box_str(value: Option<Box3>) -> String {
    match value {
        Some([lo, hi]) => format!(
            "{:.17e},{:.17e},{:.17e}|{:.17e},{:.17e},{:.17e}",
            lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]
        ),
        None => "not_computable".to_string(),
    }
}

fn face_arcs<'a>(trace: Option<&'a TraceOutcome>, leaf: usize, face: u32) -> &'a [Vec<[f64; 2]>] {
    trace
        .and_then(|trace| trace.per_face.get(&(leaf, face)))
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn residual_text(trace: Option<&TraceOutcome>, leaf: usize, face: u32) -> String {
    trace
        .and_then(|trace| trace.per_face_residuals.get(&(leaf, face)))
        .map(|rows| {
            rows.iter()
                .map(|row| format!("{}:{}", row.kind.label(), row.detail))
                .collect::<Vec<_>>()
                .join(" | ")
        })
        .unwrap_or_default()
}

fn arc_text(arcs: &[Vec<[f64; 2]>]) -> String {
    arcs.iter()
        .map(|arc| {
            arc.iter()
                .map(|point| format!("{:.17e},{:.17e}", point[0], point[1]))
                .collect::<Vec<_>>()
                .join(";")
        })
        .collect::<Vec<_>>()
        .join("|")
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

/// The authored edge nearest a model point on `leaf`, from the authored edge
/// map. Used to look `on_shared` up on the authored edge a cell edge lies on,
/// never on the synthetic sub-edge key.
fn nearest_authored_edge_key(
    leaf: &LeafSolid,
    map: &BTreeMap<(usize, usize), Vec<u32>>,
    point: [f64; 3],
) -> Option<(usize, usize)> {
    let verts = leaf.boundary().vertices();
    let mut best: Option<(f64, (usize, usize))> = None;
    for &(a, b) in map.keys() {
        let (Some(pa), Some(pb)) = (verts.get(a), verts.get(b)) else {
            continue;
        };
        let ab = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]];
        let length = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
        let t = if length > 0.0 {
            (((point[0] - pa[0]) * ab[0] + (point[1] - pa[1]) * ab[1] + (point[2] - pa[2]) * ab[2])
                / length)
                .clamp(0.0, 1.0)
        } else {
            0.0
        };
        let closest = [pa[0] + ab[0] * t, pa[1] + ab[1] * t, pa[2] + ab[2] * t];
        let distance = model_distance(point, closest);
        if best.is_none_or(|(current, _)| distance < current) {
            best = Some((distance, (a, b)));
        }
    }
    best.map(|(_, edge)| edge)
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

// ---------------------------------------------------------------------------
// Section A: face-level pair closure.
// ---------------------------------------------------------------------------

fn pair_index(contacts: &Contacts) -> BTreeMap<(usize, u32, usize, u32), usize> {
    let mut index = BTreeMap::new();
    for (position, pair) in contacts.pairs().iter().enumerate() {
        let left = (pair.left().leaf(), pair.left().face());
        let right = (pair.right().leaf(), pair.right().face());
        let key = if left <= right {
            (left.0, left.1, right.0, right.1)
        } else {
            (right.0, right.1, left.0, left.1)
        };
        index.insert(key, position);
    }
    index
}

struct FaceVerdict {
    certified: usize,
    unresolved: usize,
    refused: usize,
    absent_disjoint: usize,
    absent_touch: usize,
    not_computable: usize,
    pairs: usize,
    verdict: String,
}

impl FaceVerdict {
    fn new() -> Self {
        Self {
            certified: 0,
            unresolved: 0,
            refused: 0,
            absent_disjoint: 0,
            absent_touch: 0,
            not_computable: 0,
            pairs: 0,
            verdict: String::new(),
        }
    }

    fn finish(&mut self) {
        self.verdict = if self.pairs == 0 {
            "unknown:no_other_leaf_faces".to_string()
        } else if self.certified > 0 {
            "contact_certified".to_string()
        } else if self.unresolved > 0 {
            "search_budget".to_string()
        } else if self.refused + self.absent_disjoint == self.pairs {
            "no_contact_proven".to_string()
        } else {
            format!(
                "unknown:absent_boxes_touch={};not_computable={};refused={}",
                self.absent_touch, self.not_computable, self.refused
            )
        };
    }
}

struct FacePairRow {
    row: String,
    cell_leaf: usize,
    cell_face: u32,
    other_leaf: usize,
    other_face: u32,
    in_contacts: bool,
    pair_outcome: String,
    witness_stage: String,
    witness_detail: String,
    enclosure_left: String,
    enclosure_right: String,
    enclosure_disjoint: String,
    proof: String,
}

fn face_pair_rows(
    row: &str,
    leaves: &[LeafSolid],
    contacts: &Contacts,
    index: &BTreeMap<(usize, u32, usize, u32), usize>,
    boxes: &[Vec<Option<Box3>>],
    cell_leaf: usize,
    cell_face: u32,
) -> (Vec<FacePairRow>, FaceVerdict) {
    let mut rows = Vec::new();
    let mut verdict = FaceVerdict::new();
    let left_box = boxes
        .get(cell_leaf)
        .and_then(|row| row.get(cell_face as usize))
        .copied()
        .flatten();
    for other_leaf in 0..leaves.len() {
        if other_leaf == cell_leaf {
            continue;
        }
        let faces = leaves[other_leaf].boundary().faces().len();
        for other_face in 0..faces {
            verdict.pairs += 1;
            let right_box = boxes
                .get(other_leaf)
                .and_then(|row| row.get(other_face))
                .copied()
                .flatten();
            let contact = if cell_leaf <= other_leaf {
                index
                    .get(&(cell_leaf, cell_face, other_leaf, other_face as u32))
                    .and_then(|position| contacts.get(*position))
            } else {
                index
                    .get(&(other_leaf, other_face as u32, cell_leaf, cell_face))
                    .and_then(|position| contacts.get(*position))
            };
            let (in_contacts, outcome, stage, detail) = match contact {
                Some(pair) => match pair.outcome() {
                    PairOutcome::Certified(_) => {
                        verdict.certified += 1;
                        (true, "Certified", String::new(), String::new())
                    }
                    PairOutcome::Unresolved(failure) => {
                        verdict.unresolved += 1;
                        (
                            true,
                            "Unresolved",
                            failure.stage().to_string(),
                            failure.detail().to_string(),
                        )
                    }
                    PairOutcome::Refused(failure) => {
                        verdict.refused += 1;
                        (
                            true,
                            "Refused",
                            failure.stage().to_string(),
                            failure.detail().to_string(),
                        )
                    }
                },
                None => (false, "absent", String::new(), String::new()),
            };
            let (disjoint, disjoint_bool) = match (left_box, right_box) {
                (Some(left), Some(right)) => {
                    if boxes_touch(left, right) {
                        ("false".to_string(), Some(false))
                    } else {
                        ("true".to_string(), Some(true))
                    }
                }
                _ => ("not_computable".to_string(), None),
            };
            let proof = match outcome {
                "Certified" => "certified",
                "Unresolved" => "unresolved",
                "Refused" => "refused",
                _ => {
                    match disjoint_bool {
                        Some(true) => verdict.absent_disjoint += 1,
                        Some(false) => verdict.absent_touch += 1,
                        None => verdict.not_computable += 1,
                    }
                    if disjoint_bool == Some(true) {
                        "enclosure_disjoint"
                    } else {
                        "absent_unproven"
                    }
                }
            };
            rows.push(FacePairRow {
                row: row.to_string(),
                cell_leaf,
                cell_face,
                other_leaf,
                other_face: other_face as u32,
                in_contacts,
                pair_outcome: outcome.to_string(),
                witness_stage: stage,
                witness_detail: detail,
                enclosure_left: box_str(left_box),
                enclosure_right: box_str(right_box),
                enclosure_disjoint: disjoint,
                proof: proof.to_string(),
            });
        }
    }
    verdict.finish();
    (rows, verdict)
}

// ---------------------------------------------------------------------------
// Section B/C: cell records.
// ---------------------------------------------------------------------------

fn grade_str(grade: Option<&P2Grade>) -> String {
    match grade {
        None => "none".to_string(),
        Some(P2Grade::Certified) => "certified".to_string(),
        Some(P2Grade::Snapped { .. }) => "snapped".to_string(),
        Some(P2Grade::FloatDecided) => "float_decided".to_string(),
    }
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

struct CellRow {
    kind: String,
    row: String,
    leaf: usize,
    face: u32,
    grade: String,
    witness_stage: String,
    witness_detail: String,
    parsed_class: String,
    cell_domain: String,
    arc_count: usize,
    arc_measured: bool,
    residuals: String,
    has_arc: bool,
    arc_touches_cell: String,
    face_verdict: String,
    certified: usize,
    unresolved: usize,
    refused: usize,
    absent_disjoint: usize,
    absent_touch: usize,
    not_computable: usize,
    verified_disposition: String,
    proof_note: String,
}

fn disposition_for(grade: &str, verdict: &FaceVerdict, has_arc: bool) -> (String, String) {
    if grade != "none" {
        return (
            "unknown:graded_exclusion_consumed_by_r3".to_string(),
            "graded exclusion is consumed by R3, not a refusal".to_string(),
        );
    }
    match verdict.verdict.as_str() {
        "no_contact_proven" => (
            "cover_proven".to_string(),
            format!(
                "every one of {} other-leaf pairs is Refused or enclosure_disjoint",
                verdict.pairs
            ),
        ),
        "contact_certified" => {
            if has_arc {
                (
                    "unknown:arc_on_face_cell_domain_absent".to_string(),
                    format!(
                        "{} Certified pair(s) and a measured arc on the face; the cell domain is not carried",
                        verdict.certified
                    ),
                )
            } else {
                (
                    "contact_requires_arc".to_string(),
                    format!(
                        "{} Certified pair(s) and a measured empty face trace",
                        verdict.certified
                    ),
                )
            }
        }
        other if other.starts_with("mixed") => {
            if verdict.certified == 0 && verdict.unresolved > 0 {
                (
                    "search_budget".to_string(),
                    format!(
                        "no Certified pair; {} Unresolved first failing fact",
                        verdict.unresolved
                    ),
                )
            } else {
                (format!("unknown:{other}"), other.to_string())
            }
        }
        "search_budget" => (
            "search_budget".to_string(),
            format!(
                "no Certified pair; {} Unresolved first failing fact",
                verdict.unresolved
            ),
        ),
        other => (format!("unknown:{other}"), other.to_string()),
    }
}

// ---------------------------------------------------------------------------
// Section D: unpaired 1-cells and the cycle.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct EdgeUse {
    face: u32,
    forward: bool,
    fragment: usize,
}

struct UnpairedRow {
    row: String,
    leaf: usize,
    from_id: u64,
    to_id: u64,
    uses: usize,
    fragment_a: Option<usize>,
    face_a: u32,
    fragment_b: Option<usize>,
    face_b: u32,
    partner_face: Option<u32>,
    on_shared_authored_edge: bool,
    partner_has_crossing: bool,
    crossing_distance_uv: Option<f64>,
    classification: String,
    verified_disposition: String,
}

fn unpaired_rows(
    row: &str,
    leaves: &[LeafSolid],
    contacts: &Contacts,
    trace: Option<&TraceOutcome>,
) -> Vec<UnpairedRow> {
    let cover = contacts.cover();
    let mut uses: BTreeMap<(usize, u64, u64), Vec<EdgeUse>> = BTreeMap::new();
    let mut model_of: BTreeMap<(usize, u64), [f64; 3]> = BTreeMap::new();
    for cell in cover.regular() {
        for (position, id) in cell.ids().iter().enumerate() {
            if let Some(vertex) = cell.vertices().get(position) {
                model_of.entry((cell.leaf(), *id)).or_insert(*vertex);
            }
        }
    }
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
        leaves.iter().map(authored_edges).collect();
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
        let first = members.first().copied();
        let second = members
            .iter()
            .copied()
            .find(|use_| first.is_some_and(|first| use_.fragment != first.fragment));
        let first_face = first.map(|use_| use_.face).unwrap_or(0);
        let adjacent = model_of
            .get(&(leaf_index, a))
            .or_else(|| model_of.get(&(leaf_index, b)))
            .and_then(|anchor| {
                let map = authored.get(leaf_index)?;
                let edge = nearest_authored_edge_key(&leaves[leaf_index], map, *anchor)?;
                map.get(&edge).map(|faces| {
                    let mut unique = faces.clone();
                    unique.sort_unstable();
                    unique.dedup();
                    unique
                })
            })
            .unwrap_or_default();
        let adjacent_partner = adjacent.iter().copied().find(|face| *face != first_face);
        let second_member_face = second.map(|use_| use_.face);
        let face_b = adjacent_partner
            .or(second_member_face)
            .unwrap_or(first_face);
        let partner_face = adjacent_partner.or(second_member_face);
        let on_shared = adjacent.len() >= 2;
        let partner_has_crossing = partner_face
            .map(|partner| !face_arcs(trace, leaf_index, partner).is_empty())
            .unwrap_or(false);
        let crossing_distance_uv = if partner_has_crossing {
            let partner = partner_face.unwrap_or(face_b);
            let leaf = &leaves[leaf_index];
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
        let (classification, disposition) = if on_shared && partner_has_crossing {
            (
                "shared_edge_crossing".to_string(),
                "identity_shared".to_string(),
            )
        } else if !on_shared && !partner_has_crossing {
            (
                "partnerless_not_shared".to_string(),
                "identity_partnerless".to_string(),
            )
        } else {
            (
                format!("other:on_shared={on_shared};partner_has_crossing={partner_has_crossing}"),
                "unknown:other_unpaired_relation".to_string(),
            )
        };
        rows.push(UnpairedRow {
            row: row.to_string(),
            leaf: leaf_index,
            from_id: a,
            to_id: b,
            uses: members.len(),
            fragment_a: first.map(|use_| use_.fragment),
            face_a: first_face,
            fragment_b: second.map(|use_| use_.fragment),
            face_b,
            partner_face,
            on_shared_authored_edge: on_shared,
            partner_has_crossing,
            crossing_distance_uv,
            classification,
            verified_disposition: disposition,
        });
    }
    rows
}

fn model_distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn local_identity(id: u64) -> bool {
    (LOCAL_ID_BASE..SHARED_ID_BASE).contains(&id)
}

fn identity_arm(id: u64, authored_count: usize) -> &'static str {
    if (id as usize) < authored_count {
        "authored_bits"
    } else if is_shared_identity(id) {
        "canonical_vertex"
    } else if local_identity(id) {
        "local_vertex_identity"
    } else {
        "unknown"
    }
}

/// Writes the REWORK-1 unpaired measurement: both end ids, the arm that minted
/// each, the nearest authored edge and its partner face, the model gap between
/// the two identities of one crossing, and the bin.
fn pathfix_unpaired_csv(rows: &[UnpairedRow], leaves: &[LeafSolid], contacts: &Contacts) -> String {
    let mut points: BTreeMap<(usize, u64), ([f64; 3], u32)> = BTreeMap::new();
    for cell in contacts.cover().regular() {
        for (index, id) in cell.ids().iter().enumerate() {
            if let Some(vertex) = cell.vertices().get(index) {
                points
                    .entry((cell.leaf(), *id))
                    .or_insert((*vertex, cell.face()));
            }
        }
    }
    let authored: Vec<BTreeMap<(usize, usize), Vec<u32>>> =
        leaves.iter().map(authored_edges).collect();
    let synthetic = |leaf: usize, row: &UnpairedRow| -> Option<(u64, [f64; 3], u32)> {
        let count = leaves.get(leaf)?.boundary().vertices().len();
        for id in [row.from_id, row.to_id] {
            if (id as usize) >= count {
                if let Some(&(point, face)) = points.get(&(leaf, id)) {
                    return Some((id, point, face));
                }
            }
        }
        None
    };
    let authored_end = |leaf: usize, row: &UnpairedRow| -> Option<u64> {
        let count = leaves.get(leaf)?.boundary().vertices().len();
        [row.from_id, row.to_id]
            .into_iter()
            .find(|id| (*id as usize) < count)
    };
    let nearest_authored_edge =
        |leaf: usize, row: &UnpairedRow| -> Option<((usize, usize), Option<u32>)> {
            let leaf_solid = leaves.get(leaf)?;
            let points_here = leaf_solid.boundary().vertices();
            let anchor = [row.from_id, row.to_id]
                .into_iter()
                .find_map(|id| points.get(&(leaf, id)).map(|(point, _)| *point))
                .or_else(|| {
                    authored_end(leaf, row).and_then(|id| points_here.get(id as usize).copied())
                })?;
            let map = authored.get(leaf)?;
            let mut best: Option<(f64, (usize, usize), Option<u32>)> = None;
            for (&(a, b), faces) in map {
                let (Some(pa), Some(pb)) = (points_here.get(a), points_here.get(b)) else {
                    continue;
                };
                let ab = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]];
                let length = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
                let t = if length > 0.0 {
                    (((anchor[0] - pa[0]) * ab[0]
                        + (anchor[1] - pa[1]) * ab[1]
                        + (anchor[2] - pa[2]) * ab[2])
                        / length)
                        .clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let closest = [pa[0] + ab[0] * t, pa[1] + ab[1] * t, pa[2] + ab[2] * t];
                let distance = model_distance(anchor, closest);
                let partner = {
                    let mut unique = faces.clone();
                    unique.sort_unstable();
                    unique.dedup();
                    unique.into_iter().find(|face| *face != row.face_a)
                };
                if best.as_ref().is_none_or(|(b, _, _)| distance < *b) {
                    best = Some((distance, (a, b), partner));
                }
            }
            best.map(|(_, edge, partner)| (edge, partner))
        };
    // Pair the LOCAL identity with the SHARED identity of the same crossing.
    let mut partner_of: BTreeMap<usize, usize> = BTreeMap::new();
    for (index, row) in rows.iter().enumerate() {
        let count = leaves
            .get(row.leaf)
            .map(|leaf| leaf.boundary().vertices().len())
            .unwrap_or(0);
        let Some((id, point, face)) = synthetic(row.leaf, row) else {
            continue;
        };
        if !local_identity(id) {
            continue;
        }
        let end = authored_end(row.leaf, row);
        let mut best: Option<(usize, f64)> = None;
        for (other, candidate) in rows.iter().enumerate() {
            if other == index {
                continue;
            }
            let Some((candidate_id, candidate_point, candidate_face)) =
                synthetic(row.leaf, candidate)
            else {
                continue;
            };
            if !is_shared_identity(candidate_id) {
                continue;
            }
            if authored_end(row.leaf, candidate) != end {
                continue;
            }
            if (candidate_face as i64 - face as i64).abs() > 1 && candidate_face != face {
                continue;
            }
            let gap = model_distance(point, candidate_point);
            if best.is_none_or(|(_, best_gap)| gap < best_gap) {
                best = Some((other, gap));
            }
        }
        if let Some((other, _)) = best {
            partner_of.insert(index, other);
            partner_of.insert(other, index);
        }
        let _ = count;
    }
    let tau_in = truck_epistemics::Policy::default_construction().tau_in;
    let mut out = String::from(
        "cell,leaf,from_id,to_id,from_arm,to_arm,authored_edge,partner_face,model_gap,bin\n",
    );
    for (index, row) in rows.iter().enumerate() {
        let count = leaves
            .get(row.leaf)
            .map(|leaf| leaf.boundary().vertices().len())
            .unwrap_or(0);
        let from_arm = identity_arm(row.from_id, count);
        let to_arm = identity_arm(row.to_id, count);
        let (edge, partner) = nearest_authored_edge(row.leaf, row).unwrap_or(((0, 0), None));
        let edge_text = format!("{}:{}", edge.0, edge.1);
        let partner_text = partner.map(|face| face.to_string()).unwrap_or_default();
        let (gap, bin) = match partner_of.get(&index) {
            Some(&other) => {
                let candidate = &rows[other];
                let gap = match (synthetic(row.leaf, row), synthetic(row.leaf, candidate)) {
                    (Some((_, a, _)), Some((_, b, _))) => model_distance(a, b),
                    _ => f64::INFINITY,
                };
                let bin = if row.uses > 2
                    || candidate.uses > 2
                    || row.classification.starts_with("shared_edge_crossing")
                {
                    "DIFFERENT_PARTNER"
                } else if gap > tau_in {
                    "GAP_OVER_TAU"
                } else {
                    "LOCAL_ARM"
                };
                (gap, bin)
            }
            None => (f64::NAN, "SEED_MISSING_ON_ONE_SIDE"),
        };
        let gap_text = if gap.is_finite() {
            format!("{gap:.17e}")
        } else {
            String::new()
        };
        out.push_str(&format!(
            "{index},{},{},{},{from_arm},{to_arm},{edge_text},{partner_text},{gap_text},{bin}\n",
            row.leaf, row.from_id, row.to_id
        ));
        let _ = &authored;
    }
    out
}

#[derive(Clone)]
struct SpokeCrossing {
    leaf: usize,
    edge: (usize, usize),
    viewing_face: u32,
    partner_leaf: usize,
    partner_face: Option<u32>,
    parameter: f64,
    point: [f64; 3],
    id: u64,
    arm: &'static str,
    nearest_seed_gap: f64,
    same_edge_seed_gap: f64,
    edge_distance: f64,
}

fn collect_spoke_crossings(
    rows: &[UnpairedRow],
    leaves: &[LeafSolid],
    contacts: &Contacts,
    trace: Option<&TraceOutcome>,
) -> Vec<SpokeCrossing> {
    let mut points: BTreeMap<(usize, u64), ([f64; 3], u32)> = BTreeMap::new();
    for cell in contacts.cover().regular() {
        for (index, id) in cell.ids().iter().enumerate() {
            if let Some(vertex) = cell.vertices().get(index) {
                points
                    .entry((cell.leaf(), *id))
                    .or_insert((*vertex, cell.face()));
            }
        }
    }
    let authored: Vec<BTreeMap<(usize, usize), Vec<u32>>> =
        leaves.iter().map(authored_edges).collect();
    let seeds: &[EdgeFaceSeed] = trace.map(|trace| trace.seeds.as_slice()).unwrap_or(&[]);
    let mut crossings: Vec<SpokeCrossing> = Vec::new();
    for row in rows {
        let count = leaves
            .get(row.leaf)
            .map(|leaf| leaf.boundary().vertices().len())
            .unwrap_or(0);
        let synthetic = [row.from_id, row.to_id].into_iter().find_map(|id| {
            if (id as usize) >= count {
                points
                    .get(&(row.leaf, id))
                    .map(|(point, face)| (id, *point, *face))
            } else {
                None
            }
        });
        let Some((id, point, viewing_face)) = synthetic else {
            continue;
        };
        let Some(leaf) = leaves.get(row.leaf) else {
            continue;
        };
        let verts = leaf.boundary().vertices();
        let Some(map) = authored.get(row.leaf) else {
            continue;
        };
        let mut best: Option<(f64, (usize, usize), f64, Option<u32>)> = None;
        for (&(a, b), faces) in map {
            let (Some(pa), Some(pb)) = (verts.get(a), verts.get(b)) else {
                continue;
            };
            let ab = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]];
            let length = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
            let t = if length > 0.0 {
                (((point[0] - pa[0]) * ab[0]
                    + (point[1] - pa[1]) * ab[1]
                    + (point[2] - pa[2]) * ab[2])
                    / length)
                    .clamp(0.0, 1.0)
            } else {
                0.0
            };
            let closest = [pa[0] + ab[0] * t, pa[1] + ab[1] * t, pa[2] + ab[2] * t];
            let distance = model_distance(point, closest);
            let partner = {
                let mut unique = faces.clone();
                unique.sort_unstable();
                unique.dedup();
                unique.into_iter().find(|face| *face != viewing_face)
            };
            if best.as_ref().is_none_or(|(d, _, _, _)| distance < *d) {
                best = Some((distance, (a, b), t, partner));
            }
        }
        let Some((edge_distance, edge, parameter, partner)) = best else {
            continue;
        };
        let nearest_seed_gap = seeds
            .iter()
            .map(|seed| model_distance(seed.model, point))
            .fold(f64::INFINITY, f64::min);
        let same_edge_seed_gap = seeds
            .iter()
            .filter(|seed| {
                seed.id.edge_leaf == row.leaf && (seed.id.edge_lo, seed.id.edge_hi) == edge
            })
            .map(|seed| model_distance(seed.model, point))
            .fold(f64::INFINITY, f64::min);
        crossings.push(SpokeCrossing {
            leaf: row.leaf,
            edge,
            viewing_face,
            partner_leaf: row.leaf,
            partner_face: partner.or(row.partner_face),
            parameter,
            point,
            id,
            arm: identity_arm(id, count),
            nearest_seed_gap,
            same_edge_seed_gap,
            edge_distance,
        });
    }
    // One row per distinct crossing point seen from one face: several unpaired
    // 1-cells can name the same crossing.
    let mut seen: BTreeSet<(u32, u32, u64, [u64; 3])> = BTreeSet::new();
    let mut unique: Vec<SpokeCrossing> = Vec::new();
    for crossing in crossings {
        let key = (
            crossing.viewing_face,
            crossing.edge.0 as u32,
            crossing.id,
            crossing.point.map(f64::to_bits),
        );
        if seen.insert(key) {
            unique.push(crossing);
        }
    }
    unique
}

/// REWORK-2/3: the crossing points on the authored edges that carry the
/// unpaired 1-cells, as seen from each adjacent face. One row per crossing;
/// the group of rows for one authored edge carries the edge's bin.
fn pathfix_spoke_crossings_csv(
    rows: &[UnpairedRow],
    leaves: &[LeafSolid],
    contacts: &Contacts,
    trace: Option<&TraceOutcome>,
) -> String {
    let tau_in = truck_epistemics::Policy::default_construction().tau_in;
    let mut by_edge: BTreeMap<(usize, usize), Vec<SpokeCrossing>> = BTreeMap::new();
    for crossing in collect_spoke_crossings(rows, leaves, contacts, trace) {
        by_edge.entry(crossing.edge).or_default().push(crossing);
    }
    let mut out = String::from(
        "authored_edge,viewing_face,partner_leaf,partner_face,parameter,model_x,model_y,model_z,id,identity_arm,nearest_seed_gap,same_edge_seed_gap,seed_exists,edge_distance,local_bin,bin\n",
    );
    for ((a, b), list) in &by_edge {
        let faces: BTreeSet<u32> = list.iter().map(|crossing| crossing.viewing_face).collect();
        let partners: BTreeSet<u32> = list
            .iter()
            .filter_map(|crossing| crossing.partner_face)
            .collect();
        let matched_pairs = |left: &SpokeCrossing, list: &[SpokeCrossing]| {
            list.iter().any(|right| {
                right.viewing_face != left.viewing_face
                    && right.id != left.id
                    && model_distance(right.point, left.point) <= tau_in
            })
        };
        let all_matched = list.iter().all(|crossing| matched_pairs(crossing, list));
        let bin = if partners.len() > 1 {
            "PARTNER_CHANGE"
        } else if faces.len() < 2 || !all_matched && list.len() < 4 {
            "ONE_FACE_MISSING_A_CROSSING"
        } else if all_matched {
            "SAME_CROSSINGS_DIFFERENT_IDS"
        } else {
            "CROSSINGS_DISAGREE"
        };
        for crossing in list {
            let local_bin = if crossing.arm != "local_vertex_identity" {
                "not_local"
            } else if crossing.edge_distance > tau_in {
                "VERTEX_NOT_ON_EDGE"
            } else if crossing.same_edge_seed_gap > tau_in {
                "NO_ROOT"
            } else {
                "ROOT_FOUND"
            };
            out.push_str(&format!(
                "{a}:{b},{},{},{},{:.17e},{:.17e},{:.17e},{:.17e},{},{},{:.17e},{:.17e},{},{:.17e},{local_bin},{bin}\n",
                crossing.viewing_face,
                crossing.partner_leaf,
                crossing
                    .partner_face
                    .map(|face| face.to_string())
                    .unwrap_or_default(),
                crossing.parameter,
                crossing.point[0],
                crossing.point[1],
                crossing.point[2],
                crossing.id,
                crossing.arm,
                crossing.nearest_seed_gap,
                crossing.same_edge_seed_gap,
                crossing.nearest_seed_gap <= tau_in,
                crossing.edge_distance,
            ));
        }
    }
    out
}

// ---------------------------------------------------------------------------
// REWORK-5 item 3: the measured columns of local_crossings.csv.
// ---------------------------------------------------------------------------

/// The exact NURBS surface of one recorded rational net, mirrored from the
/// float cover's `net_surface` (the production conversion).
fn pathfix_net_surface(net: &RationalNet) -> Result<NurbsSurface<Vector4>, String> {
    let (degree_u, degree_v) = net.degrees();
    let knots_u = net.knots_u();
    let knots_v = net.knots_v();
    let control_u = knots_u
        .len()
        .checked_sub(degree_u + 1)
        .ok_or_else(|| "the u knot vector is shorter than its degree".to_string())?;
    let control_v = knots_v
        .len()
        .checked_sub(degree_v + 1)
        .ok_or_else(|| "the v knot vector is shorter than its degree".to_string())?;
    let points = net.points();
    let weights = net.weights();
    if points.len() != control_u * control_v || weights.len() != points.len() {
        return Err("the recorded control net does not match its knots".to_string());
    }
    let mut control: Vec<Vec<Vector4>> = Vec::with_capacity(control_u);
    for i in 0..control_u {
        let mut row = Vec::with_capacity(control_v);
        for j in 0..control_v {
            let index = i + control_u * j;
            let point = points[index];
            let weight = weights[index];
            if !weight.is_finite() || weight == 0.0 {
                return Err("the recorded net carries a non-finite or zero weight".to_string());
            }
            row.push(Vector4::new(
                point[0] * weight,
                point[1] * weight,
                point[2] * weight,
                weight,
            ));
        }
        control.push(row);
    }
    Ok(NurbsSurface::new(BSplineSurface::new(
        (
            KnotVec::from(knots_u.to_vec()),
            KnotVec::from(knots_v.to_vec()),
        ),
        control,
    )))
}

/// The exact face surface: the recorded net when present, else the bilinear
/// corner net of a straight-edge quad (the same rule the float cover uses).
fn pathfix_face_surface(leaf: &LeafSolid, face: u32) -> Option<NurbsSurface<Vector4>> {
    let record = leaf.boundary().faces().get(face as usize)?;
    if let Some(net) = record.net() {
        return pathfix_net_surface(net).ok();
    }
    let loop_ = record.loop_();
    if loop_.len() != 4 {
        return None;
    }
    let mut corners = Vec::with_capacity(4);
    for index in loop_ {
        corners.push(*leaf.boundary().vertices().get(*index)?);
    }
    let homogeneous = |point: [f64; 3]| Vector4::new(point[0], point[1], point[2], 1.0);
    let control = vec![
        vec![homogeneous(corners[0]), homogeneous(corners[3])],
        vec![homogeneous(corners[1]), homogeneous(corners[2])],
    ];
    Some(NurbsSurface::new(BSplineSurface::new(
        (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
        control,
    )))
}

/// The `(from, to)` uv segment of one authored edge on one of its incident
/// faces. `from`/`to` follow the face loop's direction.
fn pathfix_edge_uv(
    leaf: &LeafSolid,
    face: u32,
    edge: (usize, usize),
) -> Option<([f64; 2], [f64; 2])> {
    let record = leaf.boundary().faces().get(face as usize)?;
    let loop_ = record.loop_();
    let uvs = if let Some(net) = record.net() {
        net.loop_uv().to_vec()
    } else if loop_.len() == 4 {
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
    } else {
        return None;
    };
    if uvs.len() != loop_.len() {
        return None;
    }
    for index in 0..loop_.len() {
        let a = loop_[index];
        let b = loop_[(index + 1) % loop_.len()];
        let next = uvs[(index + 1) % uvs.len()];
        if (a, b) == edge {
            return Some((uvs[index], next));
        }
        if (b, a) == edge {
            return Some((next, uvs[index]));
        }
    }
    None
}

fn pathfix_bbox_near(point: [f64; 3], bbox: Box3, pad: f64) -> bool {
    (0..3).all(|axis| point[axis] >= bbox[0][axis] - pad && point[axis] <= bbox[1][axis] + pad)
}

#[derive(Clone)]
struct DirectRoot {
    tau: f64,
    gap: f64,
    model: [f64; 3],
    distance: f64,
    edge_face: u32,
    partner_leaf: usize,
    partner_face: u32,
}

/// Runs the same direct edge-face solve the trace uses (`float_trace::edge_face_roots`)
/// from one authored edge against every partner face whose box is within
/// `tau_in` of the point. The limit is infinite here so a candidate farther
/// than `tau_in` is measured, not silently withheld; acceptance is decided by
/// the recorded gap.
fn pathfix_direct_edge_roots(
    leaves: &[LeafSolid],
    leaf_index: usize,
    edge: (usize, usize),
    partner_leaves: &BTreeSet<usize>,
    near: [f64; 3],
    edge_faces: &[u32],
) -> (usize, Vec<DirectRoot>) {
    let tau_in = truck_epistemics::Policy::default_construction().tau_in;
    let Some(leaf) = leaves.get(leaf_index) else {
        return (0, Vec::new());
    };
    let mut tested = 0usize;
    let mut roots = Vec::new();
    for &edge_face in edge_faces {
        let Some((from, to)) = pathfix_edge_uv(leaf, edge_face, edge) else {
            continue;
        };
        let Some(edge_surface) = pathfix_face_surface(leaf, edge_face) else {
            continue;
        };
        for &partner_index in partner_leaves {
            if partner_index == leaf_index {
                continue;
            }
            let Some(partner) = leaves.get(partner_index) else {
                continue;
            };
            for (face_index, _) in partner.boundary().faces().iter().enumerate() {
                let partner_face = face_index as u32;
                let Some(bbox) = partner.boundary().face_bbox(face_index) else {
                    continue;
                };
                if !pathfix_bbox_near(near, bbox, tau_in) {
                    continue;
                }
                let Some(other_surface) = pathfix_face_surface(partner, partner_face) else {
                    continue;
                };
                let Some(polygon) = face_domain_polygon(partner, partner_face) else {
                    continue;
                };
                tested += 1;
                let inside = |uv: [f64; 2]| point_in_polygon(uv, &polygon);
                let project = |point: Point3| {
                    other_surface
                        .search_nearest_parameter(point, None, 20)
                        .map(|(u, v)| [u, v])
                };
                let found = edge_face_roots(
                    &edge_surface,
                    from,
                    to,
                    &other_surface,
                    inside,
                    project,
                    f64::INFINITY,
                );
                for (tau, _uv_other, model, gap) in found {
                    roots.push(DirectRoot {
                        tau,
                        gap,
                        model,
                        distance: model_distance(near, model),
                        edge_face,
                        partner_leaf: partner_index,
                        partner_face,
                    });
                }
            }
        }
    }
    (tested, roots)
}

#[derive(Clone)]
struct ArcHit {
    pair: ((usize, u32), (usize, u32)),
    start: String,
    stop: &'static str,
    endpoint: bool,
    distance: f64,
    tangent: [f64; 3],
}

fn pathfix_model_segment_distance(point: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let length_sq = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
    let t = if length_sq > 0.0 {
        (((point[0] - a[0]) * ab[0] + (point[1] - a[1]) * ab[1] + (point[2] - a[2]) * ab[2])
            / length_sq)
            .clamp(0.0, 1.0)
    } else {
        0.0
    };
    let closest = [a[0] + t * ab[0], a[1] + t * ab[1], a[2] + t * ab[2]];
    model_distance(point, closest)
}

fn pathfix_local_crossings_csv(
    rows: &[UnpairedRow],
    leaves: &[LeafSolid],
    contacts: &Contacts,
) -> String {
    let tau_in = truck_epistemics::Policy::default_construction().tau_in;
    let authored: Vec<BTreeMap<(usize, usize), Vec<u32>>> =
        leaves.iter().map(authored_edges).collect();
    // Only the faces that actually carry a crossing point are marked crossed:
    // the arrangement/trace then runs over those faces (plus their pair
    // partners), not over every crossed face of the row.
    let preliminary = collect_spoke_crossings(rows, leaves, contacts, None);
    let mut state: Vec<Vec<u8>> = leaves
        .iter()
        .map(|leaf| vec![0u8; leaf.boundary().faces().len()])
        .collect();
    for crossing in &preliminary {
        if let Some(leaf_state) = state.get_mut(crossing.leaf) {
            if let Some(slot) = leaf_state.get_mut(crossing.viewing_face as usize) {
                *slot = 1;
            }
        }
    }
    let trace = trace_operands(leaves, contacts.pairs(), &state);
    let crossings = collect_spoke_crossings(rows, leaves, contacts, Some(&trace));
    let header = [
        "model_x",
        "model_y",
        "model_z",
        "nearest_authored_edge",
        "edge_distance",
        "created_by",
        "arc_faces",
        "arc_start_stop",
        "search_tested",
        "candidate",
        "reject_test",
        "root_gap",
        "root_edge_parameter",
        "root_distance",
        "viewing_face",
        "partner_face",
        "identity_arm",
        "nearest_seed_gap",
        "same_edge_seed_gap",
        "bin",
        "arc_angle_deg",
        "hub_distance",
        "spoke_hub",
        "leaf",
        "valence_lo",
        "valence_hi",
        "edge_face_sizes",
        "viewing_face_size",
    ];
    let valence: Vec<BTreeMap<usize, usize>> = authored
        .iter()
        .map(|map| {
            let mut count: BTreeMap<usize, usize> = BTreeMap::new();
            for &(a, b) in map.keys() {
                *count.entry(a).or_default() += 1;
                *count.entry(b).or_default() += 1;
            }
            count
        })
        .collect();
    let all_arms = std::env::var("PATHFIX_ROW").is_ok();
    let mut records: Vec<Vec<String>> = Vec::new();
    eprintln!(
        "PATHFIX-1 local-crossings arcs={} crossings={}",
        trace.arcs.len(),
        crossings.len()
    );
    for crossing in crossings
        .iter()
        .filter(|crossing| all_arms || crossing.arm == "local_vertex_identity")
    {
        let Some(leaf) = leaves.get(crossing.leaf) else {
            continue;
        };
        let incident_faces = authored
            .get(crossing.leaf)
            .and_then(|map| map.get(&crossing.edge))
            .cloned()
            .unwrap_or_default();
        let mut key_faces: BTreeSet<(usize, u32)> = BTreeSet::new();
        key_faces.insert((crossing.leaf, crossing.viewing_face));
        for &face in &incident_faces {
            key_faces.insert((crossing.leaf, face));
        }
        let mut partner_leaves: BTreeSet<usize> = BTreeSet::new();
        for pair in contacts.pairs() {
            let left = (pair.left().leaf(), pair.left().face());
            let right = (pair.right().leaf(), pair.right().face());
            if key_faces.contains(&left) {
                partner_leaves.insert(right.0);
            }
            if key_faces.contains(&right) {
                partner_leaves.insert(left.0);
            }
        }
        let (tested, roots) = pathfix_direct_edge_roots(
            leaves,
            crossing.leaf,
            crossing.edge,
            &partner_leaves,
            crossing.point,
            &incident_faces,
        );
        let accepted: Vec<&DirectRoot> = roots.iter().filter(|root| root.gap <= tau_in).collect();
        let nearest = roots
            .iter()
            .min_by(|left, right| left.distance.total_cmp(&right.distance));
        let nearest_accepted = accepted
            .iter()
            .copied()
            .min_by(|left, right| left.distance.total_cmp(&right.distance));
        let candidate = format!(
            "{} root(s) within tau_in; {} candidate(s) over {} edge-face pair(s)",
            accepted.len(),
            roots.len(),
            tested
        );
        let reject_test = match nearest_accepted {
            Some(root) => format!(
                "accepted within tau_in by edge_face_roots (gap {:.6e}, edge face {} -> {}:{})",
                root.gap, root.edge_face, root.partner_leaf, root.partner_face
            ),
            None => match nearest {
                Some(root) => format!(
                    "no edge-face root within tau_in; nearest candidate gap {:.6e} at distance {:.6e} (edge face {} -> {}:{})",
                    root.gap, root.distance, root.edge_face, root.partner_leaf, root.partner_face
                ),
                None if tested > 0 => {
                    format!("no root produced by the direct solve over {tested} edge-face pair(s)")
                }
                None => "no partner face box within tau_in".to_string(),
            },
        };
        let chosen = nearest_accepted.or(nearest);
        let (root_gap, root_parameter, root_distance) = match chosen {
            Some(root) => (
                format!("{:.17e}", root.gap),
                format!("{:.17e}", root.tau),
                format!("{:.17e}", root.distance),
            ),
            None => ("none".to_string(), "none".to_string(), "none".to_string()),
        };
        let local_bin = if crossing.edge_distance > tau_in {
            "VERTEX_NOT_ON_EDGE"
        } else if nearest_accepted.is_some_and(|root| root.distance <= tau_in) {
            "ROOT_MISSED_BY_SEARCH"
        } else {
            "NO_ROOT"
        };
        let key = (crossing.leaf, crossing.viewing_face);
        let surface = pathfix_face_surface(leaf, crossing.viewing_face);
        let mut hits: Vec<ArcHit> = Vec::new();
        if let Some(surface) = surface.as_ref() {
            for arc in &trace.arcs {
                let polyline = if arc.pair.0 == key {
                    &arc.left_points
                } else if arc.pair.1 == key {
                    &arc.right_points
                } else {
                    continue;
                };
                if polyline.len() < 2 {
                    continue;
                }
                let model_points: Vec<[f64; 3]> = polyline
                    .iter()
                    .map(|uv| {
                        let point = surface.subs(uv[0], uv[1]);
                        [point.x, point.y, point.z]
                    })
                    .collect();
                let mut best = (f64::INFINITY, 0usize);
                for index in 0..model_points.len() - 1 {
                    let distance = pathfix_model_segment_distance(
                        crossing.point,
                        model_points[index],
                        model_points[index + 1],
                    );
                    if distance < best.0 {
                        best = (distance, index);
                    }
                }
                if best.0 > tau_in {
                    // H-3: model association slack of the measurement
                    continue;
                }
                let end_distance = model_distance(crossing.point, model_points[0]).min(
                    model_distance(crossing.point, model_points[model_points.len() - 1]),
                );
                let (a, b) = (model_points[best.1], model_points[best.1 + 1]);
                let start = arc
                    .start
                    .map(|seed| {
                        format!(
                            "seed:{}:{}:{}:{}:{}:{}",
                            seed.edge_leaf,
                            seed.edge_lo,
                            seed.edge_hi,
                            seed.other_leaf,
                            seed.other_face,
                            seed.root
                        )
                    })
                    .unwrap_or_else(|| {
                        if arc.closed {
                            "closed".to_string()
                        } else {
                            "interior".to_string()
                        }
                    });
                hits.push(ArcHit {
                    pair: (arc.pair.0, arc.pair.1),
                    start,
                    stop: arc.stop,
                    endpoint: end_distance <= tau_in, // H-3: model association slack
                    distance: best.0,
                    tangent: [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
                });
            }
        }
        let endpoint_hits = hits.iter().filter(|hit| hit.endpoint).count();
        let interior_hits = hits.len().saturating_sub(endpoint_hits);
        let point_uv = surface.as_ref().and_then(|surface| {
            surface
                .search_nearest_parameter(
                    Point3::new(crossing.point[0], crossing.point[1], crossing.point[2]),
                    None,
                    20,
                )
                .map(|(u, v)| [u, v])
        });
        let on_boundary = point_uv.is_some_and(|uv| {
            let tol = 1.0e-9; // H-3: unit-square boundary slack of the measurement
            uv[0].min(1.0 - uv[0]).min(uv[1]).min(1.0 - uv[1]).abs() <= tol
        });
        let created_by = if endpoint_hits > 0 {
            if hits.len() > 1 {
                "arc-end(shared)"
            } else {
                "arc-end"
            }
        } else if interior_hits >= 2 {
            "arc-arc-crossing"
        } else if interior_hits == 1 {
            if on_boundary {
                "arc-clipped-boundary"
            } else {
                "arc-interior-pass"
            }
        } else {
            "arrangement-vertex-no-arc"
        };
        let mut arc_faces: BTreeSet<String> = BTreeSet::new();
        let mut arc_labels: Vec<String> = Vec::new();
        for hit in &hits {
            arc_faces.insert(format!(
                "{}:{}-{}:{}",
                hit.pair.0.0, hit.pair.0.1, hit.pair.1.0, hit.pair.1.1
            ));
            arc_labels.push(format!(
                "{}->{}|start={}|stop={}|{}",
                format!("{}:{}", hit.pair.0.0, hit.pair.0.1),
                format!("{}:{}", hit.pair.1.0, hit.pair.1.1),
                hit.start,
                hit.stop,
                if hit.endpoint { "end" } else { "interior" }
            ));
        }
        let arc_faces_text = if arc_faces.is_empty() {
            "none_found".to_string()
        } else {
            arc_faces.into_iter().collect::<Vec<_>>().join(";")
        };
        let arc_start_stop = if arc_labels.is_empty() {
            "none_found".to_string()
        } else {
            arc_labels.join(";")
        };
        let hub = if crossing.edge.0 == 27 || crossing.edge.1 == 27 {
            Some(27usize)
        } else if crossing.edge.0 == 1203 || crossing.edge.1 == 1203 {
            Some(1203usize)
        } else {
            Some(crossing.edge.1)
        };
        let (spoke_hub, hub_distance) =
            match hub.and_then(|vertex| leaf.boundary().vertices().get(vertex).copied()) {
                Some(point) => (
                    format!("{}", hub.unwrap_or(crossing.edge.1)),
                    format!("{:.17e}", model_distance(crossing.point, point)),
                ),
                None => ("none".to_string(), "none".to_string()),
            };
        let spoke = leaf
            .boundary()
            .vertices()
            .get(crossing.edge.0)
            .zip(leaf.boundary().vertices().get(crossing.edge.1))
            .map(|(a, b)| [b[0] - a[0], b[1] - a[1], b[2] - a[2]]);
        let arc_angle = match (hits.first(), spoke) {
            (Some(hit), Some(spoke)) => {
                let dot = hit.tangent[0] * spoke[0]
                    + hit.tangent[1] * spoke[1]
                    + hit.tangent[2] * spoke[2];
                let magnitude =
                    (hit.tangent[0].powi(2) + hit.tangent[1].powi(2) + hit.tangent[2].powi(2))
                        .sqrt()
                        * (spoke[0].powi(2) + spoke[1].powi(2) + spoke[2].powi(2)).sqrt();
                if magnitude > 0.0 {
                    format!(
                        "{:.9e}",
                        (dot / magnitude).abs().min(1.0).acos().to_degrees()
                    )
                } else {
                    "n/a".to_string()
                }
            }
            _ => "n/a".to_string(),
        };
        let a = crossing.edge.0;
        let b = crossing.edge.1;
        let partner_face_text = crossing
            .partner_face
            .map(|face| face.to_string())
            .unwrap_or_default();
        records.push(vec![
            format!("{:.17e}", crossing.point[0]),
            format!("{:.17e}", crossing.point[1]),
            format!("{:.17e}", crossing.point[2]),
            format!("{a}:{b}"),
            format!("{:.17e}", crossing.edge_distance),
            created_by.to_string(),
            arc_faces_text,
            arc_start_stop,
            format!(
                "yes: direct edge-face solve on authored edge {a}:{b} against {} partner leaf(s), {} edge-face pair(s) box-near the point",
                partner_leaves.len(),
                tested
            ),
            candidate,
            reject_test,
            root_gap,
            root_parameter,
            root_distance,
            crossing.viewing_face.to_string(),
            partner_face_text,
            crossing.arm.to_string(),
            format!("{:.17e}", crossing.nearest_seed_gap),
            format!("{:.17e}", crossing.same_edge_seed_gap),
            local_bin.to_string(),
            arc_angle,
            hub_distance,
            spoke_hub,
            crossing.leaf.to_string(),
            valence
                .get(crossing.leaf)
                .and_then(|map| map.get(&a))
                .copied()
                .unwrap_or(0)
                .to_string(),
            valence
                .get(crossing.leaf)
                .and_then(|map| map.get(&b))
                .copied()
                .unwrap_or(0)
                .to_string(),
            incident_faces
                .iter()
                .filter_map(|face| leaf.boundary().faces().get(*face as usize))
                .map(|face| face.loop_().len().to_string())
                .collect::<Vec<_>>()
                .join(";"),
            leaf.boundary()
                .faces()
                .get(crossing.viewing_face as usize)
                .map(|face| face.loop_().len().to_string())
                .unwrap_or_default(),
        ]);
    }
    csv(&header, &records)
}

fn bool_label(value: Option<bool>) -> String {
    match value {
        Some(true) => "true".to_string(),
        Some(false) => "false".to_string(),
        None => "none".to_string(),
    }
}

fn label_consistent(labels: &[Vec<Option<bool>>], left: usize, right: usize, bit: usize) -> String {
    let left = labels
        .get(left)
        .and_then(|row| row.get(bit))
        .copied()
        .flatten();
    let right = labels
        .get(right)
        .and_then(|row| row.get(bit))
        .copied()
        .flatten();
    match (left, right) {
        (Some(a), Some(b)) if a == b => "consistent".to_string(),
        (Some(_), Some(_)) => "conflict".to_string(),
        _ => "unlabelled".to_string(),
    }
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
    left_root: usize,
    right_root: usize,
    seeds: usize,
    components: usize,
    face_a_arc_count: usize,
    face_b_arc_count: usize,
    face_a_arcs: String,
    face_b_arcs: String,
    alternate_outcome: String,
    seed_rerun: String,
    cause: String,
    cause_proof: String,
}

fn cycle_rows(row: &str, run: &MemberRun) -> Vec<CycleRow> {
    let Some(census) = &run.conflict else {
        return Vec::new();
    };
    let Some(site) = &census.conflict else {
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
    let face_a_arcs = face_arcs(run.trace.as_ref(), site.left_leaf, site.left_face);
    let face_b_arcs = face_arcs(run.trace.as_ref(), site.right_leaf, site.right_face);
    let alternate_outcome = format!(
        "exclude_cell_rerun:{}(left={},right={})",
        label_consistent(&census.alternate_labels, site.left, site.right, bit),
        bool_label(
            census
                .alternate_labels
                .get(site.left)
                .and_then(|row| row.get(bit))
                .copied()
                .flatten()
        ),
        bool_label(
            census
                .alternate_labels
                .get(site.right)
                .and_then(|row| row.get(bit))
                .copied()
                .flatten()
        )
    );
    let (cause, cause_proof) = if site.left_root == site.right_root {
        (
            "graph_internal".to_string(),
            format!(
                "both conflicting paths descend from root seed fragment {}",
                site.left_root
            ),
        )
    } else {
        (
            "seed_explained".to_string(),
            format!(
                "the conflicting paths descend from distinct roots {} and {}",
                site.left_root, site.right_root
            ),
        )
    };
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
        left_root: site.left_root,
        right_root: site.right_root,
        seeds: census.seeds,
        components: census.components,
        face_a_arc_count: face_a_arcs.len(),
        face_b_arc_count: face_b_arcs.len(),
        face_a_arcs: arc_text(face_a_arcs),
        face_b_arcs: arc_text(face_b_arcs),
        alternate_outcome,
        seed_rerun: "not_carried:no_public_seed_override".to_string(),
        cause,
        cause_proof,
    }]
}

// ---------------------------------------------------------------------------
// Measurement driver.
// ---------------------------------------------------------------------------

struct RowMeasurement {
    name: String,
    stage: String,
    leaves: usize,
    faces_per_leaf: Vec<usize>,
    trace_measured: bool,
    excluded_count: usize,
    singular_count: usize,
    graded_count: usize,
    cells: Vec<CellRow>,
    face_pairs: Vec<FacePairRow>,
    unpaired: Vec<UnpairedRow>,
    cycles: Vec<CycleRow>,
}

fn selected_population() -> Vec<RowSpec> {
    let all = population();
    let Ok(only) = std::env::var("FLOW1_ONLY") else {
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

fn measure() -> Result<Vec<RowMeasurement>, String> {
    measure_specs(selected_population())
}

fn measure_specs(specs: Vec<RowSpec>) -> Result<Vec<RowMeasurement>, String> {
    let mut measurements = Vec::new();
    for spec in specs {
        eprintln!("FLOW-1 begin {}", spec.name);
        progress_log(&format!("row {} begin", spec.name));
        let csg = match csg::normalize_tree(&spec.tree) {
            Ok(csg) => csg,
            Err(not_built) => {
                eprintln!(
                    "FLOW-1 {} stage=R0-normalize refused={}",
                    spec.name,
                    not_built.link()
                );
                measurements.push(empty_row(spec.name, "R0-normalize"));
                continue;
            }
        };
        let run = match run_csg(&csg, spec.name.contains("loft_cut_pair")) {
            Ok(run) => run,
            Err(detail) => {
                eprintln!("FLOW-1 {} stage=R1-leaf detail={detail}", spec.name);
                measurements.push(empty_row(spec.name, "R1-leaf"));
                continue;
            }
        };
        let row = measure_run(spec.name, &run);
        eprintln!(
            "FLOW-1 {} stage={} excluded={} singular={} graded={} cells={} face_pairs={} unpaired={} cycles={} trace={}",
            spec.name,
            row.stage,
            row.excluded_count,
            row.singular_count,
            row.graded_count,
            row.cells.len(),
            row.face_pairs.len(),
            row.unpaired.len(),
            row.cycles.len(),
            row.trace_measured
        );
        progress_log(&format!("row {} done", spec.name));
        measurements.push(row);
    }
    Ok(measurements)
}

fn empty_row(name: &str, stage: &str) -> RowMeasurement {
    RowMeasurement {
        name: name.to_string(),
        stage: stage.to_string(),
        leaves: 0,
        faces_per_leaf: Vec::new(),
        trace_measured: false,
        excluded_count: 0,
        singular_count: 0,
        graded_count: 0,
        cells: Vec::new(),
        face_pairs: Vec::new(),
        unpaired: Vec::new(),
        cycles: Vec::new(),
    }
}

fn measure_run(name: &str, run: &MemberRun) -> RowMeasurement {
    let faces_per_leaf: Vec<usize> = run
        .leaves
        .iter()
        .map(|leaf| leaf.boundary().faces().len())
        .collect();
    let Some(contacts) = &run.contacts else {
        return empty_row(name, run.stage);
    };
    let trace = run.trace.as_ref();
    let index = pair_index(contacts);
    let boxes: Vec<Vec<Option<Box3>>> = run
        .leaves
        .iter()
        .map(|leaf| {
            (0..leaf.boundary().faces().len())
                .map(|face| bbox_of(leaf, face as u32))
                .collect()
        })
        .collect();

    let coarse = name.contains("loft_cut_pair");
    let mut cells = Vec::new();
    let mut pair_rows = Vec::new();
    let mut excluded_count = 0usize;
    let mut singular_count = 0usize;
    let mut graded_count = 0usize;

    for cell in contacts.cover().excluded() {
        excluded_count += 1;
        let grade = grade_str(cell.grade());
        if grade != "none" {
            graded_count += 1;
        }
        let mut verdict = FaceVerdict::new();
        if !coarse {
            let (rows, measured) = face_pair_rows(
                name,
                &run.leaves,
                contacts,
                &index,
                &boxes,
                cell.leaf(),
                cell.face(),
            );
            pair_rows.extend(rows);
            verdict = measured;
        } else {
            verdict.verdict = "unknown:coarse_loft_row".to_string();
        }
        let arcs = face_arcs(trace, cell.leaf(), cell.face());
        let arc_count = arcs.len();
        let has_arc = !arcs.is_empty();
        let arc_measured = !coarse && run.trace_faces.contains(&(cell.leaf(), cell.face()));
        let (disposition, note) = disposition_for(&grade, &verdict, has_arc);
        cells.push(CellRow {
            kind: "excluded".to_string(),
            row: name.to_string(),
            leaf: cell.leaf(),
            face: cell.face(),
            grade,
            witness_stage: cell.witness().stage().to_string(),
            witness_detail: cell.witness().detail().to_string(),
            parsed_class: exclusion_class(cell.witness().detail()).to_string(),
            cell_domain: "not_carried".to_string(),
            arc_count,
            arc_measured,
            residuals: residual_text(trace, cell.leaf(), cell.face()),
            has_arc,
            arc_touches_cell: "unknown_no_cell_domain".to_string(),
            face_verdict: verdict.verdict.clone(),
            certified: verdict.certified,
            unresolved: verdict.unresolved,
            refused: verdict.refused,
            absent_disjoint: verdict.absent_disjoint,
            absent_touch: verdict.absent_touch,
            not_computable: verdict.not_computable,
            verified_disposition: disposition,
            proof_note: note,
        });
    }
    for cell in contacts.cover().singular() {
        singular_count += 1;
        let mut verdict = FaceVerdict::new();
        if !coarse {
            let (rows, measured) = face_pair_rows(
                name,
                &run.leaves,
                contacts,
                &index,
                &boxes,
                cell.leaf(),
                cell.face(),
            );
            pair_rows.extend(rows);
            verdict = measured;
        } else {
            verdict.verdict = "unknown:coarse_loft_row".to_string();
        }
        let arcs = face_arcs(trace, cell.leaf(), cell.face());
        let arc_count = arcs.len();
        let has_arc = !arcs.is_empty();
        let arc_measured = !coarse && run.trace_faces.contains(&(cell.leaf(), cell.face()));
        let (disposition, note) = disposition_for("none", &verdict, has_arc);
        cells.push(CellRow {
            kind: "singular".to_string(),
            row: name.to_string(),
            leaf: cell.leaf(),
            face: cell.face(),
            grade: "none".to_string(),
            witness_stage: cell.witness().stage().to_string(),
            witness_detail: cell.witness().detail().to_string(),
            parsed_class: "singular".to_string(),
            cell_domain: "not_carried".to_string(),
            arc_count,
            arc_measured,
            residuals: residual_text(trace, cell.leaf(), cell.face()),
            has_arc,
            arc_touches_cell: "unknown_no_cell_domain".to_string(),
            face_verdict: verdict.verdict.clone(),
            certified: verdict.certified,
            unresolved: verdict.unresolved,
            refused: verdict.refused,
            absent_disjoint: verdict.absent_disjoint,
            absent_touch: verdict.absent_touch,
            not_computable: verdict.not_computable,
            verified_disposition: disposition,
            proof_note: note,
        });
    }

    let mut unpaired = Vec::new();
    if run
        .detail
        .as_deref()
        .is_some_and(|detail| detail.contains("unpaired_cells"))
        && !coarse
    {
        unpaired = unpaired_rows(name, &run.leaves, contacts, trace);
    }
    for entry in &unpaired {
        let arcs = face_arcs(trace, entry.leaf, entry.face_a);
        let arc_count = arcs.len();
        let has_arc = !arcs.is_empty();
        cells.push(CellRow {
            kind: "unpaired_cell".to_string(),
            row: name.to_string(),
            leaf: entry.leaf,
            face: entry.face_a,
            grade: "none".to_string(),
            witness_stage: String::new(),
            witness_detail: format!(
                "1-cell {}-{} uses={}",
                entry.from_id, entry.to_id, entry.uses
            ),
            parsed_class: "unpaired_1cell".to_string(),
            cell_domain: "not_carried".to_string(),
            arc_count,
            arc_measured: run.trace_faces.contains(&(entry.leaf, entry.face_a)),
            residuals: residual_text(trace, entry.leaf, entry.face_a),
            has_arc,
            arc_touches_cell: "unknown_no_cell_domain".to_string(),
            face_verdict: "not_a_face_cover_cell".to_string(),
            certified: 0,
            unresolved: 0,
            refused: 0,
            absent_disjoint: 0,
            absent_touch: 0,
            not_computable: 0,
            verified_disposition: entry.verified_disposition.clone(),
            proof_note: entry.classification.clone(),
        });
    }

    let cycles = if coarse {
        Vec::new()
    } else {
        cycle_rows(name, run)
    };

    RowMeasurement {
        name: name.to_string(),
        stage: run.stage.to_string(),
        leaves: run.leaves.len(),
        faces_per_leaf,
        trace_measured: !coarse && run.trace.is_some(),
        excluded_count,
        singular_count,
        graded_count,
        cells,
        face_pairs: pair_rows,
        unpaired,
        cycles,
    }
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

fn csv_row(row: &[String]) -> String {
    let mut out = row
        .iter()
        .map(|field| csv_field(field))
        .collect::<Vec<_>>()
        .join(",");
    out.push('\n');
    out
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
        out.push_str(&csv_row(row));
    }
    out
}

fn output_dir() -> PathBuf {
    if let Ok(path) = std::env::var("FLOW1_OUT") {
        return PathBuf::from(path);
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("loop")
        .join("geomap")
        .join("flow1")
}

fn cells_csv(rows: &[RowMeasurement]) -> String {
    let mut cells: Vec<&CellRow> = rows.iter().flat_map(|row| &row.cells).collect();
    cells.sort_by(|a, b| {
        (a.row.as_str(), a.kind.as_str(), a.leaf, a.face).cmp(&(
            b.row.as_str(),
            b.kind.as_str(),
            b.leaf,
            b.face,
        ))
    });
    let out: Vec<Vec<String>> = cells
        .iter()
        .map(|row| {
            vec![
                row.row.clone(),
                row.kind.clone(),
                row.leaf.to_string(),
                row.face.to_string(),
                row.grade.clone(),
                row.witness_stage.clone(),
                row.witness_detail.clone(),
                row.parsed_class.clone(),
                row.cell_domain.clone(),
                row.arc_count.to_string(),
                row.arc_measured.to_string(),
                row.residuals.clone(),
                row.has_arc.to_string(),
                row.arc_touches_cell.clone(),
                row.face_verdict.clone(),
                row.certified.to_string(),
                row.unresolved.to_string(),
                row.refused.to_string(),
                row.absent_disjoint.to_string(),
                row.absent_touch.to_string(),
                row.not_computable.to_string(),
                row.verified_disposition.clone(),
                row.proof_note.clone(),
            ]
        })
        .collect();
    csv(
        &[
            "row",
            "kind",
            "leaf",
            "face",
            "grade",
            "witness_stage",
            "witness_detail",
            "parsed_class",
            "cell_domain",
            "arc_count",
            "arc_measured",
            "per_face_residuals",
            "has_arc",
            "arc_touches_cell",
            "face_verdict",
            "pair_certified",
            "pair_unresolved",
            "pair_refused",
            "pair_absent_disjoint",
            "pair_absent_touch",
            "pair_not_computable",
            "verified_disposition",
            "proof_note",
        ],
        &out,
    )
}

fn faces_csv(rows: &[RowMeasurement]) -> String {
    let mut pairs: Vec<&FacePairRow> = rows.iter().flat_map(|row| &row.face_pairs).collect();
    pairs.sort_by(|a, b| {
        (
            a.row.as_str(),
            a.cell_leaf,
            a.cell_face,
            a.other_leaf,
            a.other_face,
        )
            .cmp(&(
                b.row.as_str(),
                b.cell_leaf,
                b.cell_face,
                b.other_leaf,
                b.other_face,
            ))
    });
    let out: Vec<Vec<String>> = pairs
        .iter()
        .map(|row| {
            vec![
                row.row.clone(),
                row.cell_leaf.to_string(),
                row.cell_face.to_string(),
                row.other_leaf.to_string(),
                row.other_face.to_string(),
                row.in_contacts.to_string(),
                row.pair_outcome.clone(),
                row.witness_stage.clone(),
                row.witness_detail.clone(),
                row.enclosure_left.clone(),
                row.enclosure_right.clone(),
                row.enclosure_disjoint.clone(),
                row.proof.clone(),
            ]
        })
        .collect();
    csv(
        &[
            "row",
            "cell_leaf",
            "cell_face",
            "other_leaf",
            "other_face",
            "in_contacts",
            "pair_outcome",
            "witness_stage",
            "witness_detail",
            "enclosure_left",
            "enclosure_right",
            "enclosure_disjoint",
            "proof",
        ],
        &out,
    )
}

fn unpaired_csv(rows: &[RowMeasurement]) -> String {
    let mut unpaired: Vec<&UnpairedRow> = rows.iter().flat_map(|row| &row.unpaired).collect();
    unpaired.sort_by(|a, b| {
        (a.row.as_str(), a.leaf, a.from_id, a.to_id).cmp(&(
            b.row.as_str(),
            b.leaf,
            b.from_id,
            b.to_id,
        ))
    });
    let out: Vec<Vec<String>> = unpaired
        .iter()
        .map(|row| {
            vec![
                row.row.clone(),
                row.leaf.to_string(),
                row.from_id.to_string(),
                row.to_id.to_string(),
                row.uses.to_string(),
                row.fragment_a
                    .map(|value| value.to_string())
                    .unwrap_or_default(),
                row.face_a.to_string(),
                row.fragment_b
                    .map(|value| value.to_string())
                    .unwrap_or_default(),
                row.face_b.to_string(),
                row.partner_face
                    .map(|value| value.to_string())
                    .unwrap_or_default(),
                row.on_shared_authored_edge.to_string(),
                row.partner_has_crossing.to_string(),
                row.crossing_distance_uv
                    .map(|value| format!("{value:.9e}"))
                    .unwrap_or_default(),
                row.classification.clone(),
                row.verified_disposition.clone(),
            ]
        })
        .collect();
    csv(
        &[
            "row",
            "leaf",
            "from_id",
            "to_id",
            "uses",
            "fragment_a",
            "face_a",
            "fragment_b",
            "face_b",
            "partner_face",
            "on_shared_authored_edge",
            "partner_has_crossing",
            "crossing_distance_uv",
            "classification",
            "verified_disposition",
        ],
        &out,
    )
}

fn cycles_csv(rows: &[RowMeasurement]) -> String {
    let mut cycles: Vec<&CycleRow> = rows.iter().flat_map(|row| &row.cycles).collect();
    cycles.sort_by(|a, b| {
        (a.row.as_str(), a.fragment_a, a.fragment_b).cmp(&(
            b.row.as_str(),
            b.fragment_a,
            b.fragment_b,
        ))
    });
    let out: Vec<Vec<String>> = cycles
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
                row.left_root.to_string(),
                row.right_root.to_string(),
                row.seeds.to_string(),
                row.components.to_string(),
                row.face_a_arc_count.to_string(),
                row.face_b_arc_count.to_string(),
                row.face_a_arcs.clone(),
                row.face_b_arcs.clone(),
                row.alternate_outcome.clone(),
                row.seed_rerun.clone(),
                row.cause.clone(),
                row.cause_proof.clone(),
            ]
        })
        .collect();
    csv(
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
            "left_root",
            "right_root",
            "seeds",
            "components",
            "face_a_arc_count",
            "face_b_arc_count",
            "face_a_arcs",
            "face_b_arcs",
            "alternate_outcome",
            "seed_rerun",
            "cause",
            "cause_proof",
        ],
        &out,
    )
}

fn provenance_csv() -> String {
    let rows = vec![
        vec![
            "R2-pair-outcome".to_string(),
            "vendor/truck/truck-shapeops/src/boolean/contact.rs:nary_contact -> pair_outcome".to_string(),
            "LeafSolid faces + LeafBoundary::face_bbox (inclusive AABB)".to_string(),
            "Contacts::pairs(): Vec<FacePairContact>{FaceRef, PairOutcome::{Certified,Unresolved,Refused}}".to_string(),
            "none for the pairs themselves; absence from Contacts is a broadphase (box-disjoint) fact and is NOT a no-contact proof (the enclosure test is)".to_string(),
            "vendor/truck/truck-shapeops/src/boolean/nary.rs:Contacts::pairs; R3/R4 read Contacts::cover, measurement reads pairs".to_string(),
        ],
        vec![
            "R2-cover-excluded".to_string(),
            "vendor/truck/truck-shapeops/src/boolean/contact.rs:certify_cell / cell_trace_deferred / cell_coincident / cell_disconnected; nary.rs:ExcludedLeaf".to_string(),
            "(leaf, face) cell + TraceFailure{stage, detail}".to_string(),
            "ExcludedLeaf {leaf, face, witness: TraceFailure, grade: Option<P2Grade>}".to_string(),
            "cell/domain key (no sub-face domain box or cell seed); typed failure kind; producing pair ids. The witness is only prose.".to_string(),
            "vendor/truck/truck-shapeops/src/boolean/nsplit.rs:ExclusionClass::of_excluded; nsplit.rs:witness_rows".to_string(),
        ],
        vec![
            "R3-exclusion-parse".to_string(),
            "vendor/truck/truck-shapeops/src/boolean/nsplit.rs:ExclusionClass::of_excluded".to_string(),
            "TraceFailure::detail(): String (prose)".to_string(),
            "ExclusionClass::{TraceCrossed,Singular,Coincident,Disconnected,CarrierRefused}".to_string(),
            "unambiguous typed kind (the parse is substring matching on prose; a detail containing several labels picks the first branch); cell domain; pair ids".to_string(),
            "vendor/truck/truck-shapeops/src/boolean/nsplit.rs:witness_rows -> incomplete_cover".to_string(),
        ],
        vec![
            "R3-refusal-fragments".to_string(),
            "vendor/truck/truck-shapeops/src/boolean/nsplit.rs:nary_split / check_r3_identities / incomplete_cover / r3_contract_cause".to_string(),
            "IntersectionCover (excluded/singular/regular) + LeafSolid".to_string(),
            "Result<Fragments, Cause>: Fragments::with_cover; Cause::Local{Evidence{predicate, causes}, leaves:[(NodeId, Option<AuthoredFaceId>)]}".to_string(),
            "structured per-cell rows (the refusal cause rows are formatted prose strings); the cell/domain key and the typed failure kind are not carried into the carrier".to_string(),
            "truck123d/src/realize/mod.rs:realize_csg_uncached stage(Stage::R3,...)".to_string(),
        ],
        vec![
            "R3-graded-vs-refused".to_string(),
            "vendor/truck/truck-shapeops/src/boolean/nsplit.rs:nary_split (grade() read)".to_string(),
            "ExcludedLeaf::grade(): Option<P2Grade>".to_string(),
            "Fragment::certified / Fragment::graded (consumed fragments)".to_string(),
            "an ungraded exclusion is refused; the refusal names only the ungraded remainder (witness_rows skips graded cells). The grade's provenance (band producer, measure) does not cross into the refusal.".to_string(),
            "vendor/truck/truck-shapeops/src/boolean/nsplit.rs:witness_rows".to_string(),
        ],
        vec![
            "R4-signature-cycle".to_string(),
            "vendor/truck/truck-shapeops/src/boolean/nclassify.rs:nary_classify / nary_conflict_census".to_string(),
            "Fragments (fragment order, geometry edges/ids) + LeafSolid".to_string(),
            "Signatures (side signatures); ConflictCensus{ConflictSite{left,right,cells,bit labels,left_root,right_root,paths}, labels, alternate_labels}".to_string(),
            "the seed rule and its enclosure origin (which seed, which disjoint-enclosure answer); the witness kind; the pair/arc provenance of the conflicting 1-cell. The conflict site carries ids and labels only.".to_string(),
            "truck123d/src/realize/mod.rs:realize_csg_uncached stage(Stage::R4,...); measurement reads ConflictCensus".to_string(),
        ],
    ];
    csv(
        &[
            "fact",
            "producer_site",
            "input_type",
            "output_type",
            "lost",
            "consumer_site",
        ],
        &rows,
    )
}

fn disposition_counts(rows: &[RowMeasurement]) -> BTreeMap<String, usize> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for cell in rows.iter().flat_map(|row| &row.cells) {
        *counts.entry(cell.verified_disposition.clone()).or_insert(0) += 1;
    }
    counts
}

fn count_kind(rows: &[RowMeasurement], kind: &str) -> usize {
    rows.iter()
        .flat_map(|row| &row.cells)
        .filter(|cell| cell.kind == kind)
        .count()
}

fn row_count(rows: &[RowMeasurement], name: &str) -> usize {
    rows.iter()
        .find(|row| row.name == name)
        .map(|row| {
            row.cells
                .iter()
                .filter(|cell| cell.kind == "excluded" && cell.grade == "none")
                .count()
        })
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// CENSUS-1 diff.
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct CsvRecord {
    fields: BTreeMap<String, String>,
}

fn parse_csv(text: &str) -> Vec<CsvRecord> {
    let mut lines = text.lines();
    let Some(header_line) = lines.next() else {
        return Vec::new();
    };
    let header = split_csv_line(header_line);
    let mut records = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let values = split_csv_line(line);
        let mut fields = BTreeMap::new();
        for (index, name) in header.iter().enumerate() {
            fields.insert(name.clone(), values.get(index).cloned().unwrap_or_default());
        }
        records.push(CsvRecord { fields });
    }
    records
}

fn split_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' if quoted => {
                if chars.peek() == Some(&'"') {
                    current.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            }
            '"' => quoted = true,
            ',' if !quoted => {
                fields.push(current.clone());
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    fields.push(current);
    fields
}

fn disposition_map(label: &str) -> &'static str {
    match label {
        "cover_whole" => "cover_proven",
        "need_arc" => "contact_requires_arc",
        "contact_search" => "search_budget",
        "identity" => "identity",
        _ if label.starts_with("unknown:") => "unknown",
        _ => "unknown",
    }
}

fn census1_diff(rows: &[RowMeasurement]) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("loop")
        .join("geomap")
        .join("census1")
        .join("cells.csv");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return json!({"available": false, "path": path.display().to_string()});
    };
    let census = parse_csv(&text);
    let mut census_by_key: BTreeMap<(String, String, String), String> = BTreeMap::new();
    for record in &census {
        let key = (
            record.fields.get("row").cloned().unwrap_or_default(),
            record.fields.get("leaf").cloned().unwrap_or_default(),
            record.fields.get("face").cloned().unwrap_or_default(),
        );
        census_by_key.insert(
            key,
            record
                .fields
                .get("proposed_disposition")
                .cloned()
                .unwrap_or_default(),
        );
    }
    let mut flow_by_key: BTreeMap<(String, String, String), (&str, &str)> = BTreeMap::new();
    for cell in rows.iter().flat_map(|row| &row.cells) {
        if cell.kind == "unpaired_cell" {
            continue;
        }
        flow_by_key.insert(
            (
                cell.row.clone(),
                cell.leaf.to_string(),
                cell.face.to_string(),
            ),
            (
                cell.verified_disposition.as_str(),
                cell.face_verdict.as_str(),
            ),
        );
    }
    let mut disagreements = Vec::new();
    let mut agreements = 0usize;
    let mut keys: BTreeSet<(String, String, String)> = BTreeSet::new();
    keys.extend(census_by_key.keys().cloned());
    keys.extend(flow_by_key.keys().cloned());
    let mut per_row: BTreeMap<String, usize> = BTreeMap::new();
    for key in keys {
        let (row, leaf, face) = key.clone();
        let census_label = census_by_key.get(&key).cloned();
        let flow_label = flow_by_key.get(&key).map(|entry| entry.0.to_string());
        let equivalent = match (&census_label, &flow_label) {
            (Some(census), Some(flow)) => {
                disposition_map(census) == disposition_map(flow)
                    || (census == "identity"
                        && (flow.starts_with("identity") || flow.starts_with("unknown")))
            }
            _ => false,
        };
        if equivalent {
            agreements += 1;
        } else {
            *per_row.entry(row.clone()).or_insert(0) += 1;
            disagreements.push(json!({
                "row": row,
                "leaf": leaf,
                "face": face,
                "census1": census_label,
                "flow1": flow_label,
                "flow1_face_verdict": flow_by_key.get(&key).map(|entry| entry.1),
            }));
        }
    }
    json!({
        "available": true,
        "path": path.display().to_string(),
        "census_rows": census.len(),
        "agreements": agreements,
        "disagreements": disagreements,
        "disagreements_per_row": per_row,
    })
}

fn row_summary(row: &RowMeasurement) -> Value {
    let mut dispositions: BTreeMap<String, usize> = BTreeMap::new();
    for cell in &row.cells {
        *dispositions
            .entry(cell.verified_disposition.clone())
            .or_insert(0) += 1;
    }
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for cell in &row.cells {
        *kinds.entry(cell.kind.clone()).or_insert(0) += 1;
    }
    json!({
        "stage": row.stage,
        "leaves": row.leaves,
        "faces_per_leaf": row.faces_per_leaf,
        "trace_measured": row.trace_measured,
        "excluded": row.excluded_count,
        "singular": row.singular_count,
        "graded_excluded": row.graded_count,
        "cells": row.cells.len(),
        "kinds": kinds,
        "face_pairs": row.face_pairs.len(),
        "unpaired": row.unpaired.len(),
        "cycles": row.cycles.len(),
        "dispositions": dispositions,
    })
}

fn summary_json(rows: &[RowMeasurement], determinism: &Value) -> String {
    let mut per_row: BTreeMap<String, Value> = BTreeMap::new();
    for row in rows {
        per_row.insert(row.name.clone(), row_summary(row));
    }
    let dispositions = disposition_counts(rows);
    let cells_total = rows.iter().map(|row| row.cells.len()).sum::<usize>();
    let cells_unique_by_body_face = rows
        .iter()
        .flat_map(|row| &row.cells)
        .map(|cell| (cell.leaf, cell.face))
        .collect::<BTreeSet<_>>()
        .len();
    let face_pairs_total = rows.iter().map(|row| row.face_pairs.len()).sum::<usize>();
    let unpaired_total = rows.iter().map(|row| row.unpaired.len()).sum::<usize>();
    let cycles_total = rows.iter().map(|row| row.cycles.len()).sum::<usize>();
    let identity_shared = rows
        .iter()
        .flat_map(|row| &row.unpaired)
        .filter(|entry| entry.verified_disposition == "identity_shared")
        .count();
    let identity_partnerless = rows
        .iter()
        .flat_map(|row| &row.unpaired)
        .filter(|entry| entry.verified_disposition == "identity_partnerless")
        .count();
    let reconciliation = json!({
        "headrest_shoulder_skin_cells": row_count(rows, "f1/grown/headrest_shoulder_skin"),
        "mono_downstream_wb_upper_aft_cells": row_count(rows, "f1/mono_downstream/wb_upper_aft"),
        "track_rod_left_cells": row_count(rows, "f1/track_rod_left"),
        "engine_cover_sheets_cells": row_count(rows, "f1/engine_cover_sheets"),
        "engine_cover_core_cells": row_count(rows, "f1/engine_cover_core"),
        "identity_shared": identity_shared,
        "unpaired": unpaired_total,
        "cycles": cycles_total,
        "census1_denominators": [3, 18, 1, 2, 117, 2, 112, 1],
    });
    let value = json!({
        "schema": "flow1/1",
        "packet": "FLOW-1",
        "rows": per_row,
        "totals": {
            "rows": rows.len(),
            "excluded_cells": count_kind(rows, "excluded"),
            "singular_cells": count_kind(rows, "singular"),
            "unpaired_cells": count_kind(rows, "unpaired_cell"),
            "cells_rows": cells_total,
            "cells_unique_by_body_face": cells_unique_by_body_face,
            "face_pairs": face_pairs_total,
            "unpaired": unpaired_total,
            "identity_shared": identity_shared,
            "identity_partnerless": identity_partnerless,
            "cycles": cycles_total,
            "dispositions": dispositions,
        },
        "reconciliation": reconciliation,
        "census1_diff": census1_diff(rows),
        "determinism": determinism,
        "notes": {
            "trace": "the independent per-face trace is forced onto every excluded/singular face and every named unpaired/cycle face; arc_count is measured, not inherited from the R2 pair outcome",
            "cell_domain": "R2's ExcludedLeaf carries (leaf, face, witness, grade) only; no cell/domain key crosses the cover boundary, so cell-level arc_touches_cell is unknown_no_cell_domain",
            "enclosure": "same rule as R2: LeafBoundary::face_bbox + inclusive AABB overlap (contact.rs:boxes_touch)",
            "identity": "identity_shared requires on_shared_authored_edge and a measured partner-face crossing; on_shared_authored_edge is recomputed from boundary loops, partner_has_crossing from the measured trace",
            "cycle": "cause is graph_internal when both conflicting paths descend from one seed root (a single seed propagated around a cycle), else seed_explained; the public seam exposes no seed override",
            "coarse": "f1/loft_cut_pair is recorded last and coarse: its cells are listed but section A/C are not enumerated",
        },
    });
    serde_json::to_string_pretty(&value).expect("the summary serializes")
}

fn report_markdown(rows: &[RowMeasurement], summary: &Value) -> String {
    let dispositions = disposition_counts(rows);
    let mut out = String::new();
    out.push_str("# FLOW-1: the construction pipeline's refusing-cell data flow\n\n");
    out.push_str("Measurement only. No production code was changed. This report maps, per fact class, what crosses each stage boundary and what is lost, and it states the verified disposition population.\n\n");
    out.push_str("## Population\n\n");
    out.push_str("| row | stage | leaves | excluded | singular | graded | cells | face pairs | unpaired | cycles | trace |\n");
    out.push_str("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|\n");
    for row in rows {
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            row.name,
            row.stage,
            row.leaves,
            row.excluded_count,
            row.singular_count,
            row.graded_count,
            row.cells.len(),
            row.face_pairs.len(),
            row.unpaired.len(),
            row.cycles.len(),
            row.trace_measured
        ));
    }
    out.push_str("\n## Verified dispositions\n\n");
    out.push_str("| disposition | count |\n|---|---:|\n");
    for (label, count) in &dispositions {
        out.push_str(&format!("| {label} | {count} |\n"));
    }
    out.push_str("\nEvery disposition cites a positive proof:\n\n");
    out.push_str("- `cover_proven`: every other-leaf `(F,G)` pair is `Refused` or `enclosure_disjoint` (R2's own inclusive AABB rule). Any `Unresolved` or `absent_unproven` disqualifies.\n");
    out.push_str("- `contact_requires_arc`: at least one `Certified` pair and a measured empty independent face trace. The arc is missing on the face, so this is an arc-production gap, not a cover gap.\n");
    out.push_str("- `search_budget`: no `Certified` pair and at least one `Unresolved` pair as the first failing fact.\n");
    out.push_str("- `identity_shared`: the 1-cell is on a shared authored edge and the measured trace of the partner face crosses it.\n");
    out.push_str("- `identity_partnerless`: the 1-cell is not on a shared authored edge and the partner face has no measured crossing.\n");
    out.push_str("- `unknown:<reason>`: the map is incomplete for that cell; the reason is in `cells.csv`.\n\n");
    out.push_str("## Data-flow map\n\n");
    out.push_str(
        "| fact | producer | input | output | lost | consumer |\n|---|---|---|---|---|---|\n",
    );
    out.push_str("| R2 pair outcome | `contact.rs:nary_contact` / `pair_outcome` | `LeafSolid` faces + `face_bbox` | `Contacts::pairs()`: typed `FacePairContact` | none for the pairs; absence is a broadphase fact, not a no-contact proof | `nary.rs:Contacts::pairs`; R3/R4 read the cover |\n");
    out.push_str("| R2 cover exclusion | `contact.rs:certify_cell` / `cell_trace_deferred` / `cell_coincident` / `cell_disconnected` | `(leaf, face)` + `TraceFailure` | `ExcludedLeaf {leaf, face, witness, grade}` | **cell/domain key**, typed failure kind, producing pair ids; the witness is prose | `nsplit.rs:ExclusionClass::of_excluded` |\n");
    out.push_str("| R3 exclusion parse | `nsplit.rs:ExclusionClass::of_excluded` | `TraceFailure::detail()` prose | `ExclusionClass` (5 variants) | unambiguous typed kind (substring parse), cell domain, pair ids | `nsplit.rs:witness_rows` |\n");
    out.push_str("| R3 refusal / fragments | `nsplit.rs:nary_split` / `check_r3_identities` / `incomplete_cover` | cover + leaves | `Result<Fragments, Cause>` | structured per-cell rows (cause rows are prose), cell domain | `realize/mod.rs:realize_csg_uncached` |\n");
    out.push_str("| R4 signature / cycle | `nclassify.rs:nary_classify` / `nary_conflict_census` | fragments + leaves | `Signatures` / `ConflictCensus` | seed rule/origin, witness kind, pair/arc provenance of the conflicting 1-cell | `realize/mod.rs` R4; measurement |\n\n");
    out.push_str("## What a downstream packet must add\n\n");
    out.push_str("- **A typed failure kind and a cell/domain key at the cover boundary.** `ExcludedLeaf` carries only `(leaf, face, prose, grade)`. Both R3 and this census parse the prose. Any packet that must decide a cell (not a whole face) needs a typed `TraceFailure` kind and a carried domain box/seed on `ExcludedLeaf`.\n");
    out.push_str("- **An arc producer for `contact_requires_arc`.** These cells have certified contact and a measured empty face trace. The missing datum is the trace-segment carrier on the cell, not a cover proof.\n");
    out.push_str("- **A shared-edge propagation for `identity_shared`.** The 1-cell identity is on a shared authored edge with a measured partner crossing; the pipeline's R3 incidence check still sees it as unpaired because the partner face is not in the same fragment set.\n");
    out.push_str("- **A seed-origin record for R4 cycles.** `ConflictCensus` names the conflicting 1-cell and the two roots, but not the seed rule (arc-side vs enclosure) or the enclosure answer that chose each root.\n");
    out.push_str("\n## CENSUS-1 diff\n\n");
    let diff = summary.get("census1_diff").cloned().unwrap_or(Value::Null);
    out.push_str(&format!(
        "```json\n{}\n```\n",
        serde_json::to_string_pretty(&diff).expect("diff serializes")
    ));
    out.push_str("\n## Determinism\n\n");
    out.push_str(&format!(
        "```json\n{}\n```\n",
        serde_json::to_string_pretty(&summary.get("determinism").cloned().unwrap_or(Value::Null),)
            .expect("determinism serializes")
    ));
    out
}

fn write_outputs(rows: &[RowMeasurement], determinism: &Value) -> Vec<PathBuf> {
    let dir = output_dir();
    std::fs::create_dir_all(&dir).expect("the flow1 output directory exists");
    let faces = faces_csv(rows);
    let cells = cells_csv(rows);
    let unpaired = unpaired_csv(rows);
    let cycles = cycles_csv(rows);
    let provenance = provenance_csv();
    let summary = summary_json(rows, determinism);
    let parsed: Value = serde_json::from_str(&summary).expect("the summary is valid JSON");
    let report = report_markdown(rows, &parsed);
    let paths = vec![
        dir.join("faces.csv"),
        dir.join("cells.csv"),
        dir.join("unpaired.csv"),
        dir.join("cycles.csv"),
        dir.join("provenance.csv"),
        dir.join("summary.json"),
        dir.join("REPORT.md"),
    ];
    let contents = vec![faces, cells, unpaired, cycles, provenance, summary, report];
    for (path, body) in paths.iter().zip(contents.iter()) {
        std::fs::write(path, body).expect("the flow1 artifact writes");
    }
    paths
}

fn check_reconciliation(rows: &[RowMeasurement]) -> Result<(), String> {
    let cases: [(&str, usize); 8] = [
        ("f1/grown/headrest_shoulder_skin", 3),
        ("f1/mono_downstream/wb_upper_aft", 18),
        ("f1/track_rod_left", 1),
        ("f1/engine_cover_sheets", 2),
        ("f1/engine_cover_core", 117),
        ("f1/grown/rim_bead_skin", 0),
        ("f1/ladder/02_rim_bead", 0),
        ("f1/loft_cut_pair", 272),
    ];
    for (row, expected) in cases {
        let got = row_count(rows, row);
        if got != expected {
            return Err(format!(
                "FLOW-1 STOP: {row} excluded cells = {got}, CENSUS-1 says {expected}"
            ));
        }
    }
    let identity_shared = rows
        .iter()
        .flat_map(|row| &row.unpaired)
        .filter(|entry| entry.verified_disposition == "identity_shared")
        .count();
    if identity_shared != 2 {
        return Err(format!(
            "FLOW-1 STOP: identity_shared = {identity_shared}, CENSUS-1 says 2"
        ));
    }
    let unpaired: usize = rows.iter().map(|row| row.unpaired.len()).sum();
    if unpaired != 112 {
        return Err(format!(
            "FLOW-1 STOP: unpaired = {unpaired}, CENSUS-1 says 112"
        ));
    }
    let cycles: usize = rows.iter().map(|row| row.cycles.len()).sum();
    if cycles != 1 {
        return Err(format!("FLOW-1 STOP: cycles = {cycles}, CENSUS-1 says 1"));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests.
// ---------------------------------------------------------------------------

fn emit_measurements(rows: &[RowMeasurement]) -> (String, String, String, String, String, String) {
    (
        cells_csv(rows),
        faces_csv(rows),
        unpaired_csv(rows),
        cycles_csv(rows),
        summary_json(rows, &json!({"status": "subset"})),
        report_markdown(
            rows,
            &serde_json::from_str(&summary_json(rows, &json!({"status": "subset"})))
                .expect("subset summary parses"),
        ),
    )
}

fn determinism_check() -> Result<Value, String> {
    let names = ["f1/grown/rim_bead_skin", "f1/track_rod_left"];
    let specs: Vec<RowSpec> = population()
        .into_iter()
        .filter(|spec| names.contains(&spec.name))
        .collect();
    let first = measure_specs(specs.clone())?;
    let again = measure_specs(specs)?;
    let first_emit = emit_measurements(&first);
    let again_emit = emit_measurements(&again);
    let mut matches = Vec::new();
    let artifacts = [
        "cells.csv",
        "faces.csv",
        "unpaired.csv",
        "cycles.csv",
        "summary.json",
        "REPORT.md",
    ];
    for index in 0..artifacts.len() {
        let equal = first_emit.0 == again_emit.0
            && first_emit.1 == again_emit.1
            && first_emit.2 == again_emit.2
            && first_emit.3 == again_emit.3
            && first_emit.4 == again_emit.4
            && first_emit.5 == again_emit.5;
        matches.push((artifacts[index], equal));
    }
    let identical = matches.iter().all(|(_, equal)| *equal);
    let result = json!({
        "rows": names,
        "byte_identical": identical,
        "artifacts": matches
            .iter()
            .map(|(name, equal)| json!({"artifact": name, "identical": equal}))
            .collect::<Vec<_>>(),
    });
    if identical {
        Ok(result)
    } else {
        Err(format!("two runs disagree: {result}"))
    }
}

// ---------------------------------------------------------------------------
// CAP-1 Stage 0b: the chorded rim edges of the ear-clipped caps.
// ---------------------------------------------------------------------------

/// The F1 fixture files whose caps Stage 0b measures.
const CAP1_FIXTURES: [&str; 24] = [
    "engine_cover_core.json",
    "engine_cover_sheets.json",
    "engine_cover_sill_trimmed.json",
    "loft_cut_pair.json",
    "mono_cavity.json",
    "mono_skin.json",
    "track_rod_left.json",
    "mono_downstream/blister.json",
    "mono_downstream/headrest_shoulder.json",
    "mono_downstream/headrest_shoulder_mirror.json",
    "mono_downstream/hoop.json",
    "mono_downstream/hoop_stay.json",
    "mono_downstream/hoop_stay_mirror.json",
    "mono_downstream/rack.json",
    "mono_downstream/rack_mirror.json",
    "mono_downstream/rim_bead.json",
    "mono_downstream/wb_lower_aft.json",
    "mono_downstream/wb_lower_aft_mirror.json",
    "mono_downstream/wb_lower_fwd.json",
    "mono_downstream/wb_lower_fwd_mirror.json",
    "mono_downstream/wb_upper_aft.json",
    "mono_downstream/wb_upper_aft_mirror.json",
    "mono_downstream/wb_upper_fwd.json",
    "mono_downstream/wb_upper_fwd_mirror.json",
];

/// Whether one loop parameter is the named chart corner.
fn cap_corner_uv(uv: [f64; 2], target: [f64; 2]) -> bool {
    (uv[0] - target[0]).abs() <= 1.0e-9 && (uv[1] - target[1]).abs() <= 1.0e-9
}

/// The `(face, [a, b, c])` cap triangles of one leaf. The chart corners are
/// read from the face's own loop parameters: `a` is `(0,0)`, `b` is `(1,0)`
/// and `c` is `(1,1)`, so the `a -> b` (v = 0) and `c -> a` (diagonal) slots
/// are the two the current chart can pass as straight chords.
fn cap_triangles(leaf: &LeafSolid) -> Vec<(u32, [usize; 3])> {
    let mut out = Vec::new();
    for (face_index, face) in leaf.boundary().faces().iter().enumerate() {
        if face.loop_().len() != 3 {
            continue;
        }
        let Some(net) = face.net() else {
            continue;
        };
        let uvs = net.loop_uv();
        if uvs.len() != 3 {
            continue;
        }
        let mut a = None;
        let mut b = None;
        let mut c = None;
        for (slot, uv) in uvs.iter().enumerate() {
            let vertex = face.loop_()[slot];
            if cap_corner_uv(*uv, [0.0, 0.0]) {
                a = Some(vertex);
            } else if cap_corner_uv(*uv, [1.0, 0.0]) {
                b = Some(vertex);
            } else if cap_corner_uv(*uv, [1.0, 1.0]) {
                c = Some(vertex);
            }
        }
        if let (Some(a), Some(b), Some(c)) = (a, b, c) {
            out.push((face_index as u32, [a, b, c]));
        }
    }
    out
}

/// The four-sided band face sharing `edge` with the cap triangle `cap_face`.
/// A rim edge is shared with a band; an ear-clip interior diagonal is shared
/// by two cap triangles instead.
fn rim_band_face(
    leaf: &LeafSolid,
    map: &BTreeMap<(usize, usize), Vec<u32>>,
    cap_face: u32,
    edge: (usize, usize),
) -> Option<u32> {
    let key = if edge.0 <= edge.1 {
        edge
    } else {
        (edge.1, edge.0)
    };
    map.get(&key)?.iter().copied().find(|face| {
        *face != cap_face
            && leaf
                .boundary()
                .faces()
                .get(*face as usize)
                .is_some_and(|record| record.loop_().len() == 4)
    })
}

/// The measured sag of the authored curve on `edge` over its straight chord,
/// sampled from the adjacent band face's exact rational net. The band net's
/// ring direction is a parameter edge, so evaluating the surface along that
/// parameter edge reproduces the authored curve.
fn edge_chord_sag(leaf: &LeafSolid, band_face: u32, edge: (usize, usize)) -> Option<f64> {
    let record = leaf.boundary().faces().get(band_face as usize)?;
    let net = record.net()?;
    let loop_ = record.loop_();
    let uvs = net.loop_uv();
    if uvs.len() != loop_.len() {
        return None;
    }
    let surface = pathfix_face_surface(leaf, band_face)?;
    let verts = leaf.boundary().vertices();
    let (lo, hi) = if edge.0 <= edge.1 {
        edge
    } else {
        (edge.1, edge.0)
    };
    let pa = *verts.get(lo)?;
    let pb = *verts.get(hi)?;
    for slot in 0..loop_.len() {
        let p = loop_[slot];
        let q = loop_[(slot + 1) % loop_.len()];
        if !((p == lo && q == hi) || (p == hi && q == lo)) {
            continue;
        }
        let uv0 = uvs[slot];
        let uv1 = uvs[(slot + 1) % uvs.len()];
        let mut sag = 0.0f64;
        for k in 0..=32usize {
            let t = k as f64 / 32.0;
            let uv = [
                uv0[0] + t * (uv1[0] - uv0[0]),
                uv0[1] + t * (uv1[1] - uv0[1]),
            ];
            let point = surface.subs(uv[0], uv[1]);
            let distance = pathfix_model_segment_distance([point.x, point.y, point.z], pa, pb);
            sag = sag.max(distance);
        }
        return sag.is_finite().then_some(sag);
    }
    None
}

/// One cap's `end` index inside its leaf: the caps are split in two by the
/// midpoint of their centroids along the axis they spread over most.
fn cap_end_labels(leaf: &LeafSolid, caps: &[(u32, [usize; 3])]) -> BTreeMap<u32, u32> {
    let verts = leaf.boundary().vertices();
    let centroids: Vec<(u32, [f64; 3])> = caps
        .iter()
        .filter_map(|(face, [a, b, c])| {
            let pa = verts.get(*a)?;
            let pb = verts.get(*b)?;
            let pc = verts.get(*c)?;
            Some((
                *face,
                [
                    (pa[0] + pb[0] + pc[0]) / 3.0,
                    (pa[1] + pb[1] + pc[1]) / 3.0,
                    (pa[2] + pb[2] + pc[2]) / 3.0,
                ],
            ))
        })
        .collect();
    let mut labels = BTreeMap::new();
    if centroids.is_empty() {
        return labels;
    }
    let mut axis = 0usize;
    let mut best_spread = f64::NEG_INFINITY;
    for candidate in 0..3 {
        let low = centroids
            .iter()
            .map(|(_, point)| point[candidate])
            .fold(f64::INFINITY, f64::min);
        let high = centroids
            .iter()
            .map(|(_, point)| point[candidate])
            .fold(f64::NEG_INFINITY, f64::max);
        if high - low > best_spread {
            best_spread = high - low;
            axis = candidate;
        }
    }
    let low = centroids
        .iter()
        .map(|(_, point)| point[axis])
        .fold(f64::INFINITY, f64::min);
    let high = centroids
        .iter()
        .map(|(_, point)| point[axis])
        .fold(f64::NEG_INFINITY, f64::max);
    let threshold = 0.5 * (low + high);
    for (face, point) in centroids {
        labels.insert(face, if point[axis] < threshold { 0 } else { 1 });
    }
    labels
}

/// Every leaf of a tree, peeling an assembly's compound members (an operation
/// row is already an `Op` that `collect_uninterned` walks).
fn cap1_leaves(csg: &Csg) -> Result<Vec<LeafSolid>, String> {
    fn walk(csg: &Csg, out: &mut Vec<LeafSolid>) -> Result<(), String> {
        match csg {
            Csg::Compound { members, .. } => {
                for member in members {
                    walk(member, out)?;
                }
                Ok(())
            }
            _ => collect_uninterned(csg, out),
        }
    }
    let mut raw = Vec::new();
    walk(csg, &mut raw)?;
    Ok(intern(raw))
}

/// One chorded-rim record: `(leaf, end, a, b, sag)` for a rim edge in the
/// `a -> b` or `c -> a` slot of an ear-clipped cap.
fn chorded_rim_records(leaves: &[LeafSolid]) -> Vec<(usize, u32, usize, usize, f64)> {
    let mut out = Vec::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        let map = authored_edges(leaf);
        let caps = cap_triangles(leaf);
        let ends = cap_end_labels(leaf, &caps);
        for (cap_face, [a, b, c]) in &caps {
            let end = ends.get(cap_face).copied().unwrap_or(0);
            for (p, q) in [(*a, *b), (*c, *a)] {
                let Some(band) = rim_band_face(leaf, &map, *cap_face, (p, q)) else {
                    continue;
                };
                let Some(sag) = edge_chord_sag(leaf, band, (p, q)) else {
                    continue;
                };
                out.push((leaf_index, end, p, q, sag));
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// PAIR-1 Stage 0: one census of every failing 1-cell, from the production
// trace. Measurement only; it never changes the production decision.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct CensusUse {
    fragment: usize,
    face: u32,
    forward: bool,
}

fn census_kind(id: u64, authored_count: usize) -> &'static str {
    if (id as usize) < authored_count {
        "authored"
    } else if is_shared_identity(id) {
        "shared"
    } else if local_identity(id) {
        "local"
    } else {
        "unknown"
    }
}

fn census_face_normal(leaf: &LeafSolid, face: u32) -> Option<([f64; 3], [f64; 3])> {
    let vertices = leaf.boundary().vertices();
    let face = leaf.boundary().faces().get(face as usize)?;
    let loop_ = face.loop_();
    if loop_.len() < 3 {
        return None;
    }
    let mut normal = [0.0_f64; 3];
    let mut centroid = [0.0_f64; 3];
    for index in 0..loop_.len() {
        let p = vertices.get(*loop_.get(index)?)?;
        let q = vertices.get(*loop_.get((index + 1) % loop_.len())?)?;
        normal[0] += (p[1] - q[1]) * (p[2] + q[2]);
        normal[1] += (p[2] - q[2]) * (p[0] + q[0]);
        normal[2] += (p[0] - q[0]) * (p[1] + q[1]);
        centroid[0] += p[0];
        centroid[1] += p[1];
        centroid[2] += p[2];
    }
    let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
    if length <= 0.0 {
        return None;
    }
    let count = loop_.len() as f64;
    Some((
        [normal[0] / length, normal[1] / length, normal[2] / length],
        [
            centroid[0] / count,
            centroid[1] / count,
            centroid[2] / count,
        ],
    ))
}

fn census_coplanar(leaf: &LeafSolid, faces: &[u32]) -> String {
    let mut unique = faces.to_vec();
    unique.sort_unstable();
    unique.dedup();
    if unique.len() < 2 {
        return "single_face".to_string();
    }
    let Some((na, ca)) = unique
        .first()
        .and_then(|face| census_face_normal(leaf, *face))
    else {
        return "unknown".to_string();
    };
    let mut worst_angle: f64 = 0.0;
    let mut worst_offset: f64 = 0.0;
    for face in unique.iter().skip(1) {
        let Some((nb, cb)) = census_face_normal(leaf, *face) else {
            return "unknown".to_string();
        };
        let dot = (na[0] * nb[0] + na[1] * nb[1] + na[2] * nb[2]).clamp(-1.0, 1.0);
        worst_angle = worst_angle.max(dot.abs().acos().to_degrees());
        let dx = cb[0] - ca[0];
        let dy = cb[1] - ca[1];
        let dz = cb[2] - ca[2];
        worst_offset = worst_offset.max((dx * na[0] + dy * na[1] + dz * na[2]).abs());
    }
    format!("angle_deg={worst_angle:.6e};offset={worst_offset:.6e}")
}

fn census_nearest_edge(
    leaf: &LeafSolid,
    map: &BTreeMap<(usize, usize), Vec<u32>>,
    point: [f64; 3],
) -> Option<((usize, usize), f64, Vec<u32>)> {
    let vertices = leaf.boundary().vertices();
    let mut best: Option<(f64, (usize, usize), Vec<u32>)> = None;
    for (&(a, b), faces) in map {
        let (Some(pa), Some(pb)) = (vertices.get(a), vertices.get(b)) else {
            continue;
        };
        let gap = pathfix_model_segment_distance(point, *pa, *pb);
        if best.as_ref().is_none_or(|(current, _, _)| gap < *current) {
            let mut unique = faces.clone();
            unique.sort_unstable();
            unique.dedup();
            best = Some((gap, (a, b), unique));
        }
    }
    best.map(|(distance, edge, faces)| (edge, distance, faces))
}

fn census_use_segments(
    cover: &Contacts,
    members: &[CensusUse],
    a: u64,
    b: u64,
) -> Vec<([f64; 3], [f64; 3])> {
    let mut out = Vec::new();
    for member in members {
        let Some(cell) = cover.cover().regular().get(member.fragment) else {
            continue;
        };
        let ids = cell.ids();
        let vertices = cell.vertices();
        'outer: for loop_ in cell.loops() {
            let count = loop_.len();
            for step in 0..count {
                let (Some(&ia), Some(&ib)) = (loop_.get(step), loop_.get((step + 1) % count))
                else {
                    continue;
                };
                let (Some(&ida), Some(&idb)) = (ids.get(ia), ids.get(ib)) else {
                    continue;
                };
                let matches = (ida == a && idb == b) || (ida == b && idb == a);
                if matches {
                    if let (Some(&pa), Some(&pb)) = (vertices.get(ia), vertices.get(ib)) {
                        out.push((pa, pb));
                    }
                    break 'outer;
                }
            }
        }
    }
    out
}

fn census_use_separation(cover: &Contacts, members: &[CensusUse], a: u64, b: u64) -> f64 {
    let segments = census_use_segments(cover, members, a, b);
    let mut best = f64::INFINITY;
    for left in 0..segments.len() {
        for right in (left + 1)..segments.len() {
            let (l0, l1) = segments[left];
            let (r0, r1) = segments[right];
            let straight = model_distance(l0, r0).max(model_distance(l1, r1));
            let crossed = model_distance(l0, r1).max(model_distance(l1, r0));
            best = best.min(straight.min(crossed));
        }
    }
    best
}

fn census_arc_provenance(
    leaf: &LeafSolid,
    leaf_index: usize,
    face: u32,
    point: [f64; 3],
    trace: Option<&TraceOutcome>,
    tau_in: f64,
) -> (String, String, String, String) {
    let Some(trace) = trace else {
        return (
            "no_trace".to_string(),
            "none_found".to_string(),
            "none_found".to_string(),
            "neither".to_string(),
        );
    };
    let key = (leaf_index, face);
    let Some(surface) = pathfix_face_surface(leaf, face) else {
        return (
            "no_surface".to_string(),
            "none_found".to_string(),
            "none_found".to_string(),
            "neither".to_string(),
        );
    };
    let mut labels: Vec<String> = Vec::new();
    let mut faces: BTreeSet<String> = BTreeSet::new();
    let mut endpoint_hits = 0usize;
    let mut interior_hits = 0usize;
    for arc in &trace.arcs {
        let polyline = if arc.pair.0 == key {
            &arc.left_points
        } else if arc.pair.1 == key {
            &arc.right_points
        } else {
            continue;
        };
        if polyline.len() < 2 {
            continue;
        }
        let model_points: Vec<[f64; 3]> = polyline
            .iter()
            .map(|uv| {
                let p = surface.subs(uv[0], uv[1]);
                [p.x, p.y, p.z]
            })
            .collect();
        let mut best = (f64::INFINITY, 0usize);
        for index in 0..model_points.len() - 1 {
            let distance =
                pathfix_model_segment_distance(point, model_points[index], model_points[index + 1]);
            if distance < best.0 {
                best = (distance, index);
            }
        }
        if best.0 > tau_in {
            continue;
        }
        let first = model_points.first().copied().unwrap_or([0.0; 3]);
        let last = model_points.last().copied().unwrap_or([0.0; 3]);
        let end_distance = model_distance(point, first).min(model_distance(point, last));
        let endpoint = end_distance <= tau_in;
        if endpoint {
            endpoint_hits += 1;
        } else {
            interior_hits += 1;
        }
        let start = arc
            .start
            .map(|seed| {
                format!(
                    "seed:{}:{}:{}:{}:{}:{}",
                    seed.edge_leaf,
                    seed.edge_lo,
                    seed.edge_hi,
                    seed.other_leaf,
                    seed.other_face,
                    seed.root
                )
            })
            .unwrap_or_else(|| {
                if arc.closed {
                    "closed".to_string()
                } else {
                    "interior".to_string()
                }
            });
        faces.insert(format!(
            "{}:{}-{}:{}",
            arc.pair.0.0, arc.pair.0.1, arc.pair.1.0, arc.pair.1.1
        ));
        labels.push(format!(
            "{}-{}|start={}|stop={}|{}",
            format!("{}:{}", arc.pair.0.0, arc.pair.0.1),
            format!("{}:{}", arc.pair.1.0, arc.pair.1.1),
            start,
            arc.stop,
            if endpoint { "end" } else { "interior" }
        ));
    }
    let created_by = if endpoint_hits > 0 {
        if labels.len() > 1 {
            "arc-end(shared)".to_string()
        } else {
            "arc-end".to_string()
        }
    } else if interior_hits >= 2 {
        "arc-arc-crossing".to_string()
    } else if interior_hits == 1 {
        "arc-interior-pass".to_string()
    } else {
        "arrangement-vertex-no-arc".to_string()
    };
    let position = if endpoint_hits > 0 {
        "arc_end".to_string()
    } else if interior_hits > 0 {
        "arc_interior".to_string()
    } else {
        "neither".to_string()
    };
    let faces_text = if faces.is_empty() {
        "none_found".to_string()
    } else {
        faces.into_iter().collect::<Vec<_>>().join(";")
    };
    let labels_text = if labels.is_empty() {
        "none_found".to_string()
    } else {
        labels.join(";")
    };
    (created_by, faces_text, labels_text, position)
}

#[derive(Clone)]
struct CensusEndpoint {
    id: u64,
    kind: &'static str,
    point: Option<[f64; 3]>,
    edge: String,
    edge_distance: f64,
    valence_lo: usize,
    valence_hi: usize,
    incident_faces: String,
    loop_lengths: String,
    coplanar: String,
    created_by: String,
    arc_faces: String,
    arc_start_stop: String,
    arc_position: String,
    seed_text: String,
    seed_gap: f64,
    seed_used: bool,
    root_gap: f64,
    root_distance: f64,
    root_edge: String,
    root_partner: String,
    root_found: bool,
    own_bin: &'static str,
}

#[allow(clippy::too_many_arguments)]
fn census_endpoint(
    leaves: &[LeafSolid],
    leaf_index: usize,
    id: u64,
    point: Option<[f64; 3]>,
    face: u32,
    authored_count: usize,
    map: &BTreeMap<(usize, usize), Vec<u32>>,
    valences: &BTreeMap<usize, usize>,
    contacts: &Contacts,
    trace: Option<&TraceOutcome>,
    dropped: usize,
    tau_in: f64,
) -> CensusEndpoint {
    let kind = census_kind(id, authored_count);
    let Some(leaf) = leaves.get(leaf_index) else {
        return CensusEndpoint {
            id,
            kind,
            point,
            edge: String::new(),
            edge_distance: f64::NAN,
            valence_lo: 0,
            valence_hi: 0,
            incident_faces: String::new(),
            loop_lengths: String::new(),
            coplanar: String::new(),
            created_by: String::new(),
            arc_faces: String::new(),
            arc_start_stop: String::new(),
            arc_position: String::new(),
            seed_text: String::new(),
            seed_gap: f64::NAN,
            seed_used: false,
            root_gap: f64::NAN,
            root_distance: f64::NAN,
            root_edge: String::new(),
            root_partner: String::new(),
            root_found: false,
            own_bin: "OTHER",
        };
    };
    let Some(point) = point else {
        return CensusEndpoint {
            id,
            kind,
            point: None,
            edge: String::new(),
            edge_distance: f64::NAN,
            valence_lo: 0,
            valence_hi: 0,
            incident_faces: String::new(),
            loop_lengths: String::new(),
            coplanar: String::new(),
            created_by: String::new(),
            arc_faces: String::new(),
            arc_start_stop: String::new(),
            arc_position: String::new(),
            seed_text: String::new(),
            seed_gap: f64::NAN,
            seed_used: false,
            root_gap: f64::NAN,
            root_distance: f64::NAN,
            root_edge: String::new(),
            root_partner: String::new(),
            root_found: false,
            own_bin: "OTHER",
        };
    };
    let nearest = census_nearest_edge(leaf, map, point);
    let (edge_text, edge_distance, incident) = match nearest.as_ref() {
        Some((edge, distance, faces)) => {
            (format!("{}:{}", edge.0, edge.1), *distance, faces.clone())
        }
        None => (String::new(), f64::NAN, Vec::new()),
    };
    let (valence_lo, valence_hi) = match nearest.as_ref() {
        Some((edge, _, _)) => (
            valences.get(&edge.0).copied().unwrap_or(0),
            valences.get(&edge.1).copied().unwrap_or(0),
        ),
        None => (0, 0),
    };
    let loop_lengths = incident
        .iter()
        .filter_map(|face| leaf.boundary().faces().get(*face as usize))
        .map(|face| face.loop_().len().to_string())
        .collect::<Vec<_>>()
        .join(";");
    let coplanar = census_coplanar(leaf, &incident);
    let incident_text = incident
        .iter()
        .map(|face| face.to_string())
        .collect::<Vec<_>>()
        .join(";");
    let (created_by, arc_faces, arc_start_stop, arc_position) =
        census_arc_provenance(leaf, leaf_index, face, point, trace, tau_in);
    let seeds: &[EdgeFaceSeed] = trace.map(|trace| trace.seeds.as_slice()).unwrap_or(&[]);
    let mut nearest_seed: Option<(f64, &EdgeFaceSeed)> = None;
    for seed in seeds {
        let gap = model_distance(seed.model, point);
        if nearest_seed.is_none_or(|(current, _)| gap < current) {
            nearest_seed = Some((gap, seed));
        }
    }
    let (seed_text, seed_gap, seed_used) = match nearest_seed {
        Some((gap, seed)) => {
            let used = trace.is_some_and(|trace| {
                trace
                    .arcs
                    .iter()
                    .any(|arc| arc.start == Some(seed.id) || arc.end == Some(seed.id))
            });
            (
                format!(
                    "{}:{}:{}:{}:{}:{}",
                    seed.id.edge_leaf,
                    seed.id.edge_lo,
                    seed.id.edge_hi,
                    seed.id.other_leaf,
                    seed.id.other_face,
                    seed.id.root
                ),
                gap,
                used,
            )
        }
        None => ("none".to_string(), f64::NAN, false),
    };
    let mut root_gap = f64::NAN;
    let mut root_distance = f64::NAN;
    let mut root_edge = String::new();
    let mut root_partner = String::new();
    let mut root_found = false;
    if kind != "authored" && !edge_text.is_empty() {
        let mut incident_keys: BTreeSet<(usize, u32)> = BTreeSet::new();
        incident_keys.insert((leaf_index, face));
        for &incident_face in &incident {
            incident_keys.insert((leaf_index, incident_face));
        }
        let mut partner_leaves: BTreeSet<usize> = BTreeSet::new();
        for pair in contacts.pairs() {
            let left = (pair.left().leaf(), pair.left().face());
            let right = (pair.right().leaf(), pair.right().face());
            if incident_keys.contains(&left) {
                partner_leaves.insert(right.0);
            }
            if incident_keys.contains(&right) {
                partner_leaves.insert(left.0);
            }
        }
        if let Some((edge, _, _)) = nearest.as_ref() {
            let (tested, roots) = pathfix_direct_edge_roots(
                leaves,
                leaf_index,
                *edge,
                &partner_leaves,
                point,
                &incident,
            );
            let _ = tested;
            for root in &roots {
                if root.gap <= tau_in && root.distance <= tau_in {
                    root_found = true;
                }
            }
            if let Some(best) = roots
                .iter()
                .min_by(|left, right| left.distance.total_cmp(&right.distance))
            {
                root_gap = best.gap;
                root_distance = best.distance;
                root_edge = format!("{}:{}", edge.0, edge.1);
                root_partner = format!("{}:{}", best.partner_leaf, best.partner_face);
            }
        }
    }
    let seed_near = seed_gap.is_finite() && seed_gap <= tau_in;
    let own_bin = if kind == "authored" {
        ""
    } else if !edge_distance.is_finite() {
        "A_NOT_ON_EDGE"
    } else if edge_distance > tau_in {
        "A_NOT_ON_EDGE"
    } else if seed_near {
        if !seed_used && dropped > 0 {
            "A_ROOT_DROPPED"
        } else {
            ""
        }
    } else if root_found {
        "A_ROOT_MISSED"
    } else {
        "A_ON_EDGE_NO_ROOT"
    };
    CensusEndpoint {
        id,
        kind,
        point: Some(point),
        edge: edge_text,
        edge_distance,
        valence_lo,
        valence_hi,
        incident_faces: incident_text,
        loop_lengths,
        coplanar,
        created_by,
        arc_faces,
        arc_start_stop,
        arc_position,
        seed_text,
        seed_gap,
        seed_used,
        root_gap,
        root_distance,
        root_edge,
        root_partner,
        root_found,
        own_bin,
    }
}

struct CensusCell {
    leaf: usize,
    a: u64,
    b: u64,
    uses: Vec<CensusUse>,
    family: &'static str,
    bin: String,
    reason: String,
    separation: f64,
    from_endpoint: CensusEndpoint,
    to_endpoint: CensusEndpoint,
    authored_endpoint: u64,
}

/// The trace the production float cover used: the same leaves, pairs and
/// crossed-state map `contact::upgrade_contacts` hands to `float_cover`, run
/// through the same `trace_operands`. Recomputing it is deterministic.
fn census_production_trace(run: &MemberRun) -> Option<TraceOutcome> {
    let contacts = run.contacts.as_ref()?;
    let mut state: Vec<Vec<u8>> = run
        .leaves
        .iter()
        .map(|leaf| vec![0u8; leaf.boundary().faces().len()])
        .collect();
    let mut any = false;
    for pair in contacts.pairs() {
        let value = match pair.outcome() {
            PairOutcome::Certified(_) => 1u8,
            PairOutcome::Unresolved(_) => 2,
            PairOutcome::Refused(_) => 0,
        };
        if value == 0 {
            continue;
        }
        any = true;
        for reference in [pair.left(), pair.right()] {
            if let Some(row) = state.get_mut(reference.leaf()) {
                if let Some(slot) = row.get_mut(reference.face() as usize) {
                    *slot = (*slot).max(value);
                }
            }
        }
    }
    any.then(|| trace_operands(&run.leaves, contacts.pairs(), &state))
}

/// Whether one endpoint of a family-A cell is a canonical split point of its
/// nearest authored edge: an authored vertex, or a point on that edge with a
/// production seed within `tau_in`. The P1 shape is a 1-cell whose two
/// endpoints are both such points on one side and a different pair on the
/// other: the two faces split the same authored edge at different points.
fn census_endpoint_is_canonical_on_edge(endpoint: &CensusEndpoint, tau_in: f64) -> bool {
    if endpoint.kind == "authored" {
        return true;
    }
    endpoint.edge_distance.is_finite()
        && endpoint.edge_distance <= tau_in
        && endpoint.seed_gap.is_finite()
        && endpoint.seed_gap <= tau_in
}

fn census_cells(run: &MemberRun, trace: Option<&TraceOutcome>) -> Vec<CensusCell> {
    let Some(contacts) = run.contacts.as_ref() else {
        return Vec::new();
    };
    let tau_in = truck_epistemics::Policy::default_construction().tau_in;
    let dropped = trace
        .map(|trace| TraceLedger::from_report(&trace.report).dropped())
        .unwrap_or(0);
    let cover = contacts.cover();
    let mut points: BTreeMap<(usize, u64), ([f64; 3], u32)> = BTreeMap::new();
    for cell in cover.regular() {
        for (index, id) in cell.ids().iter().enumerate() {
            if let Some(vertex) = cell.vertices().get(index) {
                points
                    .entry((cell.leaf(), *id))
                    .or_insert((*vertex, cell.face()));
            }
        }
    }
    let mut uses: BTreeMap<(usize, u64, u64), Vec<CensusUse>> = BTreeMap::new();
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
                uses.entry((leaf, a, b)).or_default().push(CensusUse {
                    fragment: index,
                    face: cell.face(),
                    forward,
                });
            }
        }
    }
    let authored: Vec<BTreeMap<(usize, usize), Vec<u32>>> =
        run.leaves.iter().map(authored_edges).collect();
    let valences: Vec<BTreeMap<usize, usize>> = authored
        .iter()
        .map(|map| {
            let mut count: BTreeMap<usize, usize> = BTreeMap::new();
            for &(a, b) in map.keys() {
                *count.entry(a).or_default() += 1;
                *count.entry(b).or_default() += 1;
            }
            count
        })
        .collect();
    let mut cells = Vec::new();
    for (&(leaf_index, a, b), members) in &uses {
        let distinct_fragments: BTreeSet<usize> =
            members.iter().map(|use_| use_.fragment).collect();
        let both_directions = members.iter().filter(|use_| use_.forward).count() == 1;
        if members.len() == 2 && distinct_fragments.len() == 2 && both_directions {
            continue;
        }
        let separation = census_use_separation(contacts, members, a, b);
        let (family, mut bin, reason) = if members.len() == 1 {
            ("A", String::new(), String::new())
        } else if members.len() == 2 && distinct_fragments.len() == 1 {
            if separation <= tau_in {
                ("B1", "B1_SLIT".to_string(), String::new())
            } else {
                ("B1", "B1_BIGON".to_string(), String::new())
            }
        } else if members.len() == 2 && distinct_fragments.len() == 2 && !both_directions {
            if separation <= tau_in {
                ("B2", "B2_REVERSED".to_string(), String::new())
            } else {
                ("B2", "B2_ID_COLLISION".to_string(), String::new())
            }
        } else {
            (
                "OTHER",
                "OTHER".to_string(),
                format!(
                    "uses={};fragments={};both_directions={both_directions}",
                    members.len(),
                    distinct_fragments.len()
                ),
            )
        };
        let authored_count = run
            .leaves
            .get(leaf_index)
            .map(|leaf| leaf.boundary().vertices().len())
            .unwrap_or(0);
        let point_of = |id: u64| points.get(&(leaf_index, id)).copied();
        let face_of = |id: u64| point_of(id).map(|(_, face)| face).unwrap_or(0);
        let map = authored.get(leaf_index).cloned().unwrap_or_default();
        let vals = valences.get(leaf_index).cloned().unwrap_or_default();
        let from_endpoint = census_endpoint(
            &run.leaves,
            leaf_index,
            a,
            point_of(a).map(|(point, _)| point),
            face_of(a),
            authored_count,
            &map,
            &vals,
            contacts,
            trace,
            dropped,
            tau_in,
        );
        let to_endpoint = census_endpoint(
            &run.leaves,
            leaf_index,
            b,
            point_of(b).map(|(point, _)| point),
            face_of(b),
            authored_count,
            &map,
            &vals,
            contacts,
            trace,
            dropped,
            tau_in,
        );
        let authored_endpoint = if from_endpoint.kind == "authored" {
            a
        } else if to_endpoint.kind == "authored" {
            b
        } else {
            a
        };
        if family == "A" {
            let from_bin = from_endpoint.own_bin;
            let to_bin = to_endpoint.own_bin;
            bin = if !from_bin.is_empty() {
                from_bin.to_string()
            } else if !to_bin.is_empty() {
                to_bin.to_string()
            } else if census_endpoint_is_canonical_on_edge(&from_endpoint, tau_in)
                && census_endpoint_is_canonical_on_edge(&to_endpoint, tau_in)
            {
                "A_SEEDS_DISAGREE".to_string()
            } else {
                "OTHER".to_string()
            };
        }
        cells.push(CensusCell {
            leaf: leaf_index,
            a,
            b,
            uses: members.clone(),
            family,
            bin,
            reason,
            separation,
            from_endpoint,
            to_endpoint,
            authored_endpoint,
        });
    }
    // The two 1-cells on the two faces of one authored edge are a single
    // crossing; the canonical side borrows the deficient side's bin so no
    // family-A row is left without a named cause.
    let mut group_bin: BTreeMap<(usize, u64), String> = BTreeMap::new();
    for cell in &cells {
        if cell.family == "A" && cell.bin != "OTHER" {
            group_bin
                .entry((cell.leaf, cell.authored_endpoint))
                .or_insert_with(|| cell.bin.clone());
        }
    }
    for cell in &mut cells {
        if cell.family == "A" && cell.bin == "OTHER" {
            if let Some(bin) = group_bin.get(&(cell.leaf, cell.authored_endpoint)) {
                cell.bin = bin.clone();
                cell.reason = "canonical_side_of_deficient_crossing".to_string();
            }
        }
    }
    cells
}

fn census_csv(name: &str, run: &MemberRun, trace: Option<&TraceOutcome>) -> String {
    let tau_in = truck_epistemics::Policy::default_construction().tau_in;
    let mut out = String::from(
        "row,kind,leaf,from_id,to_id,from_kind,to_kind,uses,use_fragments,use_faces,use_directions,family,authored_endpoint,nearest_edge,edge_distance,valence_lo,valence_hi,incident_face_loops,coplanar,point_side,created_by,arc_faces,arc_start_stop,arc_position,nearest_seed,seed_gap,seed_used,root_gap,root_distance,root_edge,root_partner,root_found,use_separation,bin,reason\n",
    );
    let cells = if std::env::var("PAIR1_EXCLUDED_ONLY").is_ok() {
        Vec::new()
    } else {
        census_cells(run, trace)
    };
    for cell in cells {
        let fragments = cell
            .uses
            .iter()
            .map(|use_| use_.fragment.to_string())
            .collect::<Vec<_>>()
            .join(";");
        let faces = cell
            .uses
            .iter()
            .map(|use_| use_.face.to_string())
            .collect::<Vec<_>>()
            .join(";");
        let directions = cell
            .uses
            .iter()
            .map(|use_| if use_.forward { "fwd" } else { "rev" })
            .collect::<Vec<_>>()
            .join(";");
        let (point_side, endpoint) = if cell.from_endpoint.kind != "authored" {
            ("from", &cell.from_endpoint)
        } else {
            ("to", &cell.to_endpoint)
        };
        let num = |value: f64| {
            if value.is_finite() {
                format!("{value:.17e}")
            } else {
                String::new()
            }
        };
        let fields = vec![
            name.to_string(),
            "unpaired".to_string(),
            cell.leaf.to_string(),
            cell.a.to_string(),
            cell.b.to_string(),
            cell.from_endpoint.kind.to_string(),
            cell.to_endpoint.kind.to_string(),
            cell.uses.len().to_string(),
            fragments,
            faces,
            directions,
            cell.family.to_string(),
            cell.authored_endpoint.to_string(),
            endpoint.edge.clone(),
            num(endpoint.edge_distance),
            endpoint.valence_lo.to_string(),
            endpoint.valence_hi.to_string(),
            endpoint.loop_lengths.clone(),
            endpoint.coplanar.clone(),
            point_side.to_string(),
            endpoint.created_by.clone(),
            endpoint.arc_faces.clone(),
            endpoint.arc_start_stop.clone(),
            endpoint.arc_position.clone(),
            endpoint.seed_text.clone(),
            num(endpoint.seed_gap),
            endpoint.seed_used.to_string(),
            num(endpoint.root_gap),
            num(endpoint.root_distance),
            endpoint.root_edge.clone(),
            endpoint.root_partner.clone(),
            endpoint.root_found.to_string(),
            num(cell.separation),
            cell.bin.clone(),
            cell.reason.clone(),
        ];
        out.push_str(&csv_row(&fields));
        out.push('\n');
    }
    if let Some(contacts) = run.contacts.as_ref() {
        for cell in contacts.cover().excluded() {
            let residuals = trace
                .and_then(|trace| trace.per_face_residuals.get(&(cell.leaf(), cell.face())))
                .map(|list| {
                    list.iter()
                        .map(|residual| {
                            let distance = residual
                                .distance
                                .map(|distance| format!("{distance:.17e}"))
                                .unwrap_or_default();
                            format!("{}@{distance}:{}", residual.kind.label(), residual.detail)
                        })
                        .collect::<Vec<_>>()
                        .join(";")
                })
                .unwrap_or_default();
            let off_intersection = trace
                .and_then(|trace| trace.per_face_residuals.get(&(cell.leaf(), cell.face())))
                .is_some_and(|list| {
                    list.iter().any(|residual| {
                        matches!(
                            residual.kind,
                            truck_shapeops::boolean::float_trace::TraceResidualKind::OffIntersection
                        ) && residual.distance.is_some_and(|distance| distance > tau_in)
                    })
                });
            let edge_side_gap = trace
                .and_then(|trace| trace.per_face_residuals.get(&(cell.leaf(), cell.face())))
                .is_some_and(|list| {
                    list.iter().any(|residual| {
                        matches!(
                            residual.kind,
                            truck_shapeops::boolean::float_trace::TraceResidualKind::EdgeSideGap
                        )
                    })
                });
            let (bin, reason) = if edge_side_gap || off_intersection {
                ("C_REAL_GAP", "trace measured a side gap over tau_in")
            } else {
                ("OTHER", "excluded cell without a measured side gap")
            };
            let mut fields = vec![
                name.to_string(),
                "excluded".to_string(),
                cell.leaf().to_string(),
                cell.face().to_string(),
            ];
            fields.resize(33, String::new());
            fields.push(bin.to_string());
            fields.push(format!("{reason}:{residuals}"));
            out.push_str(&csv_row(&fields));
            out.push('\n');
        }
    }
    out
}

fn census_is_coplanar(text: &str) -> bool {
    let mut angle = f64::INFINITY;
    let mut offset = f64::INFINITY;
    for part in text.split(';') {
        if let Some(value) = part.strip_prefix("angle_deg=") {
            angle = value.parse().unwrap_or(f64::INFINITY);
        } else if let Some(value) = part.strip_prefix("offset=") {
            offset = value.parse().unwrap_or(f64::INFINITY);
        }
    }
    angle <= 1.0e-6 && offset <= 1.0e-6
}

fn census_inspected<'a>(cell: &'a CensusCell) -> &'a CensusEndpoint {
    if cell.from_endpoint.kind != "authored" {
        &cell.from_endpoint
    } else {
        &cell.to_endpoint
    }
}

fn census_summary_lines(name: &str, run: &MemberRun, trace: Option<&TraceOutcome>) -> Vec<String> {
    let cells = if std::env::var("PAIR1_EXCLUDED_ONLY").is_ok() {
        Vec::new()
    } else {
        census_cells(run, trace)
    };
    let mut bins: BTreeMap<String, usize> = BTreeMap::new();
    for cell in &cells {
        *bins.entry(cell.bin.clone()).or_default() += 1;
    }
    let family_a = cells.iter().filter(|cell| cell.family == "A").count();
    let coplanar_a = cells
        .iter()
        .filter(|cell| cell.family == "A" && census_is_coplanar(&census_inspected(cell).coplanar))
        .count();
    let high_valence_coplanar = cells
        .iter()
        .filter(|cell| {
            let endpoint = census_inspected(cell);
            cell.family == "A"
                && census_is_coplanar(&endpoint.coplanar)
                && (endpoint.valence_lo >= 8 || endpoint.valence_hi >= 8)
        })
        .count();
    let triangular_high_valence_coplanar = cells
        .iter()
        .filter(|cell| {
            let endpoint = census_inspected(cell);
            cell.family == "A"
                && endpoint.incident_faces.split(';').count() == 2
                && endpoint.loop_lengths == "3;3"
                && census_is_coplanar(&endpoint.coplanar)
                && (endpoint.valence_lo >= 8 || endpoint.valence_hi >= 8)
        })
        .count();
    let excluded = run
        .contacts
        .as_ref()
        .map(|contacts| contacts.cover().excluded().len())
        .unwrap_or(0);
    let mut lines = vec![
        format!("{name},cells,{}", cells.len()),
        format!("{name},family_a,{family_a}"),
        format!("{name},coplanar_a,{coplanar_a}"),
        format!("{name},high_valence_coplanar_a,{high_valence_coplanar}"),
        format!("{name},triangular_high_valence_coplanar_a,{triangular_high_valence_coplanar}"),
        format!("{name},excluded,{excluded}"),
    ];
    for (bin, count) in bins {
        lines.push(format!("{name},{bin},{count}"));
    }
    lines
}

#[test]
#[ignore = "measurement tier: writes loop/geomap/pair1/census__<row>.csv"]
fn pair1_census() {
    let name = std::env::var("PAIR1_ROW").expect("PAIR-1 census needs PAIR1_ROW");
    // Any ladder rung `f1/ladder/NN_<body>` is built directly; other rows
    // come from the fixed population.
    let ladder_rung = name
        .strip_prefix("f1/ladder/")
        .and_then(|rest| rest.get(..2))
        .and_then(|digits| digits.parse::<usize>().ok());
    let spec = match ladder_rung {
        Some(rung) => RowSpec {
            name: Box::leak(name.clone().into_boxed_str()),
            tree: ladder_tree(rung),
        },
        None => population()
            .into_iter()
            .find(|spec| spec.name == name)
            .expect("the row is in the population"),
    };
    let csg = csg::normalize_tree(&spec.tree).expect("the row normalizes");
    let run = run_csg_with_trace(&csg, false, true).expect("the row reaches R1");
    let production_trace = census_production_trace(&run);
    let trace = production_trace.as_ref();
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("loop/geomap/pair1");
    std::fs::create_dir_all(&directory).expect("the pair1 geomap directory");
    let tag = std::env::var("PAIR1_TAG").unwrap_or_default();
    let suffix = if tag.is_empty() {
        String::new()
    } else {
        format!("_{tag}")
    };
    let text = census_csv(spec.name, &run, trace);
    let path = directory.join(format!("census{suffix}__{}.csv", name.replace('/', "__")));
    std::fs::write(&path, &text).expect("the pair1 census writes");
    let summary = census_summary_lines(spec.name, &run, trace);
    let summary_path = directory.join(format!("census_summary{suffix}.csv"));
    let mut lines: Vec<String> = std::fs::read_to_string(&summary_path)
        .ok()
        .map(|existing| {
            existing
                .lines()
                .filter(|line| !line.starts_with("row,") && !line.starts_with(&format!("{name},")))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    lines.extend(summary.iter().cloned());
    lines.sort();
    let mut body = String::from("row,bin,count\n");
    for line in lines {
        body.push_str(&line);
        body.push('\n');
    }
    std::fs::write(&summary_path, &body).expect("the pair1 census summary writes");
    eprintln!(
        "PAIR-1 census {name}: stage={} unpaired={} wrote {}",
        run.stage,
        if std::env::var("PAIR1_EXCLUDED_ONLY").is_ok() {
            0
        } else {
            census_cells(&run, trace).len()
        },
        path.display()
    );
    if let Some(fragments) = &run.fragments {
        for line in trace_weld_census(fragments) {
            eprintln!("PAIR-1 weld {line}");
        }
        // PAIR1_FACE=leaf:face dumps that face's arcs and fragments.
        if let Ok(spec) = std::env::var("PAIR1_FACE") {
            let mut parts = spec.split(':');
            if let (Some(Ok(leaf)), Some(Ok(face))) = (
                parts.next().map(str::parse::<usize>),
                parts.next().map(str::parse::<u32>),
            ) {
                let probe = fragments.fragments().iter().position(|f| {
                    f.geometry().is_some_and(|g| {
                        g.provenance().leaf() == leaf && g.provenance().face() == face
                    })
                });
                if let Some(index) = probe {
                    for line in conflict_face_dump(fragments, trace, (index, index, (0, 0))) {
                        eprintln!("PAIR-1 face {}", line.chars().take(900).collect::<String>());
                    }
                }
            }
        }
    }
    // PAIR1_ARCS=leaf:face[,leaf:face] dumps the trace arcs of those faces
    // (works when R3 refused and there are no fragments), and
    // PAIR1_ARC=ordinal dumps one trace arc on both faces.
    if let (Ok(spec), Some(trace)) = (std::env::var("PAIR1_ARCS"), trace) {
        for item in spec.split(',') {
            let mut parts = item.split(':');
            if let (Some(Ok(leaf)), Some(Ok(face))) = (
                parts.next().map(str::parse::<usize>),
                parts.next().map(str::parse::<u32>),
            ) {
                for line in trace_arc_lines(trace, |pair| {
                    pair.0 == (leaf, face) || pair.1 == (leaf, face)
                }) {
                    eprintln!("PAIR-1 arcs L{leaf}f{face} {line}");
                }
            }
        }
    }
    // PAIR1_SEEDS_NEAR=leaf:vertex[,leaf:vertex] prints that authored vertex
    // and every trace seed within 1e-3 of it.
    if let (Ok(spec), Some(trace)) = (std::env::var("PAIR1_SEEDS_NEAR"), trace) {
        for item in spec.split(',') {
            let mut parts = item.split(':');
            let (Some(Ok(leaf)), Some(Ok(vertex))) = (
                parts.next().map(str::parse::<usize>),
                parts.next().map(str::parse::<usize>),
            ) else {
                continue;
            };
            let Some(point) = run
                .leaves
                .get(leaf)
                .and_then(|solid| solid.boundary().vertices().get(vertex).copied())
            else {
                continue;
            };
            eprintln!("PAIR-1 vertex L{leaf}v{vertex} at {point:?}");
            for seed in &trace.seeds {
                let d = ((seed.model[0] - point[0]).powi(2)
                    + (seed.model[1] - point[1]).powi(2)
                    + (seed.model[2] - point[2]).powi(2))
                .sqrt();
                if d <= 1.0e-3 {
                    eprintln!(
                        "PAIR-1 seed near L{leaf}v{vertex} d={d:.3e} id=({},{},{},{},{},{}) tau={:.6e} faces={:?} other={:?}",
                        seed.id.edge_leaf,
                        seed.id.edge_lo,
                        seed.id.edge_hi,
                        seed.id.other_leaf,
                        seed.id.other_face,
                        seed.id.root,
                        seed.tau,
                        seed.uv_incident
                            .iter()
                            .map(|(key, _)| *key)
                            .collect::<Vec<_>>(),
                        (seed.id.other_leaf, seed.id.other_face)
                    );
                }
            }
        }
    }
    // PAIR1_SEED_EDGES=leaf:v,v,v prints every seed on an edge of that leaf
    // between two of the listed vertices, and PAIR1_SEED_INDEX=i,j prints
    // seeds by index (a shared seed id's low bits are its root index).
    if let (Ok(spec), Some(trace)) = (std::env::var("PAIR1_SEED_EDGES"), trace) {
        let mut parts = spec.split(':');
        if let (Some(Ok(leaf)), Some(list)) = (parts.next().map(str::parse::<usize>), parts.next())
        {
            let wanted: Vec<usize> = list.split(',').filter_map(|v| v.parse().ok()).collect();
            for (index, seed) in trace.seeds.iter().enumerate() {
                if seed.id.edge_leaf == leaf
                    && wanted.contains(&seed.id.edge_lo)
                    && wanted.contains(&seed.id.edge_hi)
                {
                    eprintln!(
                        "PAIR-1 seed edge #{index} id=({},{},{},{},{},{}) tau={:.9e} model={:?} faces={:?}",
                        seed.id.edge_leaf,
                        seed.id.edge_lo,
                        seed.id.edge_hi,
                        seed.id.other_leaf,
                        seed.id.other_face,
                        seed.id.root,
                        seed.tau,
                        seed.model,
                        seed.uv_incident
                            .iter()
                            .map(|(key, uv)| (*key, *uv))
                            .collect::<Vec<_>>()
                    );
                }
            }
        }
    }
    if let (Ok(spec), Some(trace)) = (std::env::var("PAIR1_SEED_INDEX"), trace) {
        for index in spec.split(',').filter_map(|v| v.parse::<usize>().ok()) {
            if let Some(seed) = trace.seeds.get(index) {
                eprintln!(
                    "PAIR-1 seed index #{index} id=({},{},{},{},{},{}) tau={:.9e} model={:?} faces={:?} other_uv={:?}",
                    seed.id.edge_leaf,
                    seed.id.edge_lo,
                    seed.id.edge_hi,
                    seed.id.other_leaf,
                    seed.id.other_face,
                    seed.id.root,
                    seed.tau,
                    seed.model,
                    seed.uv_incident
                        .iter()
                        .map(|(key, uv)| (*key, *uv))
                        .collect::<Vec<_>>(),
                    seed.uv_other
                );
            }
        }
    }
    if let (Ok(spec), Some(trace)) = (std::env::var("PAIR1_ARC"), trace) {
        let wanted: Vec<usize> = spec
            .split(',')
            .filter_map(|item| item.parse().ok())
            .collect();
        {
            for (index, arc) in trace
                .arcs
                .iter()
                .enumerate()
                .filter(|(index, _)| wanted.contains(index))
            {
                eprintln!(
                    "PAIR-1 arc {index} pair={:?} start={:?} end={:?} stop={} left={:?} right={:?}",
                    arc.pair, arc.start, arc.end, arc.stop, arc.left_points, arc.right_points
                );
            }
        }
    }
    if let Some(detail) = &run.detail {
        let cut: String = detail.chars().take(2000).collect();
        eprintln!("PAIR-1 refusal {name}: {cut}");
        if let (Some(fragments), Some(pair)) = (&run.fragments, conflict_pair(detail)) {
            for line in parity_cycle_witness(fragments, pair) {
                eprintln!("PAIR-1 cycle {line}");
            }
            for line in conflict_face_dump(fragments, trace, pair) {
                eprintln!("PAIR-1 face {line}");
            }
        }
    }
    for line in &summary {
        eprintln!("PAIR-1 summary {line}");
    }
}

#[test]
#[ignore = "measurement tier: writes loop/geomap/cap1/chorded_rim.csv"]
fn cap1_chorded_rim_measure() {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("loop/geomap/cap1");
    std::fs::create_dir_all(&directory).expect("the cap1 geomap directory");
    let mut text = String::from("fixture,loft,end,a,b,sag\n");
    for name in CAP1_FIXTURES {
        let tree = fixture(name);
        let csg = csg::normalize_tree(&tree).expect("the fixture normalizes");
        let leaves = cap1_leaves(&csg).expect("the fixture reaches R1");
        let records = chorded_rim_records(&leaves);
        for (leaf, end, a, b, sag) in &records {
            text.push_str(&format!("{name},{leaf},{end},{a},{b},{sag:.17e}\n"));
        }
        eprintln!(
            "CAP-1 chorded rim fixture {name}: leaves={} chorded={}",
            leaves.len(),
            records.len()
        );
    }
    let tag = std::env::var("CAP1_TAG").unwrap_or_default();
    let suffix = if tag.is_empty() {
        String::new()
    } else {
        format!("_{tag}")
    };
    let path = directory.join(format!("chorded_rim{suffix}.csv"));
    std::fs::write(&path, &text).expect("the chorded-rim measurement writes");
    eprintln!("CAP-1 chorded rim wrote {}", path.display());

    let mut rows = String::from("row,leaf,end,a,b,sag\n");
    for name in [
        "f1/grown/headrest_shoulder_skin",
        "f1/ladder/02_rim_bead",
        "f1/ladder/07_wb_upper_aft",
        "f1/track_rod_left",
    ] {
        let spec = population()
            .into_iter()
            .find(|spec| spec.name == name)
            .expect("the target row is in the population");
        let csg = csg::normalize_tree(&spec.tree).expect("the target row normalizes");
        let leaves = cap1_leaves(&csg).expect("the target row reaches R1");
        let records = chorded_rim_records(&leaves);
        for (leaf, end, a, b, sag) in &records {
            rows.push_str(&format!("{name},{leaf},{end},{a},{b},{sag:.17e}\n"));
        }
        eprintln!(
            "CAP-1 chorded rim row {name}: leaves={} chorded={}",
            leaves.len(),
            records.len()
        );
    }
    let row_path = directory.join(format!("chorded_row_edges{suffix}.csv"));
    std::fs::write(&row_path, &rows).expect("the chorded-row measurement writes");
    eprintln!("CAP-1 chorded rows wrote {}", row_path.display());
}

#[test]
#[ignore = "measurement tier: writes loop/geomap/cap1/local_crossings__<tag>__<row>.csv"]
fn cap1_local_crossings_measure() {
    let name = std::env::var("PATHFIX_ROW")
        .or_else(|_| std::env::var("CAP1_ROW"))
        .expect("CAP-1 local crossings needs PATHFIX_ROW or CAP1_ROW");
    let tag = std::env::var("CAP1_TAG").unwrap_or_default();
    let suffix = if tag.is_empty() {
        String::new()
    } else {
        format!("_{tag}")
    };
    let spec = population()
        .into_iter()
        .find(|spec| spec.name == name)
        .expect("the row is in the population");
    let csg = csg::normalize_tree(&spec.tree).expect("the row normalizes");
    let run = run_csg_with_trace(&csg, false, false).expect("the row reaches R1");
    let row = measure_run(spec.name, &run);
    let contacts = run.contacts.as_ref().expect("the row reaches R2");
    let text = pathfix_local_crossings_csv(&row.unpaired, &run.leaves, contacts);
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("loop/geomap/cap1");
    std::fs::create_dir_all(&directory).expect("the cap1 geomap directory");
    let path = directory.join(format!(
        "local_crossings__{tag}__{}.csv",
        name.replace('/', "__")
    ));
    std::fs::write(&path, &text).expect("the local-crossings measurement writes");

    let faces: usize = run
        .leaves
        .iter()
        .map(|leaf| leaf.boundary().faces().len())
        .sum();
    let rows_path = directory.join(format!("rows{suffix}.csv"));
    let fresh = !rows_path.exists();
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&rows_path)
        .expect("the cap1 row log opens");
    use std::io::Write as _;
    if fresh {
        writeln!(
            file,
            "row,stage,leaves,faces,excluded,singular,graded,cells,unpaired"
        )
        .expect("the cap1 row header writes");
    }
    writeln!(
        file,
        "{name},{},{},{faces},{},{},{},{},{}",
        row.stage,
        row.leaves,
        row.excluded_count,
        row.singular_count,
        row.graded_count,
        row.cells.len(),
        row.unpaired.len()
    )
    .expect("the cap1 row writes");
    eprintln!(
        "CAP-1 local crossings {name}: stage={} faces={faces} unpaired={} wrote {}",
        row.stage,
        row.unpaired.len(),
        path.display()
    );
}

#[test]
#[ignore = "measurement tier: emits loop/geomap/flow1"]
fn flow1_measure() {
    let rows = measure().expect("the population reaches the measurement");
    let determinism = if std::env::var("FLOW1_ONLY").is_ok() {
        json!({"status": "skipped_for_subset"})
    } else {
        determinism_check().expect("two runs of two rows are byte-identical")
    };
    let paths = write_outputs(&rows, &determinism);
    for path in &paths {
        eprintln!("FLOW-1 wrote {}", path.display());
    }
    if std::env::var("FLOW1_ONLY").is_err() {
        if let Err(message) = check_reconciliation(&rows) {
            panic!("{message}");
        }
    }
}

#[test]
#[ignore = "measurement tier: writes loop/geomap/pathfix1/unpaired.csv"]
fn pathfix_unpaired_measure() {
    let spec = population()
        .into_iter()
        .find(|spec| spec.name == "f1/ladder/02_rim_bead")
        .expect("the rim bead row is in the population");
    let csg = csg::normalize_tree(&spec.tree).expect("the rim bead row normalizes");
    let run = run_csg(&csg, false).expect("the rim bead row reaches R1");
    let row = measure_run(spec.name, &run);
    let contacts = run.contacts.as_ref().expect("the row reaches R2");
    let text = pathfix_unpaired_csv(&row.unpaired, &run.leaves, contacts);
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("loop/geomap/pathfix1");
    std::fs::create_dir_all(&directory).expect("the pathfix1 geomap directory");
    let path = directory.join("unpaired.csv");
    std::fs::write(&path, &text).expect("the unpaired measurement writes");
    eprintln!(
        "PATHFIX-1 unpaired: rows={} wrote {}",
        row.unpaired.len(),
        path.display()
    );
}

#[test]
#[ignore = "measurement tier: writes loop/geomap/pathfix1/spoke_crossings.csv"]
fn pathfix_spoke_crossings_measure() {
    let spec = population()
        .into_iter()
        .find(|spec| spec.name == "f1/ladder/02_rim_bead")
        .expect("the rim bead row is in the population");
    let csg = csg::normalize_tree(&spec.tree).expect("the rim bead row normalizes");
    let run = run_csg(&csg, false).expect("the rim bead row reaches R1");
    let row = measure_run(spec.name, &run);
    let contacts = run.contacts.as_ref().expect("the row reaches R2");
    let text =
        pathfix_spoke_crossings_csv(&row.unpaired, &run.leaves, contacts, run.trace.as_ref());
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("loop/geomap/pathfix1");
    std::fs::create_dir_all(&directory).expect("the pathfix1 geomap directory");
    let path = directory.join("spoke_crossings.csv");
    std::fs::write(&path, &text).expect("the spoke-crossings measurement writes");
    if let Some(trace) = run.trace.as_ref() {
        let mut seeds = String::from(
            "edge_leaf,edge_lo,edge_hi,other_leaf,other_face,root,tau,model_x,model_y,model_z,uv_incident,uv_other\n",
        );
        for seed in &trace.seeds {
            let incident = seed
                .uv_incident
                .iter()
                .map(|((leaf, face), uv)| format!("{leaf}:{face}@{}:{}", uv[0], uv[1]))
                .collect::<Vec<_>>()
                .join(";");
            seeds.push_str(&format!(
                "{},{},{},{},{},{},{:.17e},{:.17e},{:.17e},{:.17e},{},{}:{}\n",
                seed.id.edge_leaf,
                seed.id.edge_lo,
                seed.id.edge_hi,
                seed.id.other_leaf,
                seed.id.other_face,
                seed.id.root,
                seed.tau,
                seed.model[0],
                seed.model[1],
                seed.model[2],
                incident,
                seed.uv_other[0],
                seed.uv_other[1],
            ));
        }
        let seed_path = directory.join("spoke_seeds.csv");
        std::fs::write(&seed_path, &seeds).expect("the spoke-seed measurement writes");
    }
    eprintln!(
        "PATHFIX-1 spoke crossings: rows={} wrote {}",
        row.unpaired.len(),
        path.display()
    );
}

#[test]
#[ignore = "measurement tier: writes loop/geomap/pathfix1/local_crossings.csv"]
fn pathfix_local_crossings_measure() {
    let wanted = std::env::var("PATHFIX_ROW").ok();
    let name = wanted.as_deref().unwrap_or("f1/ladder/02_rim_bead");
    let spec = population()
        .into_iter()
        .find(|spec| spec.name == name)
        .expect("the row is in the population");
    let csg = csg::normalize_tree(&spec.tree).expect("the row normalizes");
    let run = run_csg_with_trace(&csg, false, false).expect("the row reaches R1");
    let row = measure_run(spec.name, &run);
    let contacts = run.contacts.as_ref().expect("the row reaches R2");
    let text = pathfix_local_crossings_csv(&row.unpaired, &run.leaves, contacts);
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("loop/geomap/pathfix1");
    std::fs::create_dir_all(&directory).expect("the pathfix1 geomap directory");
    let path = match wanted.as_deref() {
        Some(row) => directory.join(format!("local_crossings__{}.csv", row.replace('/', "__"))),
        None => directory.join("local_crossings.csv"),
    };
    std::fs::write(&path, &text).expect("the local-crossings measurement writes");
    eprintln!(
        "PATHFIX-1 local crossings: unpaired={} wrote {}",
        row.unpaired.len(),
        path.display()
    );
}

#[test]
#[ignore = "measurement tier: two full runs of two rows"]
fn flow1_determinism_two_rows() {
    let result = determinism_check().expect("two runs of two rows are byte-identical");
    eprintln!("FLOW-1 determinism {result}");
}

#[test]
fn the_enclosure_rule_is_the_r2_inclusive_aabb() {
    // H-3: synthetic unit boxes, not model coordinates.
    let a = [[0.0_f64, 0.0, 0.0], [1.0, 1.0, 1.0]]; // H-3
    let b = [[1.0_f64, 0.0, 0.0], [2.0, 1.0, 1.0]]; // H-3
    let c = [[1.0_f64 + 1.0e-9, 0.0, 0.0], [2.0, 1.0, 1.0]]; // H-3
    assert!(boxes_touch(a, b), "touching on the x face counts");
    assert!(!boxes_touch(a, c), "a positive gap is disjoint");
}

/// The `(left, right, cell)` of a `T3 cycle conflict` refusal detail.
fn conflict_pair(detail: &str) -> Option<(usize, usize, (u64, u64))> {
    let rest = detail.split("fragments ").nth(1)?;
    let mut words = rest.split_whitespace();
    let left = words.next()?.parse().ok()?;
    words.next()?;
    let right = words.next()?.trim_end_matches(':').parse().ok()?;
    let cell = rest.split("1-cell (").nth(1)?;
    let mut ids = cell.split(|c| c == ',' || c == ')');
    let a = ids.next()?.trim().parse().ok()?;
    let b = ids.next()?.trim().parse().ok()?;
    Some((left, right, (a, b)))
}

/// Decodes a vertex identity for the witness print.
fn id_label(id: u64) -> String {
    let tag = id >> 60;
    match tag {
        2 => {
            let low = id & ((1u64 << 60) - 1);
            format!(
                "L{}f{}v{}",
                low >> 40,
                (low >> 20) & ((1 << 20) - 1),
                low & ((1 << 20) - 1)
            )
        }
        4 => format!("S{}", id & ((1u64 << 60) - 1)),
        5 => format!("SA{}", id & ((1u64 << 60) - 1)),
        _ => format!("A{id}"),
    }
}

/// The shortest fragment cycle closed by the conflicting 1-cell, rebuilt from
/// the public fragment geometry exactly as `fragment_graph` pairs uses (same
/// owner, two uses). Each line is one edge with its kind and partner; the last
/// line is the flip parity per partner leaf around the cycle. An odd parity
/// for a bit both ends carry is the contradiction R4 reports.
fn parity_cycle_witness(
    fragments: &Fragments,
    (left, right, cell): (usize, usize, (u64, u64)),
) -> Vec<String> {
    use std::collections::VecDeque;
    let list = fragments.fragments();
    let mut uses: BTreeMap<(usize, u64, u64), Vec<(usize, bool, Option<usize>)>> = BTreeMap::new();
    let mut faces = vec![(usize::MAX, usize::MAX); list.len()];
    for (index, fragment) in list.iter().enumerate() {
        let Some(geometry) = fragment.geometry() else {
            continue;
        };
        let owner = geometry.provenance().leaf();
        faces[index] = (owner, geometry.provenance().face() as usize);
        for (((from, to), source), partner) in geometry
            .edges()
            .into_iter()
            .zip(geometry.edge_sources().iter())
            .zip(geometry.edge_partners().iter().copied())
        {
            if from == to {
                continue;
            }
            let key = (owner, from.min(to), from.max(to));
            let trace = format!("{source:?}").contains("Trace");
            uses.entry(key).or_default().push((index, trace, partner));
        }
    }
    let mut adjacency: Vec<Vec<(usize, bool, Option<usize>, (u64, u64))>> =
        vec![Vec::new(); list.len()];
    for ((_, a, b), members) in &uses {
        if members.len() != 2 || members[0].0 == members[1].0 {
            continue;
        }
        let trace = members[0].1 || members[1].1;
        let partner = match (members[0].2, members[1].2) {
            (Some(x), Some(y)) if x == y => Some(x),
            (Some(_), Some(_)) => None,
            (x, y) => x.or(y),
        };
        let (p, q) = (members[0].0, members[1].0);
        adjacency[p].push((q, trace, partner, (*a, *b)));
        adjacency[q].push((p, trace, partner, (*a, *b)));
    }
    let skip = (cell.0.min(cell.1), cell.0.max(cell.1));
    let mut previous: Vec<Option<(usize, bool, Option<usize>, (u64, u64))>> =
        vec![None; list.len()];
    let mut seen = vec![false; list.len()];
    let mut queue = VecDeque::from([right]);
    seen[right] = true;
    while let Some(node) = queue.pop_front() {
        if node == left {
            break;
        }
        for &(next, trace, partner, key) in &adjacency[node] {
            if key == skip && ((node == right && next == left) || (node == left && next == right)) {
                continue;
            }
            if !seen[next] {
                seen[next] = true;
                previous[next] = Some((node, trace, partner, key));
                queue.push_back(next);
            }
        }
    }
    let mut lines = Vec::new();
    let direct = adjacency[left]
        .iter()
        .filter(|edge| edge.0 == right && edge.3 == skip)
        .map(|edge| (edge.1, edge.2))
        .next();
    lines.push(format!(
        "closing edge {left}(L{}f{}) -- {right}(L{}f{}) cell {}-{} trace={:?} partner={:?}",
        faces[left].0,
        faces[left].1,
        faces[right].0,
        faces[right].1,
        id_label(skip.0),
        id_label(skip.1),
        direct.map(|d| d.0),
        direct.and_then(|d| d.1)
    ));
    if !seen[left] {
        lines.push("no other path: the conflict edge is a bridge".to_string());
        return lines;
    }
    let mut parity: BTreeMap<String, usize> = BTreeMap::new();
    if let Some((true, partner)) = direct {
        *parity.entry(format!("{partner:?}")).or_default() += 1;
    }
    let mut node = left;
    let mut steps = 0usize;
    while let Some((from, trace, partner, key)) = previous[node] {
        if trace {
            *parity.entry(format!("{partner:?}")).or_default() += 1;
        }
        if steps < 80 {
            lines.push(format!(
                "{node}(f{}) <- {from}(f{}) {} cell {}-{} partner={partner:?}",
                faces[node].1,
                faces[from].1,
                if trace { "TRACE" } else { "authored" },
                id_label(key.0),
                id_label(key.1)
            ));
        }
        steps += 1;
        node = from;
    }
    lines.push(format!(
        "cycle length {} flips per partner {parity:?}",
        steps + 1
    ));
    lines
}

/// The trace arcs on the conflicting face and the 1-cells of every fragment
/// of that face that touches the conflict cycle, for reading the conflict by hand.
fn conflict_face_dump(
    fragments: &Fragments,
    trace: Option<&TraceOutcome>,
    (left, _right, _cell): (usize, usize, (u64, u64)),
) -> Vec<String> {
    let list = fragments.fragments();
    let Some(geometry) = list.get(left).and_then(|f| f.geometry()) else {
        return Vec::new();
    };
    let leaf = geometry.provenance().leaf();
    let face = geometry.provenance().face();
    let mut lines = Vec::new();
    if let Some(trace) = trace {
        for (index, arc) in trace.arcs.iter().enumerate() {
            let side = if arc.pair.0 == (leaf, face) {
                Some((&arc.left_points, arc.pair.1))
            } else if arc.pair.1 == (leaf, face) {
                Some((&arc.right_points, arc.pair.0))
            } else {
                None
            };
            let Some((points, other)) = side else {
                continue;
            };
            let first = points.first().copied().unwrap_or([f64::NAN; 2]);
            let last = points.last().copied().unwrap_or([f64::NAN; 2]);
            if points.len() <= 12 {
                let text: Vec<String> = points
                    .iter()
                    .map(|p| format!("({:.9e},{:.9e})", p[0], p[1]))
                    .collect();
                lines.push(format!("arc {index} points {}", text.join(" ")));
            }
            lines.push(format!(
                "arc {index} other=L{}f{} n={} closed={} unmatched={} stop={} start={:?} end={:?} uv {:.9},{:.9} -> {:.9},{:.9}",
                other.0, other.1, points.len(), arc.closed, arc.unmatched, arc.stop,
                arc.start, arc.end, first[0], first[1], last[0], last[1]
            ));
        }
    }
    for (index, fragment) in list.iter().enumerate() {
        let Some(g) = fragment.geometry() else {
            continue;
        };
        if g.provenance().leaf() != leaf || g.provenance().face() != face {
            continue;
        }
        let cells: Vec<String> = g
            .edges()
            .into_iter()
            .zip(g.edge_sources().iter())
            .zip(g.edge_partners().iter())
            .map(|(((a, b), s), p)| {
                let tag = if format!("{s:?}").contains("Trace") {
                    "T"
                } else {
                    "a"
                };
                format!(
                    "{}>{}{tag}{}",
                    id_label(a),
                    id_label(b),
                    p.map(|p| p.to_string()).unwrap_or_default()
                )
            })
            .collect();
        lines.push(format!("fragment {index}: {}", cells.join(" ")));
    }
    lines
}

/// The R6 weld census over every trace 1-cell. R6 welds a vertex across
/// leaves only by a shared identity; an authored or LOCAL id is keyed by its
/// own leaf. A trace 1-cell on leaf A with partner B therefore closes in R6
/// only if leaf B carries the same undirected cell under the same two ids
/// and both ids are shared. Counts each miss by endpoint kinds, and names the
/// faces that carry the most misses.
fn trace_weld_census(fragments: &Fragments) -> Vec<String> {
    let shared = |id: u64| is_shared_identity(id);
    let mut cells: BTreeMap<usize, BTreeSet<(u64, u64)>> = BTreeMap::new();
    let mut traces: Vec<(usize, usize, u32, (u64, u64))> = Vec::new();
    for fragment in fragments.fragments() {
        let Some(g) = fragment.geometry() else {
            continue;
        };
        let leaf = g.provenance().leaf();
        for (((a, b), source), partner) in g
            .edges()
            .into_iter()
            .zip(g.edge_sources().iter())
            .zip(g.edge_partners().iter().copied())
        {
            let key = (a.min(b), a.max(b));
            cells.entry(leaf).or_default().insert(key);
            if format!("{source:?}").contains("Trace") {
                if let Some(partner) = partner {
                    traces.push((leaf, partner, g.provenance().face(), key));
                }
            }
        }
    }
    let kind = |id: u64| match id >> 60 {
        2 => "LOCAL",
        4 => "SHARED",
        5 => "ARC",
        _ => "AUTHORED",
    };
    let mut total = 0usize;
    let mut welded = 0usize;
    let mut misses: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_face: BTreeMap<(usize, u32), usize> = BTreeMap::new();
    let mut seen: BTreeSet<(usize, (u64, u64))> = BTreeSet::new();
    let mut missed: Vec<(usize, usize, u32, (u64, u64))> = Vec::new();
    let mut arc_arc: Vec<String> = Vec::new();
    for (leaf, partner, face, key) in traces {
        if !seen.insert((leaf, key)) {
            continue;
        }
        total += 1;
        let both_shared = shared(key.0) && shared(key.1);
        let on_partner = cells.get(&partner).is_some_and(|set| set.contains(&key));
        if both_shared && on_partner {
            welded += 1;
            continue;
        }
        let mut kinds = [kind(key.0), kind(key.1)];
        kinds.sort();
        let label = format!(
            "{}-{} {}",
            kinds[0],
            kinds[1],
            if on_partner {
                "on_partner"
            } else {
                "absent_on_partner"
            }
        );
        *misses.entry(label).or_default() += 1;
        *by_face.entry((leaf, face)).or_default() += 1;
        missed.push((leaf, partner, face, key));
        if kinds == ["ARC", "ARC"] {
            let partner_has = |id: u64| {
                cells
                    .get(&partner)
                    .is_some_and(|set| set.iter().any(|c| c.0 == id || c.1 == id))
            };
            arc_arc.push(format!(
                "arcarc L{leaf}f{face} {}({}) - {}({}) partner L{partner}",
                id_label(key.0),
                partner_has(key.0),
                id_label(key.1),
                partner_has(key.1)
            ));
        }
    }
    // For each LOCAL endpoint of a miss: the nearest vertex on the partner
    // leaf, its kind and distance (is the partner splitting there too?).
    let mut coords: BTreeMap<usize, Vec<([f64; 3], u64)>> = BTreeMap::new();
    let mut own: BTreeMap<(usize, u64), [f64; 3]> = BTreeMap::new();
    for fragment in fragments.fragments() {
        let Some(g) = fragment.geometry() else {
            continue;
        };
        let leaf = g.provenance().leaf();
        for (point, id) in g.vertices().iter().zip(g.ids().iter()) {
            coords.entry(leaf).or_default().push((*point, *id));
            own.insert((leaf, *id), *point);
        }
    }
    let mut probes: Vec<String> = Vec::new();
    for (leaf, partner, face, key) in &missed {
        for id in [key.0, key.1] {
            if id >> 60 != 2 || probes.len() >= 25 {
                continue;
            }
            let Some(point) = own.get(&(*leaf, id)) else {
                continue;
            };
            let mut best = (f64::INFINITY, 0u64);
            for (q, qid) in coords.get(partner).into_iter().flatten() {
                let d = ((q[0] - point[0]).powi(2)
                    + (q[1] - point[1]).powi(2)
                    + (q[2] - point[2]).powi(2))
                .sqrt();
                if d < best.0 {
                    best = (d, *qid);
                }
            }
            probes.push(format!(
                "probe L{leaf}f{face} {} -> partner L{partner} nearest {} d={:.3e} at {:?}",
                id_label(id),
                id_label(best.1),
                best.0,
                point
            ));
        }
    }
    let mut lines = vec![format!(
        "trace_cells={total} welded={welded} unwelded={}",
        total - welded
    )];
    lines.extend(probes);
    lines.extend(arc_arc);
    for (label, count) in &misses {
        lines.push(format!("miss {label} = {count}"));
    }
    let mut faces: Vec<((usize, u32), usize)> = by_face.into_iter().collect();
    faces.sort_by(|a, b| b.1.cmp(&a.1));
    let top: Vec<String> = faces
        .iter()
        .take(12)
        .map(|((leaf, face), count)| format!("L{leaf}f{face}:{count}"))
        .collect();
    lines.push(format!("faces {} top {}", faces.len(), top.join(" ")));
    lines
}

/// One line per trace arc whose pair satisfies `wanted`.
fn trace_arc_lines(
    trace: &TraceOutcome,
    wanted: impl Fn(&((usize, u32), (usize, u32))) -> bool,
) -> Vec<String> {
    trace
        .arcs
        .iter()
        .enumerate()
        .filter(|(_, arc)| wanted(&arc.pair))
        .map(|(index, arc)| {
            let ends = |points: &Vec<[f64; 2]>| {
                let first = points.first().copied().unwrap_or([f64::NAN; 2]);
                let last = points.last().copied().unwrap_or([f64::NAN; 2]);
                format!("({:.9},{:.9})->({:.9},{:.9})", first[0], first[1], last[0], last[1])
            };
            format!(
                "arc {index} pair={:?} n={} closed={} unmatched={} stop={} start={:?} end={:?} left {} right {}",
                arc.pair,
                arc.left_points.len(),
                arc.closed,
                arc.unmatched,
                arc.stop,
                arc.start.map(|s| (s.edge_leaf, s.edge_lo, s.edge_hi, s.other_leaf, s.other_face, s.root)),
                arc.end.map(|s| (s.edge_leaf, s.edge_lo, s.edge_hi, s.other_leaf, s.other_face, s.root)),
                ends(&arc.left_points),
                ends(&arc.right_points)
            )
        })
        .collect()
}
