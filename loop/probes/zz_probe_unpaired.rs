use std::path::PathBuf;
use truck123d::{BooleanNode, ModeValue, TreeNode};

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

#[test]
fn zz_probe_unpaired_cells() {
    let report = truck123d::realize::probe_unpaired_cells(&cut_tree()).expect("probe runs");
    println!("{report}");
}
