//! COVER-1: cover termination for a proven non-contacting face.
//!
//! The synthetic cases prove the strict predicate: an excluded face whose
//! every touching pair is `Refused` (or there is no pair), with no trace arc
//! and a unanimous point answer, is decided whole `FloatDecided` from its
//! authored loop/ids. A certified pair, a search-budget pair, or a sample in
//! the other leaf's boundary band keeps the typed `cover_complete` refusal.
//! The measurement tier runs the primary rows and the cut.
//!
//! ```console
//! cargo test --profile quick -p truck123d --test cover1 -- --nocapture
//! cargo test --profile quick -p truck123d --test cover1 -- --ignored --nocapture
//! ```

#![deny(clippy::unwrap_used)]

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Instant;

use serde_json::{json, Value};
use truck123d::test_internals::csg::{self, Csg};
use truck123d::test_internals::leaf;
use truck123d::{BooleanNode, ModeValue, TreeNode};
use truck_epistemics::realize::CauseInfo;
use truck_epistemics::P2Grade;
use truck_shapeops::boolean::contact::nary_contact;
use truck_shapeops::boolean::cover_term::whole_face_fragments;
use truck_shapeops::boolean::nary::{
    upgrade_contacts, CarrierClass, CertifiedTraceChain, Contacts, ExcludedLeaf,
    ExhaustivenessTier, FacePairContact, FaceRef, IntersectionCover, LeafBoundary, LeafSolid,
    PairOutcome, RegularChart, RegularLeaf, TraceFailure, UniquenessWitness,
};
use truck_shapeops::boolean::nclassify::nary_classify;
use truck_shapeops::boolean::nsplit::nary_split;

// ---------------------------------------------------------------------------
// Synthetic whole-face fixtures.
// ---------------------------------------------------------------------------

const BOX_QUADS: [[usize; 4]; 6] = [
    [0, 3, 2, 1],
    [4, 5, 6, 7],
    [0, 1, 5, 4],
    [1, 2, 6, 5],
    [2, 3, 7, 6],
    [3, 0, 4, 7],
];

fn corners(lo: [f64; 3], hi: [f64; 3]) -> Vec<[f64; 3]> {
    vec![
        [lo[0], lo[1], lo[2]],
        [hi[0], lo[1], lo[2]],
        [hi[0], hi[1], lo[2]],
        [lo[0], hi[1], lo[2]],
        [lo[0], lo[1], hi[2]],
        [hi[0], lo[1], hi[2]],
        [hi[0], hi[1], hi[2]],
        [lo[0], hi[1], hi[2]],
    ]
}

fn box_faces() -> Vec<(Vec<usize>, Vec<CarrierClass>)> {
    BOX_QUADS
        .iter()
        .map(|quad| (quad.to_vec(), vec![CarrierClass::Line; 4]))
        .collect()
}

fn box_leaf(witness: u64, lo: [f64; 3], hi: [f64; 3]) -> LeafSolid {
    let boundary = LeafBoundary::from_parts(corners(lo, hi), box_faces())
        .expect("the synthetic box is closed and oriented");
    LeafSolid::from_boundary(witness, boundary)
}

fn chart() -> RegularChart {
    let existence = UniquenessWitness::certified([0.0; 3], [1.0; 3], 0.5)
        .expect("the synthetic chart witness is well formed");
    RegularChart::from_parts(0, (1.0, 2.0), existence, Vec::new())
        .expect("the synthetic chart is non-singular")
}

/// The whole-face regular cells of one leaf, skipping the excluded face.
fn whole_face_cells(leaf_index: usize, leaf: &LeafSolid, skip_face: u32) -> Vec<RegularLeaf> {
    let boundary = leaf.boundary();
    let ids: Vec<u64> = (0..boundary.vertices().len() as u64).collect();
    let mut cells = Vec::new();
    for (face_index, face) in boundary.faces().iter().enumerate() {
        if face_index as u32 == skip_face {
            continue;
        }
        let cell = RegularLeaf::certified(
            leaf_index,
            face_index as u32,
            0,
            boundary.vertices().to_vec(),
            vec![face.loop_().to_vec()],
            ids.clone(),
            chart(),
        )
        .expect("the whole authored face is a regular cell");
        cells.push(cell);
    }
    cells
}

