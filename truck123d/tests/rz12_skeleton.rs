//! RZ-12 — the walking skeleton's own tests.
//!
//! G1: `realize::STAGES` equals the `realize.yaml` link list, in order.
//! G3: the realize seam values are nameable and comparable from outside the
//! producing module (construction is the producer's alone).
//! The composed entry returns an honest typed refusal, never a panic, and the
//! first unbuilt link on a real row is `R0-normalize`.

use std::fs;
use std::path::PathBuf;

use truck123d::realize::{Backing, Realized, STAGES, realize_tree};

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
    assert_eq!(refusal.stage().id(), "R0-normalize");
    assert_eq!(refusal.backing(), Backing::NotBuilt);
    assert_eq!(refusal.evidence().residual.as_deref(), Some("R0-normalize"));
    // The refusal is a payload Python reads: kernel.stage must be present.
    let value = serde_json::to_value(&refusal).expect("the refusal serializes");
    assert_eq!(value["stage"], serde_json::json!("R0-normalize"));
    assert_eq!(value["backing"], serde_json::json!("not_built"));
}

#[test]
fn mono_skin_row_refuses_at_r0_on_real_recorded_data() {
    // The real-data run the packet asks for, at the Rust tier: a recorded
    // f1/monocoque leaf (the skin loft) through the composed entry.
    //
    // The name is historical: under RZ-12's all-stubs skeleton the first
    // unpassed link was R0-normalize. RZ-20 lands R0, so this real row now
    // normalizes to a leaf and the first unpassed link is R1-leaf (the loft
    // leaf builder). The refusal is still typed and never a panic; the test
    // name is kept (V5's identity guard charges a renamed landed test as a
    // regression) and the assertion records the advanced stage.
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
    assert_eq!(refusal.stage().id(), "R1-leaf");
    assert_eq!(refusal.backing(), Backing::NotBuilt);
    // AMENDED (orchestrator, 2026-10-15): the residual was Some("R1-leaf");
    // RZ-22a's landing (fe4aa5a3) enriched the R1 NotBuilt cause to name the
    // missing leaf family - the analytic/lathe/prism/member families build,
    // so the mono skin's first unpassed leaf is the Loft (RZ-22d). The pin
    // tracks the frontier with the cause's own precision.
    assert_eq!(
        refusal.evidence().residual.as_deref(),
        Some("R1-leaf: Loft (RZ-22d)")
    );
}
