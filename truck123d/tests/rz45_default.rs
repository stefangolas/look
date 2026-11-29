//! RZ-45: the realize pipeline is the default and `LOOK_REALIZE=0` is the
//! escape hatch. The legacy row outcome is the landed `tree_facts` measurement;
//! the door's zero-flag route must still call `bd_facts` with that row and
//! preserve the recorded spline net at the kernel boundary.

use std::path::Path;
use std::process::Command;

use truck123d::{PartSpec, SolidSpec, TreeNode, tree_facts};

fn corpus_ttc_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("corpus")
        .join("ttc")
}

fn analytic_box_row() -> TreeNode {
    TreeNode::Part {
        part: PartSpec {
            scale: None,
            solid: SolidSpec::Box {
                length: 2.0,
                width: 2.0,
                height: 2.0,
            },
            x: 0.0,
            y: 0.0,
            z: 0.0,
            rz: 0.0,
            rotation: None,
            mirror: None,
            label: None,
            color: None,
        },
    }
}

/// The door routing probe: a stub native module records which entry the door
/// calls and the exact JSON it receives. `LOOK_REALIZE` is unset by default;
/// only the explicit zero keeps the legacy `bd_facts` route.
const ROUTE_SCRIPT: &str = r#"
import json, os, sys
sys.path.insert(0, sys.argv[1])
import door

class Stub:
    def __init__(self):
        self.calls = []
    def bd_facts(self, text):
        self.calls.append(("bd_facts", text))
        return json.dumps({"ok": True, "legacy": "bd_facts", "volume": 8.0})
    def bd_realize(self, text):
        self.calls.append(("bd_realize", text))
        return json.dumps({"ok": True, "kind": "realized", "witness": 7})

stub = Stub()
door._T123D = stub
with open(sys.argv[2], encoding="utf-8") as handle:
    row = json.load(handle)
out = door._kernel_facts(row)
print(json.dumps({
    "route": stub.calls[0][0],
    "received": stub.calls[0][1],
    "returned": out,
    "flag": bool(door._REALIZE),
}))
"#;

fn run_route(row: &TreeNode, flag: Option<&str>) -> serde_json::Value {
    let path = std::env::temp_dir().join(format!(
        "rz45_row_{}_{}.json",
        std::process::id(),
        if flag.is_some() { "legacy" } else { "realize" }
    ));
    std::fs::write(&path, serde_json::to_vec(row).expect("row json"))
        .expect("the row scratch file is writable");
    let mut command = Command::new("python");
    command
        .arg("-c")
        .arg(ROUTE_SCRIPT)
        .arg(corpus_ttc_dir())
        .arg(&path);
    match flag {
        Some(value) => {
            command.env("LOOK_REALIZE", value);
        }
        None => {
            command.env_remove("LOOK_REALIZE");
        }
    }
    let output = command.output().expect("spawn door python");
    let _ = std::fs::remove_file(&path);
    assert!(
        output.status.success(),
        "door python failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("door route json")
}

#[test]
fn look_realize_defaults_on_and_zero_keeps_the_legacy_route() {
    let row = analytic_box_row();
    let legacy = run_route(&row, Some("0"));
    assert_eq!(legacy["flag"], serde_json::json!(false));
    assert_eq!(legacy["route"], serde_json::json!("bd_facts"));

    let realized = run_route(&row, None);
    assert_eq!(realized["flag"], serde_json::json!(true));
    assert_eq!(realized["route"], serde_json::json!("bd_realize"));
}

#[test]
fn the_legacy_row_outcome_is_unchanged_and_the_net_crosses_the_boundary() {
    // The legacy outcome is the native facts measurement (the landed
    // `bd_facts` engine); record it independently of the door.
    let row = analytic_box_row();
    let legacy = tree_facts(&row).expect("the analytic row measures");
    assert!((legacy.volume - 8.0).abs() < 1e-9, "{:?}", legacy.volume);
    assert_eq!(legacy.volume_bracket, [8.0, 8.0]);

    // One recorded row with a real multi-span OCC net: under LOOK_REALIZE=0
    // the door still routes this row to bd_facts and hands it over verbatim.
    let text = std::fs::read_to_string(
        corpus_ttc_dir()
            .join("trees")
            .join("f1")
            .join("fixtures")
            .join("mono_skin.json"),
    )
    .expect("the recorded mono skin row is readable");
    let recorded: TreeNode = serde_json::from_str(&text).expect("the recorded row parses");
    let result = run_route(&recorded, Some("0"));
    assert_eq!(result["route"], serde_json::json!("bd_facts"));
    let returned: serde_json::Value =
        serde_json::from_str(result["returned"].as_str().expect("returned json"))
            .expect("the legacy outcome parses");
    assert_eq!(returned["legacy"], serde_json::json!("bd_facts"));
    let received: serde_json::Value =
        serde_json::from_str(result["received"].as_str().expect("received json"))
            .expect("the boundary json parses");
    assert!(
        received.to_string().contains("\"net\""),
        "the recorded spline net must cross the kernel boundary"
    );
}