fn excluded(leaf: usize, face: u32, detail: &str) -> ExcludedLeaf {
    ExcludedLeaf::new(
        leaf,
        face,
        TraceFailure::new(
            "R2-contact",
            format!("cover leaf {leaf} face {face}: {detail}"),
        ),
    )
}

/// A one-excluded-face cover over `leaves`.
fn contacts_with(
    leaves: &[LeafSolid],
    excluded_leaf: usize,
    excluded_face: u32,
    detail: &str,
    pairs: Vec<FacePairContact>,
) -> Contacts {
    let mut regular = Vec::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        if leaf_index == excluded_leaf {
            regular.extend(whole_face_cells(leaf_index, leaf, excluded_face));
        }
    }
    let cover = IntersectionCover::from_parts(
        regular,
        vec![excluded(excluded_leaf, excluded_face, detail)],
        Vec::new(),
        ExhaustivenessTier::Incomplete,
    );
    Contacts::from_parts(pairs, cover)
}

fn decided_fragments(
    fragments: &truck_shapeops::boolean::select::Fragments,
) -> Vec<&truck_shapeops::boolean::select::Fragment> {
    fragments
        .fragments()
        .iter()
        .filter(|fragment| matches!(fragment.grade(), P2Grade::FloatDecided))
        .collect()
}

// ---------------------------------------------------------------------------
// The strict predicate.
// ---------------------------------------------------------------------------

#[test]
fn an_outside_whole_face_is_decided_float_from_its_authored_identity() {
    let leaves = vec![
        box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]), // H-3: box corner
        box_leaf(1, [10.0, 10.0, 10.0], [11.0, 11.0, 11.0]), // H-3: disjoint corner
    ];
    let contacts = contacts_with(&leaves, 0, 0, "no_arcs", Vec::new());
    let fragments = nary_split(&leaves, &contacts).expect("an outside whole face decides");

    let decided = decided_fragments(&fragments);
    assert_eq!(decided.len(), 1, "one whole-face FloatDecided fragment");
    let geometry = decided[0]
        .geometry()
        .expect("the whole face carries geometry");
    assert_eq!(geometry.provenance().leaf(), 0);
    assert_eq!(geometry.provenance().face(), 0);

    let authored = leaves[0].boundary().faces()[0].loop_();
    let expected_ids: Vec<u64> = authored.iter().map(|&vertex| vertex as u64).collect();
    assert_eq!(geometry.ids(), expected_ids.as_slice(), "authored ids");
    assert_eq!(
        geometry.loops(),
        [(0..authored.len()).collect::<Vec<usize>>()].as_slice(),
        "the loop indexes the authored vertices in authored order"
    );
    for (id, vertex) in geometry.ids().iter().zip(geometry.vertices()) {
        let expected = leaves[0].boundary().vertices()[*id as usize];
        assert_eq!(
            vertex.map(f64::to_bits),
            expected.map(f64::to_bits),
            "authored coordinate bits"
        );
    }

    let cover = fragments.cover().expect("the cover travels with the split");
    assert_eq!(
        cover.tier(),
        ExhaustivenessTier::Incomplete,
        "cover stays honest"
    );
    let records = cover.whole_face_decisions();
    assert_eq!(records.len(), 1);
    assert_eq!((records[0].leaf(), records[0].face()), (0, 0));
    assert_eq!(records[0].cause(), "no_arcs");
    assert_eq!(records[0].votes(), [Some(false), Some(false), Some(false)]);
    assert!(!records[0].answer(), "the face is outside the other leaf");
    assert!(matches!(records[0].grade(), P2Grade::FloatDecided));
}

#[test]
fn an_inside_whole_face_is_decided_float_from_its_authored_identity() {
    let leaves = vec![
        box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]), // H-3: box corner
        // Asymmetric so the sample is off every fan diagonal (0.5, 0.5, 0).
        box_leaf(1, [-1.3, -1.7, -1.1], [2.1, 2.3, 2.5]), // H-3: enclosing corner
    ];
    let contacts = contacts_with(&leaves, 0, 0, "no_arcs", Vec::new());
    let fragments = nary_split(&leaves, &contacts).expect("an inside whole face decides");

    let decided = decided_fragments(&fragments);
    assert_eq!(decided.len(), 1);
    assert_eq!(
        decided[0].geometry().expect("geometry").provenance().face(),
        0
    );

    let cover = fragments.cover().expect("cover");
    let records = cover.whole_face_decisions();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].votes(), [Some(true), Some(true), Some(true)]);
    assert!(records[0].answer(), "the face is inside the other leaf");
}

