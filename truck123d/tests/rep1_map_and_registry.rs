//! REP-1: the map and representation registry must be impossible to let go
//! stale.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use truck_epistemics::realize::{Stage, StageOutcome, stage_trace};
use truck123d::realize::{STAGES, realize_tree};
use truck123d::{BooleanNode, ModeValue, TreeNode};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .canonicalize()
        .expect("the repository root exists")
}

fn realize_source() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("realize")
        .join("mod.rs");
    fs::read_to_string(&path).expect("realize/mod.rs is readable")
}

fn map_links() -> Vec<String> {
    let path = repo_root().join("loop/assembly/realize.yaml");
    let text = fs::read_to_string(&path).expect("realize.yaml is readable");
    text.lines()
        .filter_map(|line| line.trim_start().strip_prefix("- id:"))
        .map(|rest| rest.trim().to_string())
        .collect()
}

fn stage_calls(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    for needle in ["stage_run(", "stage("] {
        for (index, _) in source.match_indices(needle) {
            let end = (index + 240).min(source.len());
            let window = &source[index..end];
            if let Some(at) = window.find("Stage::R") {
                let digit = window[at + "Stage::R".len()..].chars().next();
                if let Some(digit) = digit {
                    out.push(format!("R{digit}"));
                }
            }
        }
    }
    out
}

#[test]
fn every_stage_call_is_a_map_link_and_back() {
    let links = map_links();
    let prefixes: HashSet<String> = links
        .iter()
        .map(|link| link.split('-').next().unwrap_or(link).to_string())
        .collect();
    let calls = stage_calls(&realize_source());
    assert!(!calls.is_empty(), "the composed entry runs stages");

    for stage in &calls {
        assert!(
            prefixes.contains(stage),
            "stage call {stage} is not a realize.yaml link"
        );
    }
    let counts: BTreeMap<&str, usize> = {
        let mut map = BTreeMap::new();
        for stage in &calls {
            *map.entry(stage.as_str()).or_insert(0) += 1;
        }
        map
    };
    for stage in ["R0", "R1", "R2", "R3", "R4", "R5", "R6", "R7", "R8"] {
        assert!(
            counts.get(stage).copied().unwrap_or(0) >= 1,
            "map link {stage} is not called by any stage wrapper"
        );
    }
    for stage in ["R2", "R3", "R4", "R5", "R6", "R8"] {
        assert_eq!(
            counts.get(stage).copied().unwrap_or(0),
            1,
            "map link {stage} must have exactly one stage wrapper"
        );
    }
}

fn corpus_part(name: &str) -> TreeNode {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("corpus")
        .join("ttc")
        .join("trees")
        .join("f1")
        .join("fixtures")
        .join(name);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    match serde_json::from_str::<TreeNode>(&text).expect("a recorded corpus tree parses") {
        part @ TreeNode::Part { .. } => part,
        other => panic!("{name} is not a single part: {other:?}"),
    }
}

fn mono_cut() -> TreeNode {
    TreeNode::Boolean {
        boolean: BooleanNode {
            mode: ModeValue::Subtract,
            a: Box::new(corpus_part("mono_skin.json")),
            b: Box::new(corpus_part("mono_cavity.json")),
        },
        placement: None,
    }
}

