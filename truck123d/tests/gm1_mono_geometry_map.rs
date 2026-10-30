//! GM-1: the monocoque cut's geometry map.
//!
//! Builds `mono_skin - mono_cavity` exactly as `g2_mono_cut_graded_cover.rs`
//! does, runs the read-only geometry-map census twice, and writes
//! `loop/geomap/f1_monocoque.json`. The map is measurement only: it reads the
//! production leaves, R2 contacts, the upgraded cover, R3 fragments and the
//! production R4 seed/adjacency rules without changing any of them.
//!
//! ```console
//! cargo test --profile quick -p truck123d --test gm1_mono_geometry_map \
//!     -- --nocapture
//! ```

use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

use truck123d::realize::geometry_map;
use truck123d::{BooleanNode, ModeValue, TreeNode};

const TEST_NAME: &str = "the_monocoque_cut_geometry_map_is_deterministic_and_complete";

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("corpus")
        .join("ttc")
        .join("trees")
        .join("f1")
        .join("fixtures")
        .join(name)
}

fn corpus_part(name: &str) -> TreeNode {
    let path = fixture_path(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    match serde_json::from_str::<TreeNode>(&text).expect("a recorded corpus tree parses") {
        part @ TreeNode::Part { .. } => part,
        other => panic!("{name} is not a single part: {other:?}"),
    }
}

fn cut_tree() -> TreeNode {
    TreeNode::Boolean {
        boolean: BooleanNode {
            mode: ModeValue::Subtract,
            a: Box::new(corpus_part("mono_skin.json")),
            b: Box::new(corpus_part("mono_cavity.json")),
        },
        placement: None,
    }
}

/// The fixture file hash (FNV-1a 64, the small deterministic identity used by
/// the map header; not a cryptographic digest).
fn fnv1a(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn base_sha() -> String {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let output = Command::new("git")
        .arg("-C")
        .arg(&manifest)
        .arg("rev-parse")
        .arg("HEAD")
        .output();
    match output {
        Ok(output) if output.status.success() => {
            String::from_utf8_lossy(&output.stdout).trim().to_string()
        }
        _ => "unknown".to_string(),
    }
}

fn pair_matches(pair: &serde_json::Value, left: u64, right: u64) -> bool {
    let Some(values) = pair.as_array() else {
        return false;
    };
    if values.len() != 2 {
        return false;
    }
    let a = values[0].as_u64();
    let b = values[1].as_u64();
    matches!((a, b), (Some(a), Some(b)) if (a == left && b == right) || (a == right && b == left))
}

#[test]
fn the_monocoque_cut_geometry_map_is_deterministic_and_complete() {
    let tree = cut_tree();

    let started = Instant::now();
    let first = geometry_map(&tree).expect("the geometry map runs");
    let wall_seconds = started.elapsed().as_secs_f64();
    let second = geometry_map(&tree).expect("the geometry map runs a second time (H3)");
    assert_eq!(
        first, second,
        "H3: the geometry map is byte-identical on two fresh in-process runs"
    );

    let mut document: serde_json::Value =
        serde_json::from_str(&first).expect("the geometry map is valid JSON");
    let skin = fixture_path("mono_skin.json");
    let cavity = fixture_path("mono_cavity.json");
    let skin_bytes = std::fs::read(&skin).expect("the skin fixture is readable");
    let cavity_bytes = std::fs::read(&cavity).expect("the cavity fixture is readable");
    let tau_in = document
        .get("tau_in")
        .and_then(serde_json::Value::as_f64)
        .expect("the map header carries tau_in");
    let root = document.as_object_mut().expect("the map is a JSON object");
    root.insert(
        "header".to_string(),
        serde_json::json!({
            "base": base_sha(),
            "commit": "packet/GM-1 working tree",
            "fixtures": {
                "corpus/ttc/trees/f1/fixtures/mono_skin.json": fnv1a(&skin_bytes),
                "corpus/ttc/trees/f1/fixtures/mono_cavity.json": fnv1a(&cavity_bytes),
            },
            "command": "cargo test --profile quick -p truck123d --test gm1_mono_geometry_map -- --nocapture",
            "wall_seconds": wall_seconds,
            "tau_in": tau_in,
            "test": TEST_NAME,
        }),
    );

    // H1/H3 structural controls read from the real map: every leaf closed, the
    // fragment grades sum to the fragment count, and the known R4 refusal pair
    // is itemized by the non-refusing census.
    let leaves = document["leaves"]
        .as_array()
        .expect("the map carries the leaf section");
    assert!(!leaves.is_empty(), "the cut carries leaves");
    assert!(
        leaves
            .iter()
            .all(|leaf| leaf["closed"].as_bool() == Some(true)),
        "every production leaf is closed"
    );
    let fragments = &document["fragments"];
    let fragment_count = fragments["count"].as_u64().expect("a fragment count");
    let grade_total = fragments["grade"]["certified"].as_u64().unwrap_or(0)
        + fragments["grade"]["snapped"].as_u64().unwrap_or(0)
        + fragments["grade"]["float_decided"].as_u64().unwrap_or(0);
    assert_eq!(
        fragment_count, grade_total,
        "every fragment carries exactly one grade"
    );
    let disagreement_count = document["handoff"]["R4"]["disagreement_count"]
        .as_u64()
        .expect("the R4 census counts every disagreement");
    assert!(
        disagreement_count > 0,
        "the census must reproduce the production R4 refusal"
    );
    let disagreeing = document["handoff"]["R4"]["disagreeing_pairs"]
        .as_array()
        .expect("the R4 census itemizes every disagreeing pair");
    assert_eq!(
        disagreeing.len() as u64,
        disagreement_count,
        "every disagreeing pair is itemized (no truncation)"
    );
    assert!(
        disagreeing
            .iter()
            .any(|row| pair_matches(&row["pair"], 3836, 3922)),
        "the production refusal pair 3836/3922 is itemized"
    );

    let output = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("loop")
        .join("geomap")
        .join("f1_monocoque.json");
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent).expect("the geomap directory is creatable");
    }
    let mut text = serde_json::to_string_pretty(&document).expect("the map serializes");
    text.push('\n');
    std::fs::write(&output, text).unwrap_or_else(|e| panic!("{}: {e}", output.display()));
    eprintln!(
        "GM-1 geometry map: {} written (fragments={}, R4 disagreements={})",
        output.display(),
        fragment_count,
        disagreement_count
    );
}