#[test]
fn a_certified_contact_with_no_arc_still_refuses_cover_complete() {
    let leaves = vec![
        box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]), // H-3: box corner
        box_leaf(1, [0.5, -1.0, -1.0], [2.0, 2.0, 2.0]), // H-3: crossing corner
    ];
    let pair = FacePairContact::new(
        FaceRef::new(0, 0),
        FaceRef::new(1, 0),
        PairOutcome::Certified(CertifiedTraceChain::from_charts(vec![chart()])),
    );
    let contacts = contacts_with(&leaves, 0, 0, "no_arcs", vec![pair]);

    assert!(
        whole_face_fragments(&leaves, &contacts).is_empty(),
        "a certified contact is a trace failure, not a whole-face decision"
    );
    let cause = nary_split(&leaves, &contacts).expect_err("a crossed face still refuses");
    assert_eq!(
        cause.evidence().predicate.as_deref(),
        Some("cover_complete"),
        "the typed refusal is unchanged"
    );
}

#[test]
fn a_search_budget_pair_still_refuses_and_names_the_cell() {
    let leaves = vec![
        box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]), // H-3: box corner
        box_leaf(1, [0.5, -1.0, -1.0], [2.0, 2.0, 2.0]), // H-3: crossing corner
    ];
    let pair = FacePairContact::new(
        FaceRef::new(0, 0),
        FaceRef::new(1, 0),
        PairOutcome::Unresolved(TraceFailure::new("R2-contact", "search budget exhausted")),
    );
    let contacts = contacts_with(&leaves, 0, 0, "carrier-refused", vec![pair]);

    assert!(
        whole_face_fragments(&leaves, &contacts).is_empty(),
        "a search-budget pair is an unknown, not a no-contact"
    );
    let cause = nary_split(&leaves, &contacts).expect_err("an unknown pair still refuses");
    assert_eq!(
        cause.evidence().predicate.as_deref(),
        Some("cover_complete")
    );
    let rendered = cause.evidence().causes.join("\n");
    assert!(
        rendered.contains("excluded leaf=0 faces=0:carrier-refused"),
        "{rendered}"
    );
}

#[test]
fn a_sample_in_the_boundary_band_refuses() {
    let leaves = vec![
        box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]), // H-3: box corner
        // The excluded face's centroid (0.5, 0.5, 0) lies on this box's z=0 face.
        box_leaf(1, [-1.0, -1.0, 0.0], [2.0, 2.0, 1.0]), // H-3: boundary-band corner
    ];
    let contacts = contacts_with(&leaves, 0, 0, "carrier-refused", Vec::new());

    assert!(
        whole_face_fragments(&leaves, &contacts).is_empty(),
        "a boundary-band sample has no unanimous answer"
    );
    let cause = nary_split(&leaves, &contacts).expect_err("a band sample still refuses");
    assert_eq!(
        cause.evidence().predicate.as_deref(),
        Some("cover_complete")
    );
}

#[test]
fn the_whole_face_record_is_deterministic() {
    let leaves = vec![
        box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]), // H-3: box corner
        box_leaf(1, [10.0, 10.0, 10.0], [11.0, 11.0, 11.0]), // H-3: disjoint corner
    ];
    let contacts = contacts_with(&leaves, 0, 2, "no_arcs", Vec::new());
    let first = nary_split(&leaves, &contacts).expect("first run decides");
    let second = nary_split(&leaves, &contacts).expect("second run decides");
    assert_eq!(
        format!("{first:?}"),
        format!("{second:?}"),
        "two runs are byte-identical"
    );
    let records = first.cover().expect("cover").whole_face_decisions();
    assert_eq!(records.len(), 1, "the record is deterministic");
}

// ---------------------------------------------------------------------------
// Real rows: the measurement tier.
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

fn cut() -> TreeNode {
    boolean(
        ModeValue::Subtract,
        fixture("mono_skin.json"),
        fixture("mono_cavity.json"),
    )
}

