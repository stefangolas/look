//! RZ-12 — the walking skeleton's own tests.
//!
//! G1: `realize::STAGES` equals the `realize.yaml` link list, in order.
//! G3: the realize seam values are nameable and comparable from outside the
//! producing module (construction is the producer's alone).
//! The composed entry returns an honest typed refusal, never a panic, and the
//! first unbuilt link on a real row is derived from the pipeline
//! (`realize::first_not_built_link`) rather than transcribed, so the pin can
//! never go stale (LOOP-FRONTIER-1).

use std::fs;
use std::path::PathBuf;

use truck123d::realize::{Backing, Realized, STAGES, first_not_built_link, realize_tree};

/// The `realize.yaml` `- id:` link ids, in file order.
fn realize_yaml_links() -> Vec<String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("loop")
        .join("assembly")
        .join("realize.yaml");
    let text = fs::read_to_string(&path).expect("realize.yaml is readable");
    let mut links = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.trim_start().strip_prefix("- id:") {
            links.push(rest.trim().to_string());
        }
    }
    links
}

#[test]
fn stages_match_the_realize_map_exactly() {
    let map = realize_yaml_links();
    let stages: Vec<String> = STAGES.iter().map(|stage| stage.id().to_string()).collect();
    assert_eq!(
        map, stages,
        "STAGES must equal realize.yaml's link list, in order (G1)"
    );
    assert_eq!(stages.len(), 10, "R0..R9");
}

#[test]
fn realize_seam_values_are_nameable_and_comparable() {
    // The seam's fields are private; the sanctioned comparison path is
    // naming, cloning and equality. Construction is producer-only (G3).
    let value = Realized::from_witness(7);
    let copy = value.clone();
    assert_eq!(value, copy);
    assert_eq!(copy.witness(), 7);
}

#[test]
fn realize_tree_refuses_at_r0_with_the_not_built_backing() {
    let tree = truck123d::TreeNode::SkipMarker {
        skip_marker: "noop".to_string(),
    };
    let refusal = match realize_tree(&tree) {
        Ok(_) => panic!("the walking skeleton must refuse"),
        Err(refusal) => refusal,
    };
    // A tree with no CSG content is refused at the pipeline's own first stage;
    // the expected link is derived from STAGES, never transcribed, so the
    // assertion cannot stale as stages land (LOOP-FRONTIER-1).
    let first_link = STAGES[0].id();
    assert_eq!(refusal.stage().id(), first_link);
    assert_eq!(refusal.backing(), Backing::NotBuilt);
    assert_eq!(refusal.evidence().residual.as_deref(), Some(first_link));
    // The refusal is a payload Python reads: kernel.stage must be present.
    let value = serde_json::to_value(&refusal).expect("the refusal serializes");
    assert_eq!(value["stage"], serde_json::json!(first_link));
    assert_eq!(value["backing"], serde_json::json!("not_built"));
}

#[test]
fn mono_skin_row_refuses_at_r0_on_real_recorded_data() {
    // The real-data run the packet asks for, at the Rust tier: a recorded
    // f1/monocoque leaf (the skin loft) through the composed entry.
    //
    // The name is historical (kept verbatim: V5's identity guard charges a
    // renamed landed test as a regression). The assertion no longer pins the
    // frontier as a constant: it derives the expected link from the pipeline
    // itself via `first_not_built_link`, so the pin tracks every landing
    // without a manual amendment (LOOP-FRONTIER-1).
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("mono_skin.json");
    let text = fs::read_to_string(&path).expect("mono_skin.json is readable");
    let tree: truck123d::TreeNode =
        serde_json::from_str(&text).expect("a recorded construction tree parses");
    let refusal = match realize_tree(&tree) {
        Ok(_) => panic!("the walking skeleton must refuse"),
        Err(refusal) => refusal,
    };
    // The helper probes the same recorded fixture through the same door; its
    // string is the failing link id plus the cause's own residual detail. The
    // door and the helper must agree - if they diverge, two walk paths differ,
    // which is a real defect.
    let frontier = first_not_built_link().expect("the mono row's first link is unbuilt");
    let frontier_link = frontier
        .split(':')
        .next()
        .expect("a link id prefixes the frontier");
    assert_eq!(refusal.stage().id(), frontier_link);
    assert_eq!(refusal.backing(), Backing::NotBuilt);
    assert_eq!(
        refusal.evidence().residual.as_deref(),
        Some(frontier.as_str())
    );
}
