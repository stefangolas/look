//! GM-4: the cover dump on the real mono cut.
//!
//! Builds `mono_skin - mono_cavity` exactly as the G-2 real-cut test does and
//! writes `loop/geomap/cache/f1__monocoque/gm4_dump.json.gz`. The dump is built in
//! two fresh processes and the two documents must be byte-identical. The L0
//! production lines (`G-2 `, `G-3C cover:`, `G-3C2 `, `G-3B R3:`, `G-8 `) are
//! collected from both child processes and must agree.
//!
//! ```console
//! cargo test --profile quick -p truck123d --test gm4_cover_dump -- --nocapture
//! ```

use std::path::PathBuf;
use std::process::Command;

use truck123d::realize::{gm4_cover_dump, realize_tree};
use truck123d::{BooleanNode, ModeValue, TreeNode};

const TEST_NAME: &str = "the_real_mono_cut_has_a_deterministic_cover_dump";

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
    let _ = realize_tree(&tree);
    gm4_cover_dump(&tree).expect("the GM-4 dump runs")
}

fn output_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("loop")
        .join("geomap")
        .join("cache")
        .join("f1__monocoque")
        .join("gm4_dump.json.gz")
}

fn l0_lines(output: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(output)
        .lines()
        .filter(|line| {
            line.starts_with("G-2 ")
                || line.starts_with("G-3C cover:")
                || line.starts_with("G-3C2 ")
                || line.starts_with("G-3B R3:")
                || line.starts_with("G-8 ")
        })
        .map(str::to_string)
        .collect()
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

/// A deterministic gzip stream of stored (uncompressed) deflate blocks. The
/// kernel crate carries no compression dependency; the dump size is modest.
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

#[test]
#[ignore = "measurement tier: run with --ignored when the exporter changes"]
fn the_real_mono_cut_has_a_deterministic_cover_dump() {
    if std::env::var("GM4_CHILD").as_deref() == Ok("1") {
        let document = run_once();
        let path = std::env::var("GM4_OUT").expect("the child output path");
        std::fs::write(&path, document).expect("the child writes its document");
        return;
    }

    let exe = std::env::current_exe().expect("the test binary path");
    let mut outputs = Vec::new();
    let mut production_runs = Vec::new();
    for run in 1..=2 {
        let path = std::env::temp_dir().join(format!("gm4_run_{run}.json"));
        let output = Command::new(&exe)
            .arg("--exact")
            .arg(TEST_NAME)
            .arg("--nocapture")
            .env("GM4_CHILD", "1")
            .env("GM4_OUT", &path)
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
        "the GM-4 dump is byte-identical on 2 fresh processes"
    );
    assert_eq!(
        production_runs[0], production_runs[1],
        "the L0 production lines are identical on 2 fresh processes"
    );
    for line in &production_runs[0] {
        eprintln!("GM-4 L0 {line}");
    }
    let destination = output_path();
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).expect("the geomap directory exists");
    }
    std::fs::write(&destination, gzip_store(&outputs[0])).expect("the gz dump is written");
    eprintln!(
        "GM-4 determinism: identical=true (2 fresh processes) bytes={} path={}",
        outputs[0].len(),
        destination.display()
    );
}
