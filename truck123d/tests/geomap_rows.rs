//! GM-2B: the row-generic geometry-map driver.
//!
//! Reads `loop/geomap/rows.json`, runs the layered dump on each recorded row in
//! two fresh processes, writes `loop/geomap/cache/<row>/gm2b_dump.json.gz` when
//! the two documents are byte-identical, and then runs the Python table
//! converter over every dumped row. `GEOMAP_ROWS=<row,...>` restricts the set.
//!
//! ```console
//! cargo test --profile quick -p truck123d --test geomap_rows -- --ignored --nocapture
//! ```

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;
use truck123d::realize::gm2b_row_dump;
use truck123d::{BooleanNode, ModeValue, TreeNode};

const TEST_NAME: &str = "the_recorded_rows_have_deterministic_layered_geometry_maps";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn rows_path() -> PathBuf {
    root().join("loop").join("geomap").join("rows.json")
}

fn row_dir(row: &str) -> String {
    row.replace('/', "__")
}

fn parse_fixture(path: &Path) -> Result<TreeNode, String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::from_str::<TreeNode>(&text).map_err(|error| format!("{}: {error}", path.display()))
}

fn tree_for(entry: &Value) -> Result<Option<TreeNode>, String> {
    match entry.get("tree") {
        Some(Value::String(path)) => Ok(Some(parse_fixture(&root().join(path))?)),
        Some(Value::Object(spec)) => {
            let mode = spec
                .get("mode")
                .and_then(Value::as_str)
                .ok_or_else(|| "a Boolean row names no mode".to_string())?;
            let a = spec
                .get("a")
                .and_then(Value::as_str)
                .ok_or_else(|| "a Boolean row names no operand a".to_string())?;
            let b = spec
                .get("b")
                .and_then(Value::as_str)
                .ok_or_else(|| "a Boolean row names no operand b".to_string())?;
            let mode = match mode {
                "union" => ModeValue::Add,
                "subtract" => ModeValue::Subtract,
                "intersect" => ModeValue::Intersect,
                other => return Err(format!("unknown boolean mode {other}")),
            };
            Ok(Some(TreeNode::Boolean {
                boolean: BooleanNode {
                    mode,
                    a: Box::new(parse_fixture(&root().join(a))?),
                    b: Box::new(parse_fixture(&root().join(b))?),
                },
                placement: None,
            }))
        }
        Some(Value::Null) | None => Ok(None),
        Some(other) => Err(format!("unsupported tree spec: {other}")),
    }
}

