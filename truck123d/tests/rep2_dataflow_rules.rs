//! REP-2: the data-flow representation rules must keep failing on their
//! historical incidents, stay quiet on the known-good controls, and keep the
//! committed registry artifacts fresh.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .canonicalize()
        .expect("the repository root exists")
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
    panic!("repscan is not built; build it with `cargo build --profile quick -p repscan`");
}

fn fixture(name: &str) -> String {
    format!("tools/repscan/fixtures/{name}")
}

fn run_scan(rule: &str, file: &str) -> std::process::Output {
    Command::new(repscan_binary())
        .arg("--rule")
        .arg(rule)
        .arg("--scan")
        .arg(file)
        .current_dir(repo_root())
        .output()
        .expect("repscan starts")
}

#[test]
fn every_fixture_fails_its_rule() {
    let fixtures: &[(&str, &[&str])] = &[
        ("roles_set.rs", &["R2-c"]),
        ("tau_only_dedup.rs", &["R2-c"]),
        ("two_face_bits_match.rs", &["R2-a"]),
        ("uv_search_identity.rs", &["R2-a", "R2-b"]),
        ("fallback_certified.rs", &["R2-d"]),
        ("rebuild_fallback_certified.rs", &["R2-d"]),
        ("or_insert_identity.rs", &["R2-e"]),
        ("mask_identity.rs", &["R2-c"]),
        ("clamp_no_recheck.rs", &["R2-f"]),
        ("uv_tol_split_vertex.rs", &["R2-a", "R2-b"]),
        ("reasonless_allow.rs", &["R2-g"]),
        ("address_cache.rs", &["R2-address"]),
    ];
    for (name, rules) in fixtures {
        for rule in *rules {
            let output = run_scan(rule, &fixture(name));
            assert!(
                !output.status.success(),
                "fixture {name} must fail {rule}: {}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}

#[test]
fn controls_stay_quiet() {
    let rules = ["R2-a", "R2-b", "R2-c", "R2-d", "R2-e", "R2-f", "R2-g"];
    // `tolerance_same_form.rs` (REP-3): REP-2's whole-function check fired on
    // it; the operand-level check must not. `slit_two_functions.rs` (REP-3):
    // a KNOWN MISS -- the slit's real two-function shape is invisible to an
    // intra-procedural R2-a. When cross-function flow lands, move it to
    // `every_fixture_fails_its_rule`.
    for control in [
        "checked_weld.rs",
        "ignored_face_ref.rs",
        "tolerance_same_form.rs",
        "slit_two_functions.rs",
    ] {
        for rule in rules {
            let output = run_scan(rule, &fixture(control));
            assert!(
                output.status.success(),
                "control {control} must stay quiet for {rule}: {}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}

#[test]
fn toy_profile_separates_domain_vocabulary() {
    let bin = repscan_binary();
    let kernel = Command::new(&bin)
        .arg("--rule")
        .arg("R2-c")
        .arg("--scan")
        .arg(fixture("toy_set.rs"))
        .current_dir(repo_root())
        .output()
        .expect("repscan starts");
    assert!(
        kernel.status.success(),
        "the kernel profile must not know the toy vocabulary: {}{}",
        String::from_utf8_lossy(&kernel.stdout),
        String::from_utf8_lossy(&kernel.stderr)
    );

    let toy = Command::new(&bin)
        .arg("--profile")
        .arg("tools/repscan/fixtures/profile_toy.toml")
        .arg("--rule")
        .arg("R2-c")
        .arg("--scan")
        .arg(fixture("toy_set.rs"))
        .current_dir(repo_root())
        .output()
        .expect("repscan starts");
    assert!(
        !toy.status.success(),
        "the toy profile must flag its own boundary set: {}{}",
        String::from_utf8_lossy(&toy.stdout),
        String::from_utf8_lossy(&toy.stderr)
    );
}

#[test]
fn dataflow_json_is_fresh() {
    let bin = repscan_binary();
    let out = std::env::temp_dir().join(format!(
        "repscan-dataflow-{}-{}.json",
        std::process::id(),
        std::thread::current().name().unwrap_or("test")
    ));
    let status = Command::new(&bin)
        .arg("--emit-dataflow")
        .arg(&out)
        .current_dir(repo_root())
        .status()
        .expect("repscan starts");
    assert!(status.success(), "repscan --emit-dataflow succeeds");
    let fresh = fs::read_to_string(&out).expect("the fresh dataflow is readable");
    let committed = fs::read_to_string(repo_root().join("loop/registry/dataflow.json"))
        .expect("the committed dataflow is readable");
    assert_eq!(
        committed, fresh,
        "loop/registry/dataflow.json is stale; re-run repscan --emit-dataflow"
    );
    let _ = fs::remove_file(out);
}

#[test]
fn boolean_census_is_fresh() {
    let bin = repscan_binary();
    let out = std::env::temp_dir().join(format!(
        "repscan-census-{}-{}.json",
        std::process::id(),
        std::thread::current().name().unwrap_or("test")
    ));
    let status = Command::new(&bin)
        .arg("--emit-boolean-census")
        .arg(&out)
        .current_dir(repo_root())
        .status()
        .expect("repscan starts");
    assert!(status.success(), "repscan --emit-boolean-census succeeds");
    let fresh = fs::read_to_string(&out).expect("the fresh census is readable");
    let committed = fs::read_to_string(repo_root().join("loop/registry/boolean_census.json"))
        .expect("the committed census is readable");
    assert_eq!(
        committed, fresh,
        "loop/registry/boolean_census.json is stale; re-run repscan --emit-boolean-census"
    );
    let _ = fs::remove_file(out);
}

#[test]
fn ratchets_hold_on_the_tree() {
    let bin = repscan_binary();
    let check = Command::new(&bin)
        .arg("--check")
        .current_dir(repo_root())
        .status()
        .expect("repscan starts");
    assert!(check.success(), "the tree passes repscan --check");

    for rule in ["R2-a", "R2-b", "R2-c", "R2-d", "R2-e", "R2-f", "R2-g"] {
        let check = Command::new(&bin)
            .arg("--check")
            .arg("--rule")
            .arg(rule)
            .current_dir(repo_root())
            .status()
            .expect("repscan starts");
        assert!(check.success(), "the {rule} ratchet holds");
    }
}
