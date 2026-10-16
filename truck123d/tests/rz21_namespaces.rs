//! RZ-21 — the two-namespace marshal boundary (E-R5, G13).
//!
//! A refusal crossing the Python boundary carries its full kernel evidence
//! plus a client namespace Python may write and an additive `extensions` slot,
//! and no marshal site may silently drop a key. These tests round-trip a
//! payload carrying an unknown key through every marshal site and assert it
//! survives onto the exception:
//!
//! 1. `marshal_refused_lifts_an_unknown_extension_key` — the `Refused` site.
//! 2. `marshal_unresolved_lifts_an_unknown_extension_key` — the `Unresolved`
//!    site.
//! 3. `bc076_wiring_reaches_the_facts_refusal_via_extensions` — the
//!    `refusal_payload_value` site (`bd_facts`) rides `extensions`.
//! 4. `realize_refusal_payload_carries_the_kernel_namespace` — the realize
//!    site (`bd_realize`) is `{kernel, client, extensions}` (E-R5) and
//!    `kernel.kind` + `kernel.backing` are readable.
//! 5. `door_augment_refusal_writes_only_the_client_namespace` — the door's
//!    `_augment_refusal` writes `client.*` and never assigns `kernel.*` (G13).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use truck123d::realize::first_not_built_link;

/// The absolute path of the corpus `ttc` directory.
fn corpus_ttc_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("corpus")
        .join("ttc")
}

/// One-time preparation of the native-module staging directory (python
/// subprocesses need `truck123d` importable from a real interpreter). Mirrors
/// the sibling integration suites: the crate cdylib is copied as
/// `truck123d.pyd` beside the interpreter runtime DLLs.
fn staged_native_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let exe = std::env::current_exe().expect("test binary path");
        let deps = exe.parent().expect("deps dir");
        let staging = std::env::temp_dir().join(format!("truck123d_rz21_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&staging);
        std::fs::create_dir_all(&staging).expect("staging dir");
        copy_if_present(deps, "truck123d.dll", &staging, "truck123d.pyd");
        let prefix = python_prefix();
        for dll in [
            "python3.dll",
            "python314.dll",
            "vcruntime140.dll",
            "vcruntime140_1.dll",
        ] {
            copy_from_dir(prefix, dll, &staging);
        }
        if let Some(libunwind) = find_on_path("libunwind.dll") {
            let _ = std::fs::copy(libunwind, staging.join("libunwind.dll"));
        }
        staging
    })
}

/// The `python` interpreter prefix (mirrors the embedded suites' bootstrap).
fn python_prefix() -> &'static Path {
    static PREFIX: OnceLock<PathBuf> = OnceLock::new();
    PREFIX.get_or_init(|| {
        if let Ok(home) = std::env::var("PYTHONHOME")
            && !home.is_empty()
        {
            return PathBuf::from(home);
        }
        let output = Command::new("python")
            .args(["-c", "import sys; print(sys.prefix)"])
            .output();
        if let Ok(output) = output
            && output.status.success()
        {
            let home = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !home.is_empty() {
                return PathBuf::from(home);
            }
        }
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_default()
    })
}

/// Searches PATH for `name`, returning the first match's path.
fn find_on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn copy_if_present(from: &Path, name: &str, to: &Path, as_name: &str) {
    let src = from.join(name);
    if src.is_file() {
        let _ = std::fs::copy(&src, to.join(as_name));
    }
}

fn copy_from_dir(from: &Path, name: &str, to: &Path) {
    copy_if_present(from, name, to, name);
}

/// The staged python environment: PATH is prepended with the staging dir and
/// the python prefix so the pyd's runtime dependencies resolve.
fn python_command() -> Command {
    let staging = staged_native_dir();
    let prefix = python_prefix();
    let mut path_parts = vec![staging.to_path_buf(), prefix.to_path_buf()];
    if let Some(current) = std::env::var_os("PATH") {
        path_parts.extend(std::env::split_paths(&current));
    }
    let path = std::env::join_paths(path_parts).expect("join child PATH");
    let mut command = Command::new("python");
    command
        .env("PYTHONPATH", staging)
        .env("PATH", path)
        .current_dir(env!("CARGO_MANIFEST_DIR"));
    command
}

/// Runs a python `-c` script with the given positional arguments; returns its
/// stdout. Panics on a nonzero exit.
fn run_python(script: &str, args: &[&str]) -> String {
    let output = python_command()
        .arg("-c")
        .arg(script)
        .args(args)
        .output()
        .expect("spawn python");
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    assert!(
        output.status.success(),
        "python failed (rc {}):\nstdout:{}\nstderr:{}",
        output.status,
        stdout,
        String::from_utf8_lossy(&output.stderr)
    );
    stdout
}

// ---------------------------------------------------------------------------
// Test 1: the `Refused` marshal site.
// ---------------------------------------------------------------------------