fn ladder(through: usize) -> TreeNode {
    const BODIES: [&str; 17] = [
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
    let mut tree = cut();
    for body in BODIES.iter().take(through) {
        tree = boolean(
            ModeValue::Add,
            tree,
            fixture(&format!("mono_downstream/{body}.json")),
        );
    }
    tree
}

fn collect_uninterned(csg: &Csg, out: &mut Vec<LeafSolid>) -> Result<(), String> {
    match csg {
        Csg::Leaf { recipe, place, .. } => {
            out.push(leaf::build_leaf(recipe, place).map_err(|cause| format!("{cause:?}"))?);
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

fn row_leaves(tree: &TreeNode) -> Result<(Vec<LeafSolid>, Contacts), String> {
    let csg = csg::normalize_tree(tree).map_err(|not_built| not_built.link().to_string())?;
    let mut raw = Vec::new();
    collect_uninterned(&csg, &mut raw)?;
    let mut seen = BTreeSet::new();
    let leaves: Vec<LeafSolid> = raw
        .into_iter()
        .filter(|leaf| seen.insert(leaf.witness()))
        .collect();
    let contacts = nary_contact(&leaves).map_err(|cause| format!("{cause:?}"))?;
    let upgraded = upgrade_contacts(&leaves, &contacts);
    Ok((leaves, upgraded))
}

/// R3/R4 over the row's leaves, plus COVER-1's decided-cell count.
fn measure_row(name: &str, tree: &TreeNode) -> Value {
    let started = Instant::now();
    let (leaves, contacts) = match row_leaves(tree) {
        Ok(pair) => pair,
        Err(detail) => {
            return json!({
                "row": name,
                "stage": "R2-contact",
                "decided_whole": 0,
                "detail": detail,
            });
        }
    };
    let decisions = whole_face_fragments(&leaves, &contacts);
    let mut decided = Vec::new();
    for (record, _) in &decisions {
        decided.push(json!({
            "leaf": record.leaf(),
            "face": record.face(),
            "cause": record.cause(),
            "sample": record.sample(),
            "votes": record.votes(),
            "answer": record.answer(),
            "grade": "FloatDecided",
        }));
    }
    let (stage, detail) = match nary_split(&leaves, &contacts) {
        Ok(fragments) => match nary_classify(&fragments, &leaves) {
            Ok(_) => ("constructed".to_string(), Value::Null),
            Err(cause) => ("R4-classify".to_string(), json!(format!("{cause:?}"))),
        },
        Err(cause) => ("R3-split".to_string(), json!(format!("{cause:?}"))),
    };
    json!({
        "row": name,
        "leaves": leaves.len(),
        "excluded": contacts.cover().excluded().len(),
        "decided_whole": decisions.len(),
        "decided": decided,
        "stage": stage,
        "detail": detail,
        "ms": started.elapsed().as_millis(),
    })
}

/// The TRACE-1 result shape: faces, triangles and faceted volume.
fn measure_realized(name: &str, tree: &TreeNode) -> Value {
    let started = Instant::now();
    match truck123d::realize::realize_tree(tree) {
        Ok(set) => {
            let measured = set.assembled().map(|boundary| {
                let faces = boundary.faces().len();
                let mut triangles = 0usize;
                let mut volume = 0.0_f64; // H-3: accumulator start
                for face in boundary.faces() {
                    let points: Vec<[f64; 3]> = face
                        .loop_()
                        .iter()
                        .filter_map(|index| boundary.vertices().get(*index).copied())
                        .collect();
                    let tris = truck_shapeops::boolean::nassemble::triangulate_loop(&points);
                    triangles += tris.len();
                    for [i, j, k] in tris {
                        let (Some(a), Some(b), Some(c)) =
                            (points.get(i), points.get(j), points.get(k))
                        else {
                            continue;
                        };
                        let cross = [
                            b[1] * c[2] - b[2] * c[1],
                            b[2] * c[0] - b[0] * c[2],
                            b[0] * c[1] - b[1] * c[0],
                        ];
                        volume += (a[0] * cross[0] + a[1] * cross[1] + a[2] * cross[2]) / 6.0;
                        // H-3: tetrahedron volume
                    }
                }
                json!({
                    "faces": faces,
                    "triangles": triangles,
                    "faceted_volume": volume,
                })
            });
            json!({"row": name, "outcome": "constructed", "ms": started.elapsed().as_millis(), "result": measured})
        }
        Err(refusal) => json!({
            "row": name,
            "outcome": "refused",
            "ms": started.elapsed().as_millis(),
            "stage": refusal.stage().id(),
            "detail": format!("{refusal:?}"),
        }),
    }
}

fn write_artifact(name: &str, value: &Value) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("loop")
        .join("geomap")
        .join("cover1");
    std::fs::create_dir_all(&dir).expect("the cover1 artifact directory is writable");
    let text = serde_json::to_string_pretty(value).expect("the measurement serializes");
    std::fs::write(dir.join(name), text).expect("the measurement artifact is writable");
}

#[test]
#[ignore = "measurement tier"]
fn the_primary_rows_measure_the_decided_cells() {
    let rows = vec![
        (
            "f1/grown/headrest_shoulder_skin",
            boolean(
                ModeValue::Add,
                fixture("mono_skin.json"),
                fixture("mono_downstream/headrest_shoulder.json"),
            ),
        ),
        ("f1/ladder/07_wb_upper_aft", ladder(7)),
        ("f1/ladder/09_wb_lower_fwd", ladder(9)),
        ("f1/ladder/15_hoop", ladder(15)),
        ("f1/track_rod_left", fixture("track_rod_left.json")),
        (
            "f1/engine_cover_sheets",
            fixture("engine_cover_sheets.json"),
        ),
        ("f1/loft_cut_pair", fixture("loft_cut_pair.json")),
        (
            "f1/mono_downstream/wb_upper_aft",
            fixture("mono_downstream/wb_upper_aft.json"),
        ),
    ];
    let only = std::env::var("COVER1_ONLY").ok();
    let mut results = Vec::new();
    for (name, tree) in rows {
        if let Some(filter) = &only {
            let wanted = filter
                .split(',')
                .map(str::trim)
                .filter(|part| !part.is_empty())
                .any(|part| name.contains(part));
            if !wanted {
                continue;
            }
        }
        let record = measure_row(name, &tree);
        eprintln!(
            "COVER-1 row {name}: stage={} decided={} undecided={} ms={}",
            record.get("stage").and_then(Value::as_str).unwrap_or("?"),
            record
                .get("decided_whole")
                .and_then(Value::as_u64)
                .unwrap_or(0),
            record
                .get("excluded")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                .saturating_sub(
                    record
                        .get("decided_whole")
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                ),
            record.get("ms").and_then(Value::as_u64).unwrap_or(0),
        );
        results.push(record);
        // Incremental: a killed measurement keeps the rows already run.
        write_artifact(
            "stage1.json",
            &json!({"packet": "COVER-1", "stage": 1, "rows": results}),
        );
    }
}

#[test]
#[ignore = "measurement tier"]
fn the_cut_counts_are_identical() {
    let cut = cut();
    let decided = measure_row("f1/monocoque", &cut);
    eprintln!("COVER-1 cut decisions: {decided}");
    assert_eq!(
        decided.get("decided_whole").and_then(Value::as_u64),
        Some(0),
        "the cut has zero whole-decidable cells: {decided}"
    );

    let realized = measure_realized("f1/ladder/00_cut", &cut);
    eprintln!("COVER-1 cut realization: {realized}");
    let result = realized.get("result").cloned().unwrap_or(Value::Null);
    assert_eq!(
        realized.get("outcome").and_then(Value::as_str),
        Some("constructed"),
        "the cut still constructs: {realized}"
    );
    assert_eq!(result.get("faces").and_then(Value::as_u64), Some(3570));
    assert_eq!(
        result.get("triangles").and_then(Value::as_u64),
        Some(18_038)
    );
    let volume = result
        .get("faceted_volume")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    assert!(
        (volume - 607_077_601.69_f64).abs() < 0.01,
        "the cut volume is unchanged: {volume}"
    );
    write_artifact(
        "stage2.json",
        &json!({
            "packet": "COVER-1",
            "stage": 2,
            "monocoque_decisions": decided.get("decided_whole"),
            "cut": realized,
        }),
    );
}
