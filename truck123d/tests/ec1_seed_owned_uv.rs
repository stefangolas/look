//! EC-1: the real monocoque cut under identity-keyed, role-aware endpoints.
//!
//! R1 runs the production cut and prints the realize outcome plus the G-3C
//! line (which now carries `dup_vertex_ids`). R2 writes the GM-4 cover dump to
//! the git-ignored cache for the M3 label oracle. This is a measurement
//! harness, not part of the production path.
//!
//! ```console
//! cargo test --profile quick -p truck123d --test ec1_seed_owned_uv -- --ignored \
//!   --nocapture --test-threads=1
//! ```

use std::path::PathBuf;
use std::time::Instant;

use truck123d::realize::{gm4_cover_dump, realize_tree};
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
            label: None,
            color: None,
        },
        placement: None,
    }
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
#[ignore = "measurement tier: EC-1 real monocoque cut"]
fn the_real_mono_cut_realizes_after_seed_owned_uv() {
    let tree = cut_tree();
    let start = Instant::now();
    match realize_tree(&tree) {
        Ok(_) => eprintln!(
            "EC1 realize outcome=constructed ms={}",
            start.elapsed().as_millis()
        ),
        Err(refusal) => eprintln!(
            "EC1 realize outcome=refused refusal={refusal:?} ms={}",
            start.elapsed().as_millis()
        ),
    }
}

#[test]
#[ignore = "measurement tier: EC-1 real monocoque cut"]
fn the_real_mono_cut_gm4_dump_for_ec1() {
    let tree = cut_tree();
    let start = Instant::now();
    let document = gm4_cover_dump(&tree).expect("the GM-4 cover dump runs");
    let destination = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("loop")
        .join("geomap")
        .join("cache")
        .join("f1__monocoque")
        .join("ec1_gm4.json.gz");
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).expect("the geomap cache directory exists");
    }
    std::fs::write(&destination, gzip_store(document.as_bytes())).expect("the gz dump is written");
    eprintln!(
        "EC1 gm4 dump bytes={} ms={} path={}",
        document.len(),
        start.elapsed().as_millis(),
        destination.display()
    );
}