#[test]
fn marshal_refused_lifts_an_unknown_extension_key() {
    let script = r#"
import json
import truck123d

exc = truck123d.marshal_refused(json.dumps({
    "case": "empty",
    "extensions": {"unknown_key": {"a": 1}, "bc076_wiring": {"policy_executions": 0}},
}))
print(json.dumps({
    "extensions": getattr(exc, "extensions", None),
    "payload": exc.payload,
}))
"#;
    let stdout = run_python(script, &[]);
    let out: serde_json::Value = serde_json::from_str(stdout.trim()).expect("json");

    assert_eq!(
        out["extensions"]["unknown_key"],
        serde_json::json!({"a": 1}),
        "an unknown key survives the Refused marshal round-trip: {out}"
    );
    assert!(
        out["extensions"].get("bc076_wiring").is_some(),
        "the extension slot carries the wiring block: {out}"
    );
    // The frozen v1 payload literal is unchanged: the extension slot rides its
    // own attribute, not the payload dict.
    assert_eq!(
        out["payload"],
        serde_json::json!({"case": "empty"}),
        "the frozen v1 payload keeps its shape: {out}"
    );
}

// ---------------------------------------------------------------------------
// Test 2: the `Unresolved` marshal site.
// ---------------------------------------------------------------------------

#[test]
fn marshal_unresolved_lifts_an_unknown_extension_key() {
    let script = r#"
import json
import truck123d

exc = truck123d.marshal_unresolved(json.dumps({
    "kappa": {"subdiv": 1, "newton": 2, "depth": 3},
    "witness": "budget",
    "extensions": {"unknown_key": 7},
}))
print(json.dumps({
    "extensions": getattr(exc, "extensions", None),
    "payload": exc.payload,
}))
"#;
    let stdout = run_python(script, &[]);
    let out: serde_json::Value = serde_json::from_str(stdout.trim()).expect("json");

    assert_eq!(
        out["extensions"]["unknown_key"],
        serde_json::json!(7),
        "an unknown key survives the Unresolved marshal round-trip: {out}"
    );
    assert_eq!(
        out["payload"]["witness"], "budget",
        "the frozen Unresolved payload keeps its fields: {out}"
    );
    assert!(
        out["payload"].get("extensions").is_none(),
        "the extension slot is lifted out of the payload dict: {out}"
    );
}

// ---------------------------------------------------------------------------
// Test 3: the refusal-payload site (`bd_facts`) rides `extensions`.
// ---------------------------------------------------------------------------

#[test]
fn bc076_wiring_reaches_the_facts_refusal_via_extensions() {
    // A dry-trace skip marker refuses typed in the facts walk; the wiring
    // block produced by `refusal_payload_value` must reach the exception
    // through `extensions` (was silently dropped by the frozen-struct
    // round-trip).
    let script = r#"
import json
import truck123d

try:
    truck123d.bd_facts(json.dumps({"skip_marker": "cut"}))
    print(json.dumps({"ok": True}))
except BaseException as exc:
    print(json.dumps({
        "kind": type(exc).__name__,
        "extensions": getattr(exc, "extensions", None),
    }))
"#;
    let stdout = run_python(script, &[]);
    let out: serde_json::Value = serde_json::from_str(stdout.trim()).expect("json");

    assert_eq!(
        out["kind"], "Refused",
        "the skip marker refuses typed: {out}"
    );
    let block = &out["extensions"]["bc076_wiring"];
    assert!(
        block.is_object(),
        "bc076_wiring reaches the payload via extensions: {out}"
    );
    assert_eq!(block["policy_executions"], 0);
    assert_eq!(block["chain_executions"], 0);
}

// ---------------------------------------------------------------------------
// Test 4: the realize site is `{kernel, client, extensions}` (E-R5).
// ---------------------------------------------------------------------------

#[test]
fn realize_refusal_payload_carries_the_kernel_namespace() {
    let script = r#"
import json
import truck123d

try:
    truck123d.bd_realize(json.dumps({"skip_marker": "cut"}))
    print(json.dumps({"ok": True}))
except BaseException as exc:
    payload = getattr(exc, "payload", {})
    kernel = payload.get("kernel") if isinstance(payload, dict) else None
    print(json.dumps({
        "kind": type(exc).__name__,
        "kernel_backing": (kernel or {}).get("backing"),
        "kernel_kind": (kernel or {}).get("kind"),
        "has_client": isinstance(payload, dict) and "client" in payload,
        "has_extensions": isinstance(payload, dict) and "extensions" in payload,
    }))
"#;
    let stdout = run_python(script, &[]);
    let out: serde_json::Value = serde_json::from_str(stdout.trim()).expect("json");

    assert_eq!(
        out["kind"], "Refused",
        "the realize entry refuses typed: {out}"
    );
    assert_eq!(
        out["kernel_backing"], "not_built",
        "the census refusal payload contains kernel.backing: {out}"
    );
    assert!(
        !out["kernel_kind"].is_null(),
        "the census refusal payload contains kernel.kind: {out}"
    );
    assert_eq!(
        out["has_client"], true,
        "the client namespace exists: {out}"
    );
    assert_eq!(
        out["has_extensions"], true,
        "the extension namespace exists: {out}"
    );
}

