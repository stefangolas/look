//! SWEEP-1: one row through `realize_tree`, as far as it goes, with one JSON record.
//!
//! `loop/scripts/sweep_rows.py` runs this binary once per row in a fresh process,
//! so a slow row is stopped by a watchdog without touching the others. The GM-2B dump
//! stops at R4; this goes through R6 and measures what was built. No value here is
//! certified: a constructed row is graded FloatDecided at best.

use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::{Value, json};
use truck_epistemics::realize::{
    Backing, Cause, ClaimVerdict, Evidence, NodeId, Refusal, RefusalKind, Stage, stage_run,
    stage_trace,
};
use truck_shapeops::boolean::nary::LeafBoundary;
use truck_shapeops::boolean::nassemble::triangulate_leaf_face;
use truck_shapeops::boolean::witness;
use truck123d::realize::{SolidSet, realize_tree};
use truck123d::{BooleanNode, ModeValue, TreeNode};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn parse_fixture(path: &Path) -> Result<TreeNode, String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut deserializer = serde_json::Deserializer::from_str(&text);
    deserializer.disable_recursion_limit();
    serde::Deserialize::deserialize(&mut deserializer)
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// A tree spec is a fixture path, or `{mode, a, b}` over two specs, nested freely:
/// the fuse ladder is a left-deep chain of these.
fn tree_of(spec: &Value) -> Result<TreeNode, String> {
    match spec {
        Value::String(path) => parse_fixture(&root().join(path)),
        Value::Object(node) => {
            let mode = match node.get("mode").and_then(Value::as_str) {
                Some("union") => ModeValue::Add,
                Some("subtract") => ModeValue::Subtract,
                Some("intersect") => ModeValue::Intersect,
                other => return Err(format!("unknown boolean mode {other:?}")),
            };
            let child = |name: &str| -> Result<Box<TreeNode>, String> {
                let spec = node
                    .get(name)
                    .ok_or_else(|| format!("a Boolean spec names no operand {name}"))?;
                Ok(Box::new(tree_of(spec)?))
            };
            Ok(TreeNode::Boolean {
                boolean: BooleanNode {
                    mode,
                    a: child("a")?,
                    b: child("b")?,
                    label: None,
                    color: None,
                },
                placement: None,
            })
        }
        other => Err(format!("unsupported tree spec: {other}")),
    }
}

