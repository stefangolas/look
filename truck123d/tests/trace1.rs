//! TRACE-1: the trace 1-cell contract measured on the real rows.
//!
//! The synthetic contract cases (named partner on a three-leaf row, missing
//! partner, two-leaf `partner == 1 - owner`, parity cycle) are unit tests in
//! `truck_shapeops::boolean::nclassify::tests`, because `FragmentGeometry` has
//! a producer-only constructor and cannot be minted from an integration test.
//! This file carries the real-row measurement tier.
//!
//! ```console
//! cargo test --profile quick -p truck123d --test trace1 -- --ignored --nocapture
//! ```

#![deny(clippy::unwrap_used)]

use std::path::PathBuf;
use std::time::Instant;

use serde_json::Value;
use truck123d::realize::realize_tree;
use truck123d::{BooleanNode, ModeValue, TreeNode};

fn fixture(name: &str) -> TreeNode {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("corpus")
        .join("ttc")
        .join("trees")
        .join("f1")
        .join("fixtures");
    let path = if name == "rim_bead" {
        base.join("mono_downstream").join("rim_bead.json")
    } else {
        base.join(name)
    };
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str::<TreeNode>(&text).expect("a recorded corpus tree parses")
}

fn cut() -> TreeNode {
    TreeNode::Boolean {
        boolean: BooleanNode {
            mode: ModeValue::Subtract,
            a: Box::new(fixture("mono_skin.json")),
            b: Box::new(fixture("mono_cavity.json")),
            label: None,
            color: None,
        },
        placement: None,
    }
}

fn union(a: TreeNode, b: TreeNode) -> TreeNode {
    TreeNode::Boolean {
        boolean: BooleanNode {
            mode: ModeValue::Add,
            a: Box::new(a),
            b: Box::new(b),
            label: None,
            color: None,
        },
        placement: None,
    }
}

fn measure(row: &str, tree: &TreeNode) -> Value {
    let started = Instant::now();
    let result = realize_tree(tree);
    let elapsed = started.elapsed().as_millis();
    match result {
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
                serde_json::json!({
                    "faces": faces,
                    "triangles": triangles,
                    "faceted_volume": volume,
                })
            });
            eprintln!("TRACE-1 {row}: CONSTRUCTED ms={elapsed} {measured:?}");
            serde_json::json!({"outcome": "constructed", "ms": elapsed, "result": measured})
        }
        Err(refusal) => {
            let detail = format!("{refusal:?}");
            let predicate = format!(
                "stage={:?} kind={:?} predicate={:?}",
                refusal.stage(),
                refusal.kind(),
                refusal.evidence().predicate
            );
            eprintln!("TRACE-1 {row}: REFUSED ms={elapsed} {predicate}");
            serde_json::json!({
                "outcome": "refused",
                "ms": elapsed,
                "stage": refusal.stage().id(),
                "detail": detail,
                "predicate": predicate,
            })
        }
    }
}

#[test]
#[ignore = "measurement tier"]
fn the_01_blister_row_measures() {
    let tree = union(cut(), fixture("mono_downstream/blister.json"));
    let record = measure("f1/ladder/01_blister", &tree);
    assert_eq!(
        record.get("outcome").and_then(Value::as_str),
        Some("constructed"),
        "the 01_blister row must pass R4 and construct: {record}"
    );
}

#[test]
#[ignore = "measurement tier"]
fn the_02_rim_bead_row_measures() {
    let tree = union(
        union(cut(), fixture("mono_downstream/blister.json")),
        fixture("mono_downstream/rim_bead.json"),
    );
    let record = measure("f1/ladder/02_rim_bead", &tree);
    eprintln!("TRACE-1 02 record: {record}");
}

#[test]
#[ignore = "measurement tier"]
fn the_grown_rim_bead_row_measures() {
    let tree = union(
        fixture("mono_skin.json"),
        fixture("mono_downstream/rim_bead.json"),
    );
    let record = measure("f1/grown/rim_bead_skin", &tree);
    eprintln!("TRACE-1 grown rim_bead record: {record}");
}

#[test]
#[ignore = "measurement tier"]
fn the_00_cut_control_measures() {
    let record = measure("f1/ladder/00_cut", &cut());
    assert_eq!(
        record.get("outcome").and_then(Value::as_str),
        Some("constructed")
    );
    let result = record.get("result").cloned().unwrap_or(Value::Null);
    assert_eq!(result.get("faces").and_then(Value::as_u64), Some(3570));
    assert_eq!(
        result.get("triangles").and_then(Value::as_u64),
        Some(18_038)
    );
}