#[test]
fn the_mono_cut_trace_is_a_prefix_of_the_map() {
    // Amended 2026-11-05 (orchestrator, EC-1): the cut used to refuse at R4 and
    // this test required that. Since EC-1 the cut constructs. The property
    // under test is unchanged: the collapsed stage trace is a prefix of the
    // map's link order and every stage before the last is ok. A refusal must
    // still be the last stage with its kind; a construction must have run through R6
    // (assembly), all ok.
    let tree = mono_cut();
    let outcome = realize_tree(&tree);
    let trace = stage_trace();
    assert!(!trace.is_empty(), "the mono cut records its stages");

    let mut stages = Vec::new();
    for entry in &trace {
        if stages.last().copied() != Some(entry.stage) {
            stages.push(entry.stage);
        }
    }
    let expected: Vec<_> = STAGES.iter().take(stages.len()).copied().collect();
    assert_eq!(
        stages, expected,
        "the collapsed trace must be a prefix of the map's link order"
    );
    assert!(
        trace[..trace.len() - 1]
            .iter()
            .all(|entry| entry.outcome == StageOutcome::Ok),
        "every stage before the last must be ok: {trace:?}"
    );
    let last = &trace[trace.len() - 1];
    match outcome {
        Err(refusal) => {
            assert_eq!(last.stage, refusal.stage(), "the last stage is the refusal");
            assert_eq!(
                last.outcome,
                StageOutcome::Refused(refusal.kind()),
                "the last outcome is the refusal's kind"
            );
            let residual = refusal.evidence().residual.as_deref().unwrap_or("");
            assert!(
                residual.contains(refusal.stage().id()) || residual.is_empty(),
                "the refusal residual names its stage: {residual:?}"
            );
        }
        Ok(_) => {
            assert!(
                stages.contains(&Stage::R6),
                "a constructed cut ran through assembly (R6): {stages:?}"
            );
            assert_eq!(last.outcome, StageOutcome::Ok, "the last stage is ok");
        }
    }

    let path = repo_root().join("loop/registry/mono_stage_trace.json");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("the registry directory exists");
    }
    fs::write(
        &path,
        serde_json::to_string_pretty(&trace).expect("the trace serializes") + "\n",
    )
    .expect("the trace is written");
}

fn repscan_binary() -> PathBuf {
    if let Ok(path) = std::env::var("REPSCAN_BIN") {
        return PathBuf::from(path);
    }
    let exe = std::env::current_exe().expect("the test binary path");
    let profile_dir = exe
        .parent()
        .and_then(Path::parent)
        .expect("target/<profile>/deps/<test>");
    let candidates = [
        profile_dir.join("repscan.exe"),
        profile_dir.join("repscan"),
        repo_root().join("target/quick/repscan.exe"),
        repo_root().join("target/debug/repscan.exe"),
        repo_root().join("target/release/repscan.exe"),
    ];
    for candidate in candidates {
        if candidate.exists() {
            return candidate;
        }
    }
    panic!("repscan is not built; build it with `cargo build -p repscan`");
}

#[test]
fn registry_json_is_fresh() {
    let bin = repscan_binary();
    let out = std::env::temp_dir().join(format!(
        "repscan-registry-{}-{}.json",
        std::process::id(),
        std::thread::current().name().unwrap_or("test")
    ));
    let status = Command::new(&bin)
        .arg("--emit")
        .arg(&out)
        .current_dir(repo_root())
        .status()
        .expect("repscan starts");
    assert!(status.success(), "repscan --emit succeeds");
    let fresh = fs::read_to_string(&out).expect("the fresh registry is readable");
    let committed = fs::read_to_string(repo_root().join("loop/registry/registry.json"))
        .expect("the committed registry is readable");
    assert_eq!(
        committed, fresh,
        "loop/registry/registry.json is stale; re-run repscan --emit"
    );
    let _ = fs::remove_file(out);
}

#[test]
fn repscan_controls_fail_as_expected() {
    let bin = repscan_binary();
    let check = Command::new(&bin)
        .arg("--check")
        .current_dir(repo_root())
        .status()
        .expect("repscan starts");
    assert!(check.success(), "the tree passes repscan --check");

    let controls = [
        "tagless",
        "bad-tag",
        "dangling-from",
        "address-key",
        "ratchet",
        "failopen-default",
        "failopen-loss",
        "failopen-trait",
        "failopen-verdict",
    ];
    for control in controls {
        let output = Command::new(&bin)
            .arg("--control")
            .arg(control)
            .current_dir(repo_root())
            .output()
            .expect("repscan starts");
        assert!(
            output.status.success(),
            "control {control} must make the check fail as expected: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