/// Faces, triangles, degenerate faces, faceted volume and bounding box of the result.
fn measure(boundary: &LeafBoundary) -> Result<Value, String> {
    let vertices = boundary.vertices();
    let mesh_started = Instant::now();
    let mesh: Vec<_> = boundary
        .faces()
        .iter()
        .map(|face| triangulate_leaf_face(vertices, face))
        .collect();
    let tessellation_seconds = mesh_started.elapsed().as_secs_f64();
    let mut triangles = 0usize;
    let mut degenerate = 0usize;
    let mut volume = 0.0_f64; // H-3: accumulator start
    let mut area = 0.0_f64; // H-3: accumulator start
    let mut face_volumes: Vec<(f64, [f64; 3])> = Vec::with_capacity(boundary.faces().len());
    for (face, face_triangles) in boundary.faces().iter().zip(mesh) {
        let before = volume;
        let mut points = Vec::with_capacity(face.loop_().len());
        for index in face.loop_() {
            let point = vertices
                .get(*index)
                .ok_or_else(|| format!("face vertex {index} is out of range"))?;
            points.push(*point);
        }
        // LOOK_MEASURE_DUMP (diagnostic, decides nothing): per face, the
        // triangulated area against the loop's exact (Newell) area. A
        // mismatch is a triangulation that does not tile its polygon.
        if std::env::var_os("LOOK_MEASURE_DUMP").is_some() {
            let mut newell = [0.0_f64; 3]; // H-3: accumulator start
            for (position, a) in points.iter().enumerate() {
                let b = points[(position + 1) % points.len()];
                newell[0] += (a[1] - b[1]) * (a[2] + b[2]);
                newell[1] += (a[2] - b[2]) * (a[0] + b[0]);
                newell[2] += (a[0] - b[0]) * (a[1] + b[1]);
            }
            let polygon_area =
                0.5 * (newell[0].powi(2) + newell[1].powi(2) + newell[2].powi(2)).sqrt();
            let triangle_area: f64 = face_triangles
                .iter()
                .map(|[i, j, k]| {
                    let (a, b, c) = (vertices[*i], vertices[*j], vertices[*k]);
                    let (u, v) = (
                        [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
                        [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
                    );
                    0.5 * ((u[1] * v[2] - u[2] * v[1]).powi(2)
                        + (u[2] * v[0] - u[0] * v[2]).powi(2)
                        + (u[0] * v[1] - u[1] * v[0]).powi(2))
                    .sqrt()
                })
                .sum();
            let centre = points.iter().fold([0.0_f64; 3], |sum, p| {
                [sum[0] + p[0], sum[1] + p[1], sum[2] + p[2]]
            });
            let count = points.len().max(1) as f64;
            let signed: f64 = face_triangles
                .iter()
                .map(|[i, j, k]| {
                    let (a, b, c) = (vertices[*i], vertices[*j], vertices[*k]);
                    (a[0] * (b[1] * c[2] - b[2] * c[1])
                        + a[1] * (b[2] * c[0] - b[0] * c[2])
                        + a[2] * (b[0] * c[1] - b[1] * c[0]))
                        / 6.0
                })
                .sum();
            eprintln!(
                "MEASURE face n={} holes={} polygon_area={polygon_area:.9} triangle_area={triangle_area:.9} diff={:.3e} newell=[{:.4},{:.4},{:.4}] volume={signed:.9} centre=[{:.3},{:.3},{:.3}]",
                points.len(),
                face.holes().len(),
                triangle_area - polygon_area,
                newell[0] / 2.0,
                newell[1] / 2.0,
                newell[2] / 2.0,
                centre[0] / count,
                centre[1] / count,
                centre[2] / count
            );
        }
        degenerate += usize::from(face_triangles.is_empty());
        triangles += face_triangles.len();
        for [i, j, k] in face_triangles {
            let (Some(a), Some(b), Some(c)) = (vertices.get(i), vertices.get(j), vertices.get(k))
            else {
                return Err("triangle index is out of range".to_string());
            };
            let cross = [
                b[1] * c[2] - b[2] * c[1],
                b[2] * c[0] - b[0] * c[2],
                b[0] * c[1] - b[1] * c[0],
            ];
            volume += (a[0] * cross[0] + a[1] * cross[1] + a[2] * cross[2]) / 6.0;
            let (u, v) = (
                [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
                [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
            );
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            area += 0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            // H-3: tetrahedron volume
        }
        let count = points.len().max(1) as f64;
        let centre = points.iter().fold([0.0_f64; 3], |sum, p| {
            [
                sum[0] + p[0] / count,
                sum[1] + p[1] / count,
                sum[2] + p[2] / count,
            ]
        });
        face_volumes.push((volume - before, centre));
    }
    let mut low = [f64::INFINITY; 3];
    let mut high = [f64::NEG_INFINITY; 3];
    for vertex in vertices {
        for axis in 0..3 {
            low[axis] = low[axis].min(vertex[axis]);
            high[axis] = high[axis].max(vertex[axis]);
        }
    }
    // Edge-connected shells, matching R6: two closed boxes touching at one
    // vertex remain two shells even when they share that point's identity.
    let mut parent: Vec<usize> = (0..boundary.faces().len()).collect();
    fn find(parent: &mut [usize], mut index: usize) -> usize {
        while parent[index] != index {
            parent[index] = parent[parent[index]];
            index = parent[index];
        }
        index
    }
    let mut edge_faces = std::collections::BTreeMap::new();
    let mut edge_uses = std::collections::BTreeMap::new();
    for (face_index, face) in boundary.faces().iter().enumerate() {
        for loop_ in face.all_loops() {
            for (&from, &to) in loop_.iter().zip(loop_.iter().cycle().skip(1)) {
                let edge = (from.min(to), from.max(to));
                let uses = edge_uses.entry(edge).or_insert([0usize; 2]);
                uses[usize::from(from > to)] += 1;
                if let Some(other) = edge_faces.insert(edge, face_index) {
                    let (a, b) = (find(&mut parent, other), find(&mut parent, face_index));
                    parent[a] = b;
                }
            }
        }
    }
    let components = (0..parent.len())
        .filter(|&index| find(&mut parent, index) == index)
        .count();
    let invalid_boundary_edges = edge_uses.values().filter(|&&uses| uses != [1, 1]).count();
    // LOOK_COMPONENT_VOLUMES (diagnostic): volume and mean face centre per
    // edge-connected shell.
    if std::env::var_os("LOOK_COMPONENT_VOLUMES").is_some() {
        let mut per: std::collections::BTreeMap<usize, (f64, [f64; 3], usize)> =
            std::collections::BTreeMap::new();
        for (face_index, (v, c)) in face_volumes.iter().enumerate() {
            let root = find(&mut parent, face_index);
            let entry = per.entry(root).or_insert((0.0, [0.0; 3], 0));
            entry.0 += v;
            for axis in 0..3 {
                entry.1[axis] += c[axis];
            }
            entry.2 += 1;
        }
        for (root, (v, c, n)) in per {
            let n = n as f64;
            eprintln!(
                "COMPONENT root={root} faces={} volume={v:.3} centre=[{:.1},{:.1},{:.1}]",
                n as usize,
                c[0] / n,
                c[1] / n,
                c[2] / n
            );
        }
    }
    Ok(json!({
        "faces": boundary.faces().len(),
        "components": components,
        "vertices": vertices.len(),
        "triangles": triangles,
        "tessellation_seconds": tessellation_seconds,
        "invalid_boundary_edges": invalid_boundary_edges,
        "degenerate_faces": degenerate,
        "faceted_volume": volume,
        "surface_area": area,
        "bbox": [low, high],
    }))
}

#[test]
fn vertex_touch_union_retains_two_closed_shells() {
    // Recorded grid.py vv/union/d=0, the real R6 regression when authored
    // vertex classes identify the common corner. Also runs without the flag.
    let tree = parse_fixture(&root().join("truck123d/tests/fixtures/vertex_touch_union.tree.json"))
        .expect("recorded vertex-contact fixture");
    let result = realize_tree(&tree).expect("two closed boxes may share a corner");
    let boundary = result.assembled().expect("an assembled union");
    let measured = measure(boundary).expect("measurable box boundary");
    assert!((measured["faceted_volume"].as_f64().expect("numeric volume") - 2000.0).abs() < 1e-9);
    assert_eq!(measured["faces"], 12);
    assert_eq!(measured["components"], 2);
}

#[test]
fn cylinder_touching_cone_union_is_the_cylinder() {
    // Drivetrain m017 leaves 0 and 2: a cone whose r = 62 base rim lies on
    // the wall of a coaxial r = 62 cylinder, the cone otherwise inside it.
    // The union is the cylinder. The rim chords on the wall are a touching
    // contact (the cone's cap and side both lie inside the wall), not a
    // crossing, so the wall is not split there. Only the side face that
    // traced each chord piece used to be probed, and a one-sided chord was
    // kept: R6 refused, or with LOOK_RUN_END_REFINE=1 R4 flipped across it
    // and built half the cylinder (1,856,872.8 instead of 3,599,650.5). Holds
    // with LOOK_RUN_END_REFINE set or unset.
    let tree = parse_fixture(
        &root().join("truck123d/tests/fixtures/cylinder_touching_cone_union.tree.json"),
    )
    .expect("recorded cylinder/cone fixture");
    let TreeNode::Boolean {
        boolean: BooleanNode { a: cylinder, .. },
        ..
    } = &tree
    else {
        panic!("the fixture is one union");
    };
    let alone = realize_tree(cylinder).expect("the cylinder alone builds");
    let expected = measure(alone.assembled().expect("an assembled cylinder"))
        .expect("measurable cylinder")["faceted_volume"]
        .as_f64()
        .expect("volume");
    let result = realize_tree(&tree).expect("the touching union builds");
    let measured =
        measure(result.assembled().expect("assembled union")).expect("measurable boundary");
    let volume = measured["faceted_volume"].as_f64().expect("volume");
    assert!(
        (volume - expected).abs() <= expected * 1e-9,
        "union volume {volume} is not the cylinder's {expected}"
    );
}

#[test]
fn drivetrain_coaxial_union_keeps_a_closed_boundary() {
    // Recorded Group[20] crosses authored conic edges at intermediate rim
    // vertices. Exercise the original member and its actual placements.
    let member =
        parse_fixture(&root().join("truck123d/tests/fixtures/drivetrain_coaxial_union.tree.json"))
            .expect("recorded coaxial union");
    let result = realize_tree(&member).expect("the four conic components construct");
    let measured =
        measure(result.assembled().expect("assembled member")).expect("measurable boundary");
    assert_eq!(measured["invalid_boundary_edges"], 0);
    assert_eq!(measured["degenerate_faces"], 0);
    assert_eq!(measured["components"], 3);
    assert_surface_volume(&result, 488879.9879859272);
}

/// With the surface survey enabled, compare against the independent smooth
/// OCCT solid and require every contribution to be accounted for.
fn assert_surface_volume(result: &SolidSet, expected: f64) {
    if std::env::var_os("LOOK_SURVEY").is_none()
        || std::env::var_os("LOOK_SURFACE_VOLUME").is_none()
    {
        return;
    }
    let surface = result.members()[0]
        .realized()
        .survey()
        .and_then(|survey| survey.surface)
        .expect("surface volume survey");
    assert_eq!(surface.unverified, 0);
    assert_eq!(surface.unmapped, 0);
    assert_eq!(surface.open_edges, 0);
    assert!((surface.volume - expected).abs() <= expected * 1e-9);
}

#[test]
fn edge_touch_union_retains_two_closed_shells() {
    let tree = parse_fixture(&root().join("truck123d/tests/fixtures/edge_touch_union.tree.json"))
        .expect("recorded full-edge-contact fixture");
    let result = realize_tree(&tree).expect("two boxes may touch along an edge");
    let measured =
        measure(result.assembled().expect("assembled union")).expect("measurable boundary");
    assert!((measured["faceted_volume"].as_f64().expect("volume") - 2000.0).abs() < 1e-9);
    assert_eq!(measured["faces"], 12);
    assert_eq!(measured["components"], 2);
}

#[test]
fn partial_overlap_cap_union_has_analytic_volume() {
    // Needs the per-plane overlay (default on; LOOK_OVERLAY=0 turns it off).
    let tree = parse_fixture(&root().join("truck123d/tests/fixtures/partial_cap_union.tree.json"))
        .expect("recorded partial-overlap cap fixture");
    let result = realize_tree(&tree).expect("partially overlapping flush caps must construct");
    let measured =
        measure(result.assembled().expect("assembled union")).expect("measurable boundary");
    let expected = 820.0 * 2.0_f64.sqrt();
    assert!((measured["faceted_volume"].as_f64().expect("volume") - expected).abs() < 1e-8);
    assert_eq!(measured["components"], 1);
}

#[test]
fn corner_fl_m009_preserves_closed_supports() {
    // Saved production member: overlay v3 omitted trace seeds on the y=766
    // support and refused R3. Run both by default and with LOOK_OVERLAY=0.
    let tree = parse_fixture(&root().join("truck123d/tests/fixtures/corner_fl_m009.tree.json"))
        .expect("recorded corner member");
    let result = realize_tree(&tree).expect("corner member must retain closed supports");
    let measured =
        measure(result.assembled().expect("assembled corner")).expect("measurable corner");
    // Re-pinned 2026-11-20 (was 73275.55925670115, +4.8e-9 relative):
    // exact coincident-run ends became the default and moved this member's
    // ten seeds that sat up to 7.2e-3 mm off their own surfaces (identity
    // census G2) onto them; outcome, 608 faces and 2 components unchanged.
    // The compact conics sample the same solid differently. The smooth
    // OCCT volume is checked independently under the surface survey.
    let baseline = 72608.85266698699;
    assert!(
        (measured["faceted_volume"].as_f64().expect("volume") - baseline).abs() < baseline * 1e-9
    );
    assert_eq!(measured["components"], 2);
    assert_surface_volume(&result, 73710.82186444012);
}

#[test]
fn partial_edge_touch_union_splits_both_incident_faces() {
    let tree =
        parse_fixture(&root().join("truck123d/tests/fixtures/partial_edge_touch_union.tree.json"))
            .expect("recorded partial edge-contact fixture");
    let result =
        realize_tree(&tree).expect("partial edge contact must preserve both closed shells");
    let measured = measure(result.assembled().expect("assembled union")).expect("measurable union");
    assert!((measured["faceted_volume"].as_f64().expect("volume") - 2000.0).abs() < 1e-9);
    assert_eq!(measured["components"], 2);
}

#[test]
fn drivetrain_m022_constructs_with_support_splits() {
    // Saved production member. History: the overlay once placed a support's
    // split points on one consumer (a cone/cylinder generator's chart is not
    // affine) but not on its sibling (R3, 126 unpaired cells); later the
    // member refused R6. Since the overlay default (2026-11-21) it
    // constructs; the volume is the fast-exe sweep value (IE exact per the
    // known-answer m022 repro).
    let tree = parse_fixture(&root().join("truck123d/tests/fixtures/drivetrain_m022.tree.json"))
        .expect("recorded drivetrain member");
    let result = realize_tree(&tree).expect("drivetrain m022 must construct");
    let measured =
        measure(result.assembled().expect("assembled member")).expect("measurable member");
    let baseline = 433074.8848517236;
    assert!(
        (measured["faceted_volume"].as_f64().expect("volume") - baseline).abs() < baseline * 1e-9
    );
    assert_surface_volume(&result, 440044.3236618003);
}

#[test]
fn airbox_m000_constructs_across_shared_rim_edges() {
    // Saved production member. The duct's rim and the lip's station form a
    // ring of 40 authored edges shared by both leaves (each a border-of-both
    // arc). Along rim edge 6 (and its mirror, edge 33) the lip face passes
    // through the duct face: the leaves cross on part of the edge and touch
    // on the rest, and the transversal arc between the two faces stalls
    // 0.155 mm short of the switch point. Before the four-face shared-edge
    // test the arc was dropped, no 1-cell flipped, and R6 refused (edge used
    // 3x at the rim corner). The volume is the release sweep value
    // (2026-11-21; inclusion-exclusion ratio_to_tau_area 0.058).
    let tree = parse_fixture(&root().join("truck123d/tests/fixtures/airbox_m000.tree.json"))
        .expect("recorded airbox member");
    let result = realize_tree(&tree).expect("airbox m000 must construct");
    let measured =
        measure(result.assembled().expect("assembled member")).expect("measurable member");
    let baseline = 2190683.462624345;
    assert!(
        (measured["faceted_volume"].as_f64().expect("volume") - baseline).abs() < baseline * 1e-9
    );
}

/// The permitted m017 outcomes: construction (the target), or the stable R3
/// incidence refusal with at most three once-only cells (ratcheted from nine
/// when exact coincident-run ends became the default, 2026-11-20: the six
/// cells of the y = +86 triangle family closed; three remain at y = -86). Any earlier stage, any
/// other R3 predicate, or a larger count is a regression. The refusal's typed
/// evidence decides this; the rendered Debug text does not.
fn m017_outcome_violation(outcome: Result<SolidSet, Refusal>) -> Option<String> {
    let Err(refusal) = outcome else {
        return None;
    };
    if refusal.stage().id() != "R3-split" {
        return Some(format!(
            "m017 must construct or keep the stable R3 incidence refusal, got {}: {refusal:?}",
            refusal.stage().id()
        ));
    }
    let evidence = refusal.evidence();
    if evidence.predicate.as_deref() != Some("r3_incidence") {
        return Some(format!(
            "the R3 refusal must remain the incidence contract {:?}, got {:?}: {refusal:?}",
            Some("r3_incidence"),
            evidence.predicate
        ));
    }
    let Some(detail) = evidence
        .causes
        .iter()
        .find(|cause| cause.contains("unpaired_cells count="))
    else {
        return Some(format!(
            "the R3 incidence refusal names no unpaired-cell count: {refusal:?}"
        ));
    };
    let Some(count) = detail
        .split("unpaired_cells count=")
        .nth(1)
        .and_then(|tail| tail.split_whitespace().next())
        .and_then(|count| count.parse::<usize>().ok())
    else {
        return Some(format!(
            "the R3 incidence refusal names no parsable unpaired-cell count: {detail}"
        ));
    };
    (count > 3).then(|| format!("must not exceed the baseline's three once-only cells: {detail}"))
}

#[test]
fn drivetrain_m017_preserves_baseline_incidence() {
    // Real production tree. Also run with LOOK_OVERLAY=0: both paths must
    // meet the default bar. Face 10:8's former two-places seed is covered by
    // the overlay fixture test; this one guards the remaining triangles.
    let tree = parse_fixture(&root().join("truck123d/tests/fixtures/drivetrain_m017.tree.json"))
        .expect("recorded drivetrain member");
    if let Some(violation) = m017_outcome_violation(realize_tree(&tree)) {
        panic!("{violation}");
    }
}

#[test]
fn m017_outcome_checker_rejects_unexpected_refusals() {
    // Known-bad controls: a different stage, a different R3 predicate, a
    // missing count, or a larger count must be reported. The stable shape
    // (R3-split, r3_incidence, three cells) passes; the old nine does not.
    let refusal = |stage: Stage, predicate: &str, causes: Vec<&str>| {
        stage_run(
            stage,
            &NodeId::new([7u8; 32]),
            &(),
            |_| {
                Err::<(), _>(Cause::Local {
                    backing: Backing::Inconclusive,
                    kind: RefusalKind::ClassificationParity,
                    leaves: Vec::new(),
                    evidence: Evidence {
                        residual: Some("R3-split".to_string()),
                        predicate: Some(predicate.to_string()),
                        causes: causes.into_iter().map(str::to_string).collect(),
                        ..Evidence::default()
                    },
                    partial: None,
                })
            },
            |_, _| ClaimVerdict::Proven(()),
        )
        .expect_err("the synthetic cause refuses")
    };
    let three = "unpaired_cells count=3 histogram={1: 3} first=[]";
    assert_eq!(
        m017_outcome_violation(Err(refusal(Stage::R3, "r3_incidence", vec![three]))),
        None
    );
    assert!(m017_outcome_violation(Err(refusal(Stage::R4, "r3_incidence", vec![three]))).is_some());
    assert!(
        m017_outcome_violation(Err(refusal(Stage::R3, "cover_complete", vec![three]))).is_some()
    );
    assert!(
        m017_outcome_violation(Err(refusal(Stage::R3, "r3_incidence", vec!["no count"]))).is_some()
    );
    assert!(
        m017_outcome_violation(Err(refusal(
            Stage::R3,
            "r3_incidence",
            vec!["unpaired_cells count=4 histogram={1: 4} first=[]"]
        )))
        .is_some()
    );
}

#[test]
#[ignore = "measurement tier: SWEEP-1 runs this per row through sweep_rows.py"]
fn sweep_one_row() -> Result<(), String> {
    // Recorded part trees can nest hundreds of booleans: parse and realize on
    // a thread with a large stack.
    std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(sweep_one_row_inner)
        .map_err(|error| error.to_string())?
        .join()
        .map_err(|_| "the sweep thread panicked".to_string())?
}

#[test]
fn ruled_tangency_distinguishes_touch_from_a_shallow_cut() {
    let directory = std::env::temp_dir().join(format!("look_tangent_{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("create contact scratch directory");
    let runner = std::env::current_exe().expect("current sweep test executable");
    let fixture = root().join("truck123d/tests/fixtures/cylinder_tangent_plane_cut.tree.json");
    let tree: Value = serde_json::from_slice(&std::fs::read(fixture).expect("read tangent tree"))
        .expect("parse tangent tree");
    let tree_path = directory.join("tree.json");
    let spec = directory.join("spec.json");
    let result = directory.join("result.json");
    std::fs::write(
        &spec,
        json!({"row": "cylinder_contact", "tree": tree_path}).to_string(),
    )
    .expect("write row spec");
    for (angle, depth, partial) in [
        (45.0_f64, 0.0_f64, false),
        (38.0, 0.0, false),
        (45.0, 0.02, false),
        (45.0, 0.0, true),
    ] {
        let mut tree = tree.clone();
        let tool = &mut tree["boolean"]["b"]["part"];
        if angle != 45.0 || depth != 0.0 {
            let (sin, cos) = angle.to_radians().sin_cos();
            tool["x"] = json!(3.0 + (11.0 - depth) * cos);
            tool["y"] = json!(3.0 + (11.0 - depth) * sin);
            tool["rotation"]["x_dir"] = json!([cos, sin, 0.0]);
            tool["rotation"]["y_dir"] = json!([-sin, cos, 0.0]);
        }
        if partial {
            tool["solid"]["height"] = json!(1.0);
            tool["z"] = json!(0.75);
        }
        std::fs::write(&tree_path, tree.to_string()).expect("write row tree");
        let mut command = std::process::Command::new(&runner);
        command
            .args(["--ignored", "--exact", "sweep_one_row"])
            .env("SWEEP_ROW_SPEC", &spec)
            .env("SWEEP_OUT", &result)
            .env("LOOK_INCIDENCE_SHADOW", "1")
            .env("LOOK_SURVEY", "1")
            .env("LOOK_SURFACE_VOLUME", "1");
        let run = command.output().expect("start sweep process");
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stdout)
        );
        let row: Value = serde_json::from_slice(&std::fs::read(&result).expect("read row result"))
            .expect("parse row result");
        let witness = row["witness"].as_str().expect("row witness");
        assert_eq!(
            witness.contains("incidence.ruled_tangent_sample="),
            depth == 0.0,
            "angle {angle}, depth {depth}"
        );
        assert_eq!(row["outcome"], "constructed", "{row}");
        assert_eq!(
            witness.contains("trace.ruled_tangent_endpoint="),
            depth == 0.0 && !partial
        );
        let result = &row["result"];
        assert_eq!(result["invalid_boundary_edges"], 0);
        assert_eq!(result["surface_unverified"], 0);
        assert_eq!(result["surface_unmapped"], 0);
        assert_eq!(result["surface_open_edges"], 0);
        let x = 1.0 - depth;
        let expected = 4.0 * (std::f64::consts::PI - x.acos() + x * (1.0 - x * x).sqrt());
        let volume = result["surface_volume"].as_f64().expect("surface volume");
        assert!(
            (volume - expected).abs() < 1.0e-9,
            "angle {angle}, depth {depth}: {volume} vs {expected}"
        );
    }
    for file in [tree_path, spec, result] {
        std::fs::remove_file(file).expect("remove contact scratch file");
    }
    std::fs::remove_dir(directory).expect("remove contact scratch directory");
}

#[test]
fn airbox_m000_surface_volume_matches_the_ruled_reference() {
    // Every face verifies on its source (merged loft caps are planar and
    // measured whole), and the exact volume agrees with OCC's ruled loft of
    // the same tree, mirrors applied: 2203358.9443139876.
    let directory = std::env::temp_dir().join(format!("look_airbox_{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("create airbox scratch directory");
    let spec = directory.join("spec.json");
    let result = directory.join("result.json");
    let tree = root().join("truck123d/tests/fixtures/airbox_m000.tree.json");
    std::fs::write(
        &spec,
        json!({"row": "airbox_m000", "tree": tree}).to_string(),
    )
    .expect("write row spec");
    let run = std::process::Command::new(std::env::current_exe().expect("sweep test executable"))
        .args(["--ignored", "--exact", "sweep_one_row"])
        .env("SWEEP_ROW_SPEC", &spec)
        .env("SWEEP_OUT", &result)
        .env("LOOK_SURVEY", "1")
        .env("LOOK_SURFACE_VOLUME", "1")
        .output()
        .expect("start sweep process");
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stdout)
    );
    let row: Value = serde_json::from_slice(&std::fs::read(&result).expect("read row result"))
        .expect("parse row result");
    let measured = &row["result"];
    for count in [
        "surface_unverified",
        "surface_unmapped",
        "surface_open_edges",
    ] {
        assert_eq!(measured[count], 0, "{count}: {row}");
    }
    let reference = 2203358.9443139876;
    let volume = measured["surface_volume"].as_f64().expect("surface volume");
    assert!(
        (volume - reference).abs() < reference * 1.0e-4,
        "{volume} vs {reference}"
    );
    for file in [spec, result] {
        std::fs::remove_file(file).expect("remove airbox scratch file");
    }
    std::fs::remove_dir(directory).expect("remove airbox scratch directory");
}

#[test]
fn ruled_tangency_survives_a_second_boolean() {
    // A tangent plane cut followed by a transverse, shallow, tangent, union
    // or bore Boolean, on an exact cylinder, frustum and rounded-corner loft;
    // a plane tangent to an exact torus band along a circle; and a plane
    // tangent to, or shallowly cutting, a cubic blend corner; and a cylinder
    // touching a bore wall from inside along a ruling.
    // Each volume is a closed form; the bore enters a cylinder patch as a
    // hole, so the surface measure must integrate holed faces on their chart.
    closed_form_cases("rounded_second_boolean.cases.json", "second", 14, &[]);
}

#[test]
fn grazing_cuts_trace_to_the_closed_form() {
    // Planes parallel to the rulings that cut an exact cylinder, the rounded
    // loft corner or a cubic blend corner 1e-5 .. 1e-7 deep, and planes
    // tilted 1e-5 and 1e-6 rad that cross a cylinder's whole height at that
    // depth scale: the intersection meets the surface at a grazing angle and
    // must still trace. Three run 1e-4 .. 1e-5 from the cylinder's authored
    // edge at 45 deg, so the cap chord's ends lie on one rim side of the cap.
    closed_form_cases("grazing_cuts.cases.json", "grazing", 11, &[]);
}

#[test]
fn loft_apex_cuts_match_the_closed_form() {
    // A square pyramid on a prism (straight and oblique apex) and a cone on a
    // cylinder, recorded with LOOK_LOFT_APEX: planes through the apex (the
    // apex faces beside the plane touch it only at the pole), second cuts,
    // an intersect, a box touching the apex point, and a cap cut; a plane
    // through the cone's apex along two of its seam rulings, then a second
    // axial plane through its disk caps (also on a circular loft without an
    // apex). The exact measure splits the apex vertex per edge on its
    // collapsed side.
    closed_form_cases(
        "loft_apex_cuts.cases.json",
        "apex",
        11,
        &[("LOOK_LOFT_APEX", "1")],
    );
}

/// Constructs every named tree in `fixture` with the contact rules and the
/// exact surface measure (and `env`), and checks each volume against its
/// closed form.
fn closed_form_cases(fixture: &str, tag: &str, count: usize, env: &[(&str, &str)]) {
    let directory = std::env::temp_dir().join(format!("look_{tag}_{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("create closed-form scratch directory");
    let runner = std::env::current_exe().expect("current sweep test executable");
    let fixture = root().join("truck123d/tests/fixtures").join(fixture);
    let cases: Value =
        serde_json::from_slice(&std::fs::read(fixture).expect("read cases")).expect("parse cases");
    let tree_path = directory.join("tree.json");
    let spec = directory.join("spec.json");
    let result = directory.join("result.json");
    let cases = cases.as_object().expect("named cases");
    assert_eq!(cases.len(), count);
    for (name, case) in cases {
        std::fs::write(&tree_path, case["tree"].to_string()).expect("write row tree");
        std::fs::write(&spec, json!({"row": name, "tree": tree_path}).to_string())
            .expect("write row spec");
        let run = std::process::Command::new(&runner)
            .args(["--ignored", "--exact", "sweep_one_row"])
            .env("SWEEP_ROW_SPEC", &spec)
            .env("SWEEP_OUT", &result)
            .env("LOOK_INCIDENCE_SHADOW", "1")
            .env("LOOK_SURVEY", "1")
            .env("LOOK_SURFACE_VOLUME", "1")
            .envs(env.iter().copied())
            .output()
            .expect("start sweep process");
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stdout)
        );
        let row: Value = serde_json::from_slice(&std::fs::read(&result).expect("read row result"))
            .expect("parse row result");
        assert_eq!(row["outcome"], "constructed", "{name}: {row}");
        let measured = &row["result"];
        for count in [
            "invalid_boundary_edges",
            "surface_unverified",
            "surface_unmapped",
            "surface_open_edges",
        ] {
            assert_eq!(measured[count], 0, "{name}: {count}");
        }
        let expected = case["volume"].as_f64().expect("case volume");
        let volume = measured["surface_volume"].as_f64().expect("surface volume");
        assert!(
            (volume - expected).abs() < 1.0e-9,
            "{name}: {volume} vs {expected}"
        );
    }
    for file in [tree_path, spec, result] {
        std::fs::remove_file(file).expect("remove closed-form scratch file");
    }
    std::fs::remove_dir(directory).expect("remove closed-form scratch directory");
}

fn sweep_one_row_inner() -> Result<(), String> {
    let parse_started = Instant::now();
    let spec_path = std::env::var("SWEEP_ROW_SPEC").map_err(|_| "SWEEP_ROW_SPEC is unset")?;
    let out_path = std::env::var("SWEEP_OUT").map_err(|_| "SWEEP_OUT is unset")?;
    let text = std::fs::read_to_string(&spec_path).map_err(|error| error.to_string())?;
    let spec: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    let row = spec.get("row").and_then(Value::as_str).unwrap_or("?");
    let tree = spec
        .get("tree")
        .ok_or_else(|| format!("{row}: no tree"))
        .and_then(tree_of)?;
    let parse_seconds = parse_started.elapsed().as_secs_f64();

    let start = Instant::now();
    let result = realize_tree(&tree);
    let wall_seconds = start.elapsed().as_secs_f64();
    let stages: Vec<Value> = stage_trace()
        .iter()
        .map(|entry| serde_json::to_value(entry).unwrap_or(Value::Null))
        .collect();

    let mut record = json!({
        "schema": "sweep-row/1",
        "row": row,
        "grade": "FloatDecided at best",
        "wall_seconds": wall_seconds,
        "parse_seconds": parse_seconds,
        "stages": stages,
        "witness": witness::g_line(&witness::snapshot()),
        "v6_check": std::env::var("LOOK_V6_CHECK").ok(),
    });
    match result {
        Ok(set) => {
            let measure_started = Instant::now();
            record["outcome"] = json!("constructed");
            record["result"] = match set.assembled() {
                Some(boundary) => measure(boundary)?,
                None => json!({"assembled": false}),
            };
            // Exact surface volume and area from the persistent ResultTable
            // (no LOOK_SURVEY=1 needed). Keep faceted_volume separate and emit
            // null when no ResultTable is present rather than substituting
            // faceted mesh volume.
            if let [member] = set.members() {
                if let Some(table) = member.realized().result_table() {
                    let (exact_volume, exact_area) = table.exact_volume_and_area();
                    record["result"]["exact_volume"] = json!(exact_volume);
                    record["result"]["exact_area"] = json!(exact_area);
                    record["result"]["exact_available"] = json!(true);
                } else {
                    record["result"]["exact_volume"] = Value::Null;
                    record["result"]["exact_area"] = Value::Null;
                    record["result"]["exact_available"] = json!(false);
                }
                // LOOK_SURVEY=1 LOOK_SURFACE_VOLUME=1: the surface-aware volume
                // (each face integrated on its source surface) and its evidence.
                if let Some(surface) = member.realized().survey().and_then(|s| s.surface) {
                    record["result"]["surface_volume"] = json!(surface.volume);
                    record["result"]["surface_unverified"] = json!(surface.unverified);
                    record["result"]["surface_unmapped"] = json!(surface.unmapped);
                    record["result"]["surface_open_edges"] = json!(surface.open_edges);
                }
            } else if set.is_empty() {
                record["result"]["exact_volume"] = Value::Null;
                record["result"]["exact_area"] = Value::Null;
                record["result"]["exact_available"] = json!(false);
            }
            // A grouped row realizes as independent members: measure each, so
            // the row's total volume can be compared with a reference.
            if set.len() > 1 {
                let mut members = Vec::new();
                let (mut volume, mut faces, mut components, mut unmeasured) = (0.0, 0, 0, 0);
                let (mut triangles, mut invalid_boundary_edges, mut tessellation_seconds) =
                    (0, 0, 0.0);
                let (mut exact_volume_sum, mut exact_area_sum, mut all_exact) = (0.0, 0.0, true);
                for member in set.members() {
                    let exact = member
                        .realized()
                        .result_table()
                        .map(|table| table.exact_volume_and_area());
                    match exact {
                        Some((ev, ea)) => {
                            exact_volume_sum += ev;
                            exact_area_sum += ea;
                        }
                        None => {
                            all_exact = false;
                        }
                    }
                    match member.realized().assembled() {
                        Some(boundary) => {
                            let mut measured = measure(boundary)?;
                            volume += measured["faceted_volume"].as_f64().unwrap_or(0.0);
                            faces += measured["faces"].as_u64().unwrap_or(0);
                            components += measured["components"].as_u64().unwrap_or(0);
                            triangles += measured["triangles"].as_u64().unwrap_or(0);
                            invalid_boundary_edges +=
                                measured["invalid_boundary_edges"].as_u64().unwrap_or(0);
                            tessellation_seconds +=
                                measured["tessellation_seconds"].as_f64().unwrap_or(0.0);
                            if let Some((ev, ea)) = exact {
                                measured["exact_volume"] = json!(ev);
                                measured["exact_area"] = json!(ea);
                                measured["exact_available"] = json!(true);
                            } else {
                                measured["exact_volume"] = Value::Null;
                                measured["exact_area"] = Value::Null;
                                measured["exact_available"] = json!(false);
                            }
                            members.push(measured);
                        }
                        None => {
                            unmeasured += 1;
                            let mut entry = json!({"assembled": false});
                            if let Some((ev, ea)) = exact {
                                entry["exact_volume"] = json!(ev);
                                entry["exact_area"] = json!(ea);
                                entry["exact_available"] = json!(true);
                            } else {
                                entry["exact_volume"] = Value::Null;
                                entry["exact_area"] = Value::Null;
                                entry["exact_available"] = json!(false);
                            }
                            members.push(entry);
                        }
                    }
                }
                let (exact_volume, exact_area) = if all_exact {
                    (json!(exact_volume_sum), json!(exact_area_sum))
                } else {
                    (Value::Null, Value::Null)
                };
                record["result"] = json!({
                    "assembled": false,
                    "members": set.len(),
                    "members_unmeasured": unmeasured,
                    "faceted_volume": volume,
                    "exact_volume": exact_volume,
                    "exact_area": exact_area,
                    "exact_available": all_exact,
                    "faces": faces,
                    "components": components,
                    "triangles": triangles,
                    "invalid_boundary_edges": invalid_boundary_edges,
                    "tessellation_seconds": tessellation_seconds,
                    "member_results": members,
                });
            }
            record["measure_seconds"] = json!(measure_started.elapsed().as_secs_f64());
        }
        Err(refusal) => {
            record["outcome"] = json!("refused");
            record["refusal"] = json!({
                "stage": refusal.stage().id(),
                "kind": format!("{:?}", refusal.kind()),
                "detail": format!("{refusal:?}"),
            });
        }
    }
    let text = serde_json::to_string_pretty(&record).map_err(|error| error.to_string())?;
    std::fs::write(&out_path, text).map_err(|error| format!("{out_path}: {error}"))
}

/// A two-operand union builds closed and obeys inclusion-exclusion
/// against the kernel's own intersection, on exact volumes.
fn assert_union_obeys_inclusion_exclusion(fixture: &str) {
    let tree = parse_fixture(&root().join(fixture)).expect("recorded union");
    let TreeNode::Boolean {
        boolean: BooleanNode {
            a: first,
            b: second,
            ..
        },
        ..
    } = &tree
    else {
        panic!("the fixture is one union");
    };
    let volume_of = |node: &TreeNode, what: &str| -> f64 {
        let result = realize_tree(node).unwrap_or_else(|error| panic!("{what} refused: {error:?}"));
        let measured = measure(result.assembled().expect("assembled"))
            .unwrap_or_else(|error| panic!("{what} unmeasurable: {error}"));
        assert_eq!(
            measured["invalid_boundary_edges"], 0,
            "{what} is not closed"
        );
        truck123d::realize::query::solid_set_facts(&result).volume
    };
    let union = volume_of(&tree, "union");
    let meet = volume_of(
        &TreeNode::Boolean {
            boolean: BooleanNode {
                mode: ModeValue::Intersect,
                a: first.clone(),
                b: second.clone(),
                label: None,
                color: None,
            },
            placement: None,
        },
        "intersection",
    );
    let (a, b) = (
        volume_of(first, "first operand"),
        volume_of(second, "second operand"),
    );
    assert!(meet > 0.0, "the operands overlap");
    let expected = a + b - meet;
    assert!(
        (union - expected).abs() <= 1e-6 * expected,
        "union {union} is not {a} + {b} - {meet} = {expected}"
    );
}

#[test]
fn a_blade_with_a_thin_trailing_edge_fuses_with_its_platform() {
    // The trailing edge is 0.09 mm thick (under tau_in). Its intersection
    // with one platform patch is a single open arc around the edge, from one
    // strip edge crossing to the other: a march that stays within tau_in of
    // its boundary start is not a closed loop.
    assert_union_obeys_inclusion_exclusion(
        "truck123d/tests/fixtures/blade_platform_thin_edge_union.tree.json",
    );
}

#[test]
fn a_blade_whose_root_wiggles_across_a_platform_seam_fuses() {
    // The blade/platform curve crosses the seam between two platform
    // patches twice, about 0.54 mm apart, between two neighbouring samples
    // of the seam edge. Both crossings are seeds; with only one, the arc
    // reaching the other dangles and R6 refuses.
    assert_union_obeys_inclusion_exclusion(
        "truck123d/tests/fixtures/blade_platform_seam_wiggle_union.tree.json",
    );
}

#[test]
fn a_stepped_flange_seated_in_a_half_shell_fuses() {
    // A split-line flange whose root follows a step in a revolved half
    // shell's outer wall, seated 1 mm into it. The flange's bottom face lies
    // in the shell's end plane and is not convex: the shell's end face must
    // still be imprinted on it, or the overlap is kept twice and R6 refuses.
    assert_union_obeys_inclusion_exclusion(
        "truck123d/tests/fixtures/stepped_flange_on_half_shell_union.tree.json",
    );
}

#[test]
fn a_casing_flange_over_a_wall_step_fuses() {
    // A split-line flange seated 1 mm into a revolved casing half over a
    // 1.9 mm step down in the wall, 10 mm of it. The flange's top face is not
    // convex at its step corner, so the line along its step edge runs on into
    // the face: the cut there is not the face's own edge and must be kept.
    // Near the split plane the flange, 1 mm in and 12 mm thick, overlaps the
    // wall of radius r by the integral of sqrt(r^2 - y^2) - (r - 1) over y in
    // [0, 12], per mm of station: r = 359.9404 before the step at s = 1422.11,
    // 358.026 after it.
    let tree = parse_fixture(
        &root().join("truck123d/tests/fixtures/casing_flange_step_down_union.tree.json"),
    )
    .expect("recorded casing flange union");
    let TreeNode::Boolean {
        boolean: BooleanNode {
            a: shell,
            b: flange,
            ..
        },
        ..
    } = &tree
    else {
        panic!("the fixture is one union");
    };
    let volume_of = |node: &TreeNode| -> f64 {
        let result = realize_tree(node).expect("builds");
        let measured = measure(result.assembled().expect("assembled")).expect("measurable");
        assert_eq!(measured["invalid_boundary_edges"], 0);
        truck123d::realize::query::solid_set_facts(&result).volume
    };
    let step = 1422.112465917801;
    let per_mm = |r: f64| {
        let area = |y: f64| 0.5 * (y * (r * r - y * y).sqrt() + r * r * (y / r).asin());
        area(12.0) - 12.0 * (r - 1.0)
    };
    let overlap = (step - 1418.0) * per_mm(359.9404) + (1428.0 - step) * per_mm(358.026);
    let (union, a, b) = (volume_of(&tree), volume_of(shell), volume_of(flange));
    assert!(
        (union - (a + b - overlap)).abs() <= 1.0e-6 * union,
        "union {union} is not {a} + {b} - {overlap}"
    );
}

#[test]
fn rotated_nozzle_vanes_fuse_into_their_band_alike() {
    // Two copies of one nozzle vane, rotated by four vane pitches, each fused
    // into the same revolved outer band segment. Rotating the vane about the
    // band's axis moves nothing the band can see, so both unions have one
    // volume.
    let volume_of = |fixture: &str| -> f64 {
        let tree = parse_fixture(&root().join(fixture)).expect("recorded nozzle union");
        let result = realize_tree(&tree).unwrap_or_else(|e| panic!("{fixture} refused: {e:?}"));
        let measured = measure(result.assembled().expect("assembled")).expect("measurable");
        assert_eq!(
            measured["invalid_boundary_edges"], 0,
            "{fixture} is not closed"
        );
        truck123d::realize::query::solid_set_facts(&result).volume
    };
    let first = volume_of("truck123d/tests/fixtures/nozzle_band_vane0_union.tree.json");
    let second = volume_of("truck123d/tests/fixtures/nozzle_band_vane4_union.tree.json");
    assert!(
        (first - second).abs() <= 1.0e-9 * first,
        "rotated vane unions differ: {first} vs {second}"
    );
}

#[test]
fn a_casing_flange_over_a_wall_step_up_fuses() {
    // The same casing half and 1 mm flange seat over a 5.6 mm step up in the
    // wall at s = 1336.77, 15 mm of it. Where the cut along the step leaves
    // the flange's step edge it passes the flange's corner: that corner is a
    // point of the cut on both faces, or the casing's copy runs straight by
    // it and R6 refuses. Overlap per mm as in the step-down test.
    let tree = parse_fixture(
        &root().join("truck123d/tests/fixtures/casing_flange_step_up_union.tree.json"),
    )
    .expect("recorded casing flange union");
    let TreeNode::Boolean {
        boolean: BooleanNode {
            a: shell,
            b: flange,
            ..
        },
        ..
    } = &tree
    else {
        panic!("the fixture is one union");
    };
    let volume_of = |node: &TreeNode| -> f64 {
        let result = realize_tree(node).expect("builds");
        let measured = measure(result.assembled().expect("assembled")).expect("measurable");
        assert_eq!(measured["invalid_boundary_edges"], 0);
        truck123d::realize::query::solid_set_facts(&result).volume
    };
    let per_mm = |r: f64| {
        let area = |y: f64| 0.5 * (y * (r * r - y * y).sqrt() + r * r * (y / r).asin());
        area(12.0) - 12.0 * (r - 1.0)
    };
    let step = 1336.7703914980457;
    let overlap = (step - 1330.0) * per_mm(354.216) + (1345.0 - step) * per_mm(359.8642);
    let (union, a, b) = (volume_of(&tree), volume_of(shell), volume_of(flange));
    assert!(
        (union - (a + b - overlap)).abs() <= 1.0e-6 * union,
        "union {union} is not {a} + {b} - {overlap}"
    );
}

#[test]
fn three_cylinders_sharing_a_cap_centre_fuse() {
    // Three equal cylinders tilted out of one start point: every two cap
    // rims cross and every two walls are tangent there, so one intersection
    // curve is reached from several members of one seed class. A march that
    // ends on another member of the class is still a retrace of that curve.
    // Reference: the exact sum of the three cylinders less their overlap,
    // the overlap by Monte Carlo (40M samples, 900.752 +- 0.026).
    let tree = parse_fixture(
        &root()
            .join("truck123d/tests/fixtures/three_cylinders_sharing_a_cap_centre_union.tree.json"),
    )
    .expect("recorded cylinder union");
    let result = realize_tree(&tree).unwrap_or_else(|e| panic!("refused: {e:?}"));
    let measured = measure(result.assembled().expect("assembled")).expect("measurable");
    assert_eq!(measured["invalid_boundary_edges"], 0);
    let volume = truck123d::realize::query::solid_set_facts(&result).volume;
    assert!((volume - 900.752).abs() <= 0.15, "union volume {volume}");
}

#[test]
fn four_cylinders_sharing_a_cap_centre_keep_their_volume_when_moved() {
    // Four tilted cylinders started from one point: on each start cap the
    // three cap-cap lines meet at the centre, which is one named point
    // reached along three curves. Moved 2 m from the origin, rounding gives
    // that name three uv places on each cap 1e-13 apart; the union must
    // still build, with the volume it has at the origin.
    let text = std::fs::read_to_string(
        root().join("truck123d/tests/fixtures/four_cylinders_sharing_a_cap_centre_moved.json"),
    )
    .expect("recorded fixture");
    let both: serde_json::Value = serde_json::from_str(&text).expect("json");
    let volume_of = |key: &str| -> f64 {
        let tree: TreeNode = serde_json::from_value(both[key].clone()).expect("tree");
        let result = realize_tree(&tree).unwrap_or_else(|e| panic!("{key} refused: {e:?}"));
        let measured = measure(result.assembled().expect("assembled")).expect("measurable");
        assert_eq!(measured["invalid_boundary_edges"], 0);
        truck123d::realize::query::solid_set_facts(&result).volume
    };
    let (at_origin, moved) = (volume_of("at_origin"), volume_of("moved"));
    assert!(
        (moved - at_origin).abs() <= 1.0e-9 * at_origin,
        "moved {moved} vs at origin {at_origin}"
    );
}

#[test]
fn rear_case_flange_over_two_wall_steps_fuse() {
    // A split-line flange seated 1 mm into a half case whose outer wall
    // steps up and down under it: each flange step face is coplanar with the
    // wall's step annulus, and the annulus edge runs partly along the
    // flange's own edge, partly across its face. Reference: the case, plus
    // the flange, less the root strip inside the wall, integrated with
    // 64 x 64 Gauss points per wall piece.
    let tree = parse_fixture(
        &root().join("truck123d/tests/fixtures/rear_case_flange_two_steps_union.tree.json"),
    )
    .expect("recorded flange union");
    let result = realize_tree(&tree).unwrap_or_else(|e| panic!("refused: {e:?}"));
    let measured = measure(result.assembled().expect("assembled")).expect("measurable");
    assert_eq!(measured["invalid_boundary_edges"], 0);
    let volume = truck123d::realize::query::solid_set_facts(&result).volume;
    assert!(
        (volume - 5_458_482.962).abs() <= 1.0e-2,
        "union volume {volume}"
    );
}

#[test]
fn narrow_sectors_sharing_a_cylinder_face_fuse() {
    // Two 9.47 degree revolved sectors meeting on the r = 204 cylinder: the
    // outer one's inner face and the inner one's outer face coincide, facing
    // opposite ways, so the union is the two volumes and both faces go. A
    // fragment's sample on such a narrow face sits on a chord, 0.25 mm off
    // the cylinder; its coincidence must still be found.
    let tree = parse_fixture(
        &root().join("truck123d/tests/fixtures/narrow_sectors_sharing_a_cylinder_union.tree.json"),
    )
    .expect("recorded sector union");
    let TreeNode::Boolean {
        boolean: BooleanNode { a, b, .. },
        ..
    } = &tree
    else {
        panic!("the fixture is one union");
    };
    let volume_of = |node: &TreeNode| -> f64 {
        let result = realize_tree(node).unwrap_or_else(|e| panic!("refused: {e:?}"));
        let measured = measure(result.assembled().expect("assembled")).expect("measurable");
        assert_eq!(measured["invalid_boundary_edges"], 0);
        truck123d::realize::query::solid_set_facts(&result).volume
    };
    let (union, va, vb) = (volume_of(&tree), volume_of(a), volume_of(b));
    assert!(
        (union - (va + vb)).abs() <= 1.0e-9 * union,
        "union {union} is not {va} + {vb}"
    );
}

#[test]
fn a_tilted_cylinder_cut_through_its_axis_by_a_bounding_half_box_is_half() {
    // The box's face holds the cylinder's axis and its other faces bound the
    // cylinder, so two of them touch each cap rim at one point, on a corner
    // of a wall face. The plane meets the wall surface in a curve tangent to
    // the face border there and outside the face elsewhere: a point contact.
    // The intersection is exactly half the cylinder, pi r^2 h / 2.
    let tree = parse_fixture(
        &root().join("truck123d/tests/fixtures/tilted_cylinder_axis_half_box_intersect.tree.json"),
    )
    .expect("recorded half-box intersection");
    let result = realize_tree(&tree).unwrap_or_else(|e| panic!("refused: {e:?}"));
    let measured = measure(result.assembled().expect("assembled")).expect("measurable");
    assert_eq!(measured["invalid_boundary_edges"], 0);
    let volume = truck123d::realize::query::solid_set_facts(&result).volume;
    let half = std::f64::consts::PI * 20.0 * 20.0 * 250.0 / 2.0;
    assert!(
        (volume - half).abs() <= 1.0e-9 * half,
        "volume {volume} vs {half}"
    );
}
