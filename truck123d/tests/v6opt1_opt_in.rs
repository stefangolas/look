//! V6OPT-1: the V6 cross-engine volume check is opt-in.
//!
//! `LOOK_V6_CHECK=1` is the only way production code reaches `v6_volume_check`;
//! the default door and the composed entry skip it. These tests serialize on a
//! process mutex because the environment and the run counter are process-wide.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use truck123d::realize::{realize_tree, v6_runs};
use truck123d::{BooleanNode, ModeValue, PartSpec, SolidSpec, TreeNode};

fn env_lock() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Sets (or clears) `LOOK_V6_CHECK` for the test and restores it on drop.
struct ScopedV6;

impl ScopedV6 {
    fn set(enabled: bool) -> Self {
        if enabled {
            unsafe { std::env::set_var("LOOK_V6_CHECK", "1") };
        } else {
            unsafe { std::env::remove_var("LOOK_V6_CHECK") };
        }
        ScopedV6
    }
}

impl Drop for ScopedV6 {
    fn drop(&mut self) {
        unsafe { std::env::remove_var("LOOK_V6_CHECK") };
    }
}

fn analytic_box() -> TreeNode {
    TreeNode::Part {
        part: PartSpec {
            scale: None,
            solid: SolidSpec::Box {
                length: 2.0, // H-3
                width: 2.0,  // H-3
                height: 2.0, // H-3
            },
            x: 0.0,  // H-3
            y: 0.0,  // H-3
            z: 0.0,  // H-3
            rz: 0.0, // H-3
            rotation: None,
            mirror: None,
            label: None,
            color: None,
        },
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

#[test]
fn realize_tree_skips_v6_by_default() {
    let _guard = env_lock();
    let _env = ScopedV6::set(false);
    let tree = analytic_box();
    let before = v6_runs();
    realize_tree(&tree).expect("the analytic row constructs");
    assert_eq!(
        v6_runs(),
        before,
        "V6 must not run when LOOK_V6_CHECK is unset"
    );
}

#[test]
fn realize_tree_runs_v6_once_when_opted_in() {
    let _guard = env_lock();
    let _env = ScopedV6::set(true);
    let tree = analytic_box();
    let before = v6_runs();
    realize_tree(&tree).expect("the analytic row constructs");
    assert_eq!(v6_runs() - before, 1, "V6 runs exactly once when opted in");
}

#[test]
#[ignore = "measurement tier"]
fn the_monocoque_cut_times_realize_tree_without_v6() {
    let _guard = env_lock();
    let _env = ScopedV6::set(false);
    let tree = cut_tree();
    let started = std::time::Instant::now();
    let outcome = realize_tree(&tree);
    let seconds = started.elapsed().as_secs_f64(); // H-3
    match outcome {
        Ok(set) => eprintln!(
            "V6OPT-1 mono realize_tree (V6 off): {seconds:.3} s, members={}",
            set.len()
        ),
        Err(refusal) => eprintln!(
            "V6OPT-1 mono realize_tree (V6 off): {seconds:.3} s, REFUSED {:?}",
            refusal.stage()
        ),
    }
}
