//! G-2: the real monocoque cut through the production realization path.
//!
//! Builds `mono_skin - mono_cavity` from the two recorded fixtures as
//! `scratch/bd_boolean_probe.py` does and runs `realize::realize_tree` in two
//! fresh processes (the in-process memo would otherwise hide the second run).
//! The float-cover L1-L5 counters are printed by the shapeops producer on the
//! same run; this test prints the L6/L7 outcome (R3-R6 verdict, determinism).
//!
//! ```console
//! cargo test --profile quick -p truck123d --test g2_mono_cut_graded_cover \
//!     -- --nocapture
//! ```

use std::path::PathBuf;
use std::process::Command;

use truck123d::realize::realize_tree;
use truck123d::{BooleanNode, ModeValue, TreeNode};

const TEST_NAME: &str = "the_real_mono_cut_realizes_through_the_graded_cover";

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
            label: None,
            color: None,
        },
        placement: None,
    }
}

fn run_once() -> String {
    let tree = cut_tree();
    let result = realize_tree(&tree);
    match &result {
        Ok(set) => format!(
            "G-2 L6 realize_tree: CONSTRUCTED members={} set={set:?}",
            set.len()
        ),
        Err(refusal) => format!(
            "G-2 L6 realize_tree: REFUSED stage={:?} refusal={refusal:?}",
            refusal.stage()
        ),
    }
}

fn g2_lines(output: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(output)
        .lines()
        .filter(|line| line.starts_with("G-2 "))
        .map(str::to_string)
        .collect()
}

#[test]
fn the_real_mono_cut_realizes_through_the_graded_cover() {
    // The child runs the production tree once; its fresh process is the
    // determinism unit (the parent's in-process memo is not).
    if std::env::var("G2_CHILD").as_deref() == Ok("1") {
        let verdict = run_once();
        eprintln!("{verdict}");
        return;
    }

    let exe = std::env::current_exe().expect("the test binary path");
    let mut outputs = Vec::new();
    for run in 1..=2 {
        let output = Command::new(&exe)
            .arg("--exact")
            .arg(TEST_NAME)
            .arg("--nocapture")
            .env("G2_CHILD", "1")
            .output()
            .expect("the fresh-process run starts");
        assert!(
            output.status.success(),
            "the child run failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let mut lines = g2_lines(&output.stdout);
        lines.extend(g2_lines(&output.stderr));
        eprintln!("G-2 L7 fresh-process run {run}: lines={}", lines.len());
        for line in &lines {
            if line.contains("march_outcomes=") {
                eprintln!("G-2 L2 {line}");
            }
            if line.contains("dangling_before_march=") {
                eprintln!("G-2 L3 {line}");
            }
            if line.starts_with("G-2 cover:") {
                eprintln!("G-2 L4 {line}");
            } else if line.starts_with("G-2 R3:") {
                eprintln!("G-2 L5 {line}");
            } else if !line.contains("march_outcomes=") && !line.contains("dangling_before_march=")
            {
                eprintln!("{line}");
            }
        }
        outputs.push(lines);
    }
    assert_eq!(
        outputs[0], outputs[1],
        "the cover census, R3 fragment count and the R4-R6 verdict are identical on 2x (L7)"
    );
    eprintln!("G-2 L7 determinism: identical=true (2 fresh processes)");
}