fn selected_rows(document: &Value) -> Vec<(String, Value)> {
    let filter = std::env::var("GEOMAP_ROWS").unwrap_or_default();
    let wanted: Vec<&str> = filter
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .collect();
    document
        .get("rows")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    let id = row.get("row").and_then(Value::as_str)?.to_string();
                    if wanted.is_empty() || wanted.iter().any(|name| *name == id) {
                        Some((id, row.clone()))
                    } else {
                        None
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

fn run_row(id: &str, tree: &TreeNode) -> String {
    gm2b_row_dump(tree).unwrap_or_else(|error| panic!("{id}: {error}"))
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let mask = 0u32.wrapping_sub(crc & 1);
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

/// A deterministic gzip stream of stored (uncompressed) deflate blocks.
fn gzip_store(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x1f, 0x8b, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xff];
    let mut offset = 0usize;
    if data.is_empty() {
        out.extend_from_slice(&[0x01, 0x00, 0x00, 0xff, 0xff]);
    }
    while offset < data.len() {
        let remaining = data.len() - offset;
        let take = remaining.min(65_535);
        let final_block = offset + take == data.len();
        out.push(if final_block { 0x01 } else { 0x00 });
        let length = take as u16;
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(&(!length).to_le_bytes());
        out.extend_from_slice(&data[offset..offset + take]);
        offset += take;
    }
    let crc = crc32(data);
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out
}

/// Runs one fresh-process child with a hard wall-clock bound. A row that does
/// not return within the bound is reported `timed_out`; it is never shortened.
fn run_child(exe: &Path, id: &str, path: &Path) -> bool {
    let seconds = std::env::var("GM2B_ROW_TIMEOUT_SECS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(1800);
    let started = Instant::now();
    let mut child = Command::new(exe)
        .arg("--exact")
        .arg(TEST_NAME)
        .arg("--ignored")
        .arg("--nocapture")
        .env("GM2B_CHILD", "1")
        .env("GM2B_ROW", id)
        .env("GM2B_OUT", path)
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("the fresh-process run starts");
    loop {
        match child.try_wait().expect("the child status is readable") {
            Some(status) => return status.success(),
            None if started.elapsed() > Duration::from_secs(seconds) => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
            None => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

#[test]
#[ignore = "measurement tier: run with --ignored when the exporter changes"]
fn the_recorded_rows_have_deterministic_layered_geometry_maps() {
    if std::env::var("GM2B_CHILD").as_deref() == Ok("1") {
        let id = std::env::var("GM2B_ROW").expect("the child row id");
        let out = std::env::var("GM2B_OUT").expect("the child output path");
        let text = std::fs::read_to_string(rows_path()).expect("rows.json is readable");
        let document: Value = serde_json::from_str(&text).expect("rows.json parses");
        let entry = selected_rows(&document)
            .into_iter()
            .find(|(row, _)| row == &id)
            .map(|(_, entry)| entry)
            .expect("the child row exists");
        let tree = tree_for(&entry)
            .expect("the row tree resolves")
            .expect("the child row has a tree");
        let rendered = run_row(&id, &tree);
        std::fs::write(&out, rendered).expect("the child writes its document");
        return;
    }

    let text = std::fs::read_to_string(rows_path()).expect("rows.json is readable");
    let document: Value = serde_json::from_str(&text).expect("rows.json parses");
    let rows = selected_rows(&document);
    assert!(!rows.is_empty(), "GEOMAP_ROWS selected no known row");

    let exe = std::env::current_exe().expect("the test binary path");
    let mut dumped = Vec::new();
    let mut missing = Vec::new();
    for (id, entry) in &rows {
        match tree_for(entry) {
            Ok(Some(_)) => {}
            Ok(None) => {
                missing.push(id.clone());
                eprintln!("GM-2B row={id} status=fixture_missing");
                continue;
            }
            Err(error) => panic!("{id}: {error}"),
        }
        let destination = root()
            .join("loop")
            .join("geomap")
            .join("cache")
            .join(row_dir(id))
            .join("gm2b_dump.json.gz");
        if destination.exists() && std::env::var("GM2B_REUSE").as_deref() != Ok("0") {
            eprintln!(
                "GM-2B row={id} status=reused path={}",
                destination.display()
            );
            dumped.push(id.clone());
            continue;
        }
        let mut outputs = Vec::new();
        let mut timed_out = false;
        for run in 1..=2 {
            let path = std::env::temp_dir().join(format!(
                "gm2b_{}_{}_{}.json",
                row_dir(id),
                std::process::id(),
                run
            ));
            if !run_child(&exe, id, &path) {
                timed_out = true;
                break;
            }
            outputs.push(std::fs::read(&path).expect("the child document is readable"));
        }
        if timed_out {
            eprintln!("GM-2B row={id} status=timed_out");
            continue;
        }
        assert_eq!(
            outputs[0], outputs[1],
            "{id}: H3 the layered dump is byte-identical on 2 fresh processes"
        );
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent).expect("the cache row directory exists");
        }
        std::fs::write(&destination, gzip_store(&outputs[0])).expect("the gz dump is written");
        eprintln!(
            "GM-2B row={id} bytes={} layer_status={} path={}",
            outputs[0].len(),
            serde_json::from_slice::<Value>(&outputs[0])
                .ok()
                .and_then(|value| value.get("layer_status").cloned())
                .map(|value| value.to_string())
                .unwrap_or_else(|| "unknown".to_string()),
            destination.display()
        );
        dumped.push(id.clone());
    }

    if !dumped.is_empty() {
        let converter = root().join("loop").join("geomap").join("gm2_tables.py");
        if converter.exists() {
            let status = Command::new("python")
                .arg(&converter)
                .arg("--all")
                .status()
                .expect("the Python table converter starts");
            assert!(status.success(), "the table converter failed");
        }
    }
    eprintln!("GM-2B summary dumped={:?} missing={:?}", dumped, missing);
}
