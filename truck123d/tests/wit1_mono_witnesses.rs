//! WIT-1: runtime witnesses on the real monocoque cut.
//!
//! `realize_tree` runs the production cut once; the producer prints the
//! `G-WIT` line next to `G-3C cover:` and this test writes the deterministic
//! snapshot to `loop/geomap/f1__monocoque/wit1.json`.
//!
//! ```console
//! cargo test --profile quick -p truck123d --test wit1_mono_witnesses -- --ignored \
//!   --nocapture --test-threads=1
//! ```

use std::path::PathBuf;
use std::time::Instant;

use serde_json::{Value, json};
use truck_shapeops::boolean::witness::{self, WitnessSnapshot};
use truck123d::realize::realize_tree;
use truck123d::{BooleanNode, ModeValue, TreeNode};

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

fn snapshot_json(snapshot: &WitnessSnapshot) -> Value {
    let events: Vec<Value> = snapshot
        .events
        .iter()
        .map(|((site, what), count)| {
            json!({
                "site": *site,
                "what": *what,
                "count": count,
            })
        })
        .collect();
    let margins: Vec<Value> = snapshot
        .margins
        .iter()
        .map(|(site, record)| {
            json!({
                "site": *site,
                "bins": record.bins,
                "decisions": record.decisions,
                "min_cliff": record.min_cliff,
            })
        })
        .collect();
    json!({
        "events": events,
        "margins": margins,
    })
}

#[test]
#[ignore = "measurement tier: WIT-1 real monocoque cut"]
fn the_real_mono_cut_records_runtime_witnesses() {
    let tree = cut_tree();
    let start = Instant::now();
    match realize_tree(&tree) {
        Ok(set) => eprintln!(
            "WIT-1 realize outcome=constructed members={} ms={}",
            set.len(),
            start.elapsed().as_millis()
        ),
        Err(refusal) => eprintln!(
            "WIT-1 realize outcome=refused stage={:?} ms={}",
            refusal.stage(),
            start.elapsed().as_millis()
        ),
    }

    let snapshot = witness::snapshot();
    eprintln!("{}", witness::g_line(&snapshot));
    let document = json!({
        "schema": "wit1/1",
        "packet": "WIT-1",
        "row": "f1__monocoque",
        "cut": "mono_skin - mono_cavity",
        "witness": snapshot_json(&snapshot),
    });
    let destination = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("loop")
        .join("geomap")
        .join("f1__monocoque")
        .join("wit1.json");
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).expect("the geomap row directory exists");
    }
    let rendered = serde_json::to_string_pretty(&document).expect("the snapshot serializes");
    std::fs::write(&destination, format!("{rendered}\n")).expect("the WIT-1 snapshot is written");
    eprintln!(
        "WIT-1 snapshot events={} margins={} path={}",
        snapshot.events.len(),
        snapshot.margins.len(),
        destination.display()
    );
}
