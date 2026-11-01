//! GM-3B: the edge/surface image measurement on the real cut.
//!
//! Builds `mono_skin - mono_cavity` exactly as the G-2 real-cut test does and
//! writes the read-only L1-L4 measurement document. The measurement runs in two
//! fresh processes and the two documents must be byte-identical. The production
//! lines (`G-2 `, `G-3C cover:`, `G-3C2 `, `G-3B R3:`) are collected from both
//! child processes and must agree.
//!
//! ```console
//! cargo test --profile quick -p truck123d --test gm3b_edge_surface_images -- --nocapture
//! ```

use std::path::PathBuf;
use std::process::Command;

use truck123d::realize::{gm3b_measure, realize_tree};
use truck123d::{BooleanNode, ModeValue, TreeNode};

const TEST_NAME: &str = "the_real_mono_cut_has_measurable_edge_surface_images";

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
    gm3b_measure(&tree).expect("the GM-3B measurement runs")
}

fn output_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("loop")
        .join("geomap")
        .join("f1__monocoque")
        .join("gm3b.json")
}

fn l0_lines(output: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(output)
        .lines()
        .filter(|line| {
            line.starts_with("G-2 ")
                || line.starts_with("G-3C cover:")
                || line.starts_with("G-3C2 ")
                || line.starts_with("G-3B R3:")
        })
        .map(str::to_string)
        .collect()
}

#[test]
fn the_real_mono_cut_has_measurable_edge_surface_images() {
    if std::env::var("GM3B_CHILD").as_deref() == Ok("1") {
        let document = run_once();
        let path = std::env::var("GM3B_OUT").expect("the child output path");
        std::fs::write(&path, document).expect("the child writes its document");
        return;
    }

    let exe = std::env::current_exe().expect("the test binary path");
    let mut outputs = Vec::new();
    let mut production_runs = Vec::new();
    for run in 1..=2 {
        let path = std::env::temp_dir().join(format!("gm3b_run_{run}.json"));
        let output = Command::new(&exe)
            .arg("--exact")
            .arg(TEST_NAME)
            .arg("--nocapture")
            .env("GM3B_CHILD", "1")
            .env("GM3B_OUT", &path)
            .output()
            .expect("the fresh-process run starts");
        assert!(
            output.status.success(),
            "the child run failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        outputs.push(std::fs::read(&path).expect("the child document is readable"));
        let mut lines = l0_lines(&output.stdout);
        lines.extend(l0_lines(&output.stderr));
        production_runs.push(lines);
    }
    assert_eq!(
        outputs[0], outputs[1],
        "the GM-3B document is byte-identical on 2 fresh processes"
    );
    assert_eq!(
        production_runs[0], production_runs[1],
        "the L0 production lines are identical on 2 fresh processes"
    );
    for line in &production_runs[0] {
        eprintln!("GM-3B L0 {line}");
    }
    let destination = output_path();
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).expect("the geomap directory exists");
    }
    std::fs::write(&destination, &outputs[0]).expect("the gm3b document is written");
    eprintln!(
        "GM-3B determinism: identical=true (2 fresh processes) bytes={} path={}",
        outputs[0].len(),
        destination.display()
    );
}