// ---------------------------------------------------------------------------
// Test 4b: the real-data run (the recorded mono skin leaf, RZ-00's fixture).
// ---------------------------------------------------------------------------

#[test]
fn realize_refusal_on_the_recorded_mono_skin_row_carries_the_kernel_payload() {
    // The packet's real-data run at the integration tier: the banked recorded
    // f1/monocoque skin leaf through the realize entry. The refusal's payload
    // carries the full kernel namespace (`kernel.stage`, `kernel.kind`,
    // `kernel.backing`) plus the client and extension namespaces.
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("mono_skin.json");
    let script = r#"
import json, sys
import truck123d

tree_json = open(sys.argv[1], encoding="utf-8").read()
try:
    truck123d.bd_realize(tree_json)
    print(json.dumps({"ok": True}))
except BaseException as exc:
    payload = getattr(exc, "payload", {})
    kernel = payload.get("kernel") if isinstance(payload, dict) else None
    print(json.dumps({
        "kind": type(exc).__name__,
        "kernel_stage": (kernel or {}).get("stage"),
        "kernel_backing": (kernel or {}).get("backing"),
        "kernel_kind": (kernel or {}).get("kind"),
        "has_client": isinstance(payload, dict) and "client" in payload,
        "has_extensions": isinstance(payload, dict) and "extensions" in payload,
    }))
"#;
    let stdout = run_python(script, &[fixture.to_str().expect("fixture path")]);
    let out: serde_json::Value = serde_json::from_str(stdout.trim()).expect("json");

    assert_eq!(
        out["kind"], "Refused",
        "the recorded mono skin leaf refuses typed: {out}"
    );
    // The expected stage is derived from the pipeline itself, not transcribed:
    // `first_not_built_link` probes the same recorded fixture through the same
    // door and returns the failing link id (plus the cause's residual detail),
    // so this pin tracks every landing without a manual amendment
    // (LOOP-FRONTIER-1).
    let frontier = first_not_built_link().expect("the mono row's first link is unbuilt");
    let frontier_link = frontier
        .split(':')
        .next()
        .expect("a link id prefixes the frontier");
    assert_eq!(
        out["kernel_stage"].as_str(),
        Some(frontier_link),
        "the refusal names its first unpassed stage: {out}"
    );
    assert_eq!(
        out["kernel_backing"], "not_built",
        "the census refusal payload contains kernel.backing: {out}"
    );
    assert!(
        !out["kernel_kind"].is_null(),
        "the census refusal payload contains kernel.kind: {out}"
    );
}

// ---------------------------------------------------------------------------
// Test 5: the door writes only `client.*` (G13).
// ---------------------------------------------------------------------------

#[test]
fn door_augment_refusal_writes_only_the_client_namespace() {
    let script = r#"
import inspect, json, re, sys
sys.path.insert(0, sys.argv[1])
import door
import truck123d

exc = truck123d.Refused("kernel refusal: R0-normalize")
kernel = {
    "stage": "R0-normalize",
    "backing": "not_built",
    "kind": {"not_built": {"link": "R0-normalize"}},
}
exc.payload = {"kernel": kernel, "client": {}, "extensions": {}}
exc.kernel = kernel
exc.client = exc.payload["client"]

before = json.dumps(exc.kernel, sort_keys=True)
door._augment_refusal(
    exc,
    verb="fuse",
    carrier="spline_loft",
    phase="admission",
    via="surfaces.loft_solid",
)
after = json.dumps(exc.kernel, sort_keys=True)
source = inspect.getsource(door._augment_refusal)
kernel_assignments = re.findall(
    r"(?:\.kernel\s*=|\[\s*['\"]kernel['\"]\s*\]\s*=|setattr\([^)]*['\"]kernel['\"])",
    source,
)
print(json.dumps({
    "kernel_unchanged": before == after,
    "client_verb": exc.client.get("verb"),
    "client_call_site": exc.client.get("call_site"),
    "payload_client_verb": exc.payload["client"].get("verb"),
    "kernel_assignment_count": len(kernel_assignments),
}))
"#;
    let stdout = run_python(script, &[corpus_ttc_dir().to_str().expect("corpus path")]);
    let out: serde_json::Value = serde_json::from_str(stdout.trim()).expect("json");

    assert_eq!(
        out["kernel_unchanged"], true,
        "the kernel namespace is never written by Python: {out}"
    );
    assert_eq!(
        out["kernel_assignment_count"], 0,
        "`_augment_refusal` never assigns the kernel namespace: {out}"
    );
    assert_eq!(out["client_verb"], "fuse", "client.verb is written: {out}");
    assert_eq!(
        out["client_call_site"], "surfaces.loft_solid",
        "client.call_site is written: {out}"
    );
    assert_eq!(
        out["payload_client_verb"], "fuse",
        "the client namespace is the payload's client sub-object: {out}"
    );
}
