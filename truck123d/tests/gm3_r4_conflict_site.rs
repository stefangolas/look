//! GM-3: the R4 conflict site and slit-chain measurement on the real cut.
//!
//! Builds `mono_skin - mono_cavity` exactly as the G-2 real-cut test does and
//! writes the read-only L1-L5 measurement document. The measurement runs in two
//! fresh processes and the two documents must be byte-identical.
//!
//! ```console
//! cargo test --profile quick -p truck123d --test gm3_r4_conflict_site -- --nocapture
//! ```

use std::path::PathBuf;
use std::process::Command;

use truck123d::realize::{gm3_measure, realize_tree};
use truck123d::{BooleanNode, ModeValue, TreeNode};

const TEST_NAME: &str = "the_real_mono_cut_has_a_measurable_r4_conflict_site";

fn corpus_part(name: &str) -> TreeNode {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("corpus")
        .join("ttc")
        .join("trees")
        .join("f1")
        .join("fixtures")
        .join(name);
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

fn run_once() -> String {
    let tree = cut_tree();
    // Run the production door first so the L0 production lines are emitted by
    // this process. The measurement below never changes it.
    let _ = realize_tree(&tree);
    gm3_measure(&tree).expect("the GM-3 measurement runs")
}

fn output_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("loop")
        .join("geomap")
        .join("f1__monocoque")
        .join("gm3.json")
}

#[test]
fn the_real_mono_cut_has_a_measurable_r4_conflict_site() {
    if std::env::var("GM3_CHILD").as_deref() == Ok("1") {
        let document = run_once();
        let path = std::env::var("GM3_OUT").expect("the child output path");
        std::fs::write(&path, document).expect("the child writes its document");
        return;
    }

    let exe = std::env::current_exe().expect("the test binary path");
    let mut outputs = Vec::new();
    for run in 1..=2 {
        let path = std::env::temp_dir().join(format!("gm3_run_{run}.json"));
        let output = Command::new(&exe)
            .arg("--exact")
            .arg(TEST_NAME)
            .arg("--nocapture")
            .env("GM3_CHILD", "1")
            .env("GM3_OUT", &path)
            .output()
            .expect("the fresh-process run starts");
        assert!(
            output.status.success(),
            "the child run failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        outputs.push(std::fs::read(&path).expect("the child document is readable"));
    }
    assert_eq!(
        outputs[0], outputs[1],
        "the GM-3 document is byte-identical on 2 fresh processes"
    );
    let destination = output_path();
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).expect("the geomap directory exists");
    }
    std::fs::write(&destination, &outputs[0]).expect("the gm3 document is written");
    eprintln!(
        "GM-3 L5 determinism: identical=true (2 fresh processes) bytes={} path={}",
        outputs[0].len(),
        destination.display()
    );
}
