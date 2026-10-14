//! RZ-00 required suite: the operand-stitch refusal carries its cause.
//!
//! The FACTS-ROUTE-1 census lost the grouped fuse's operand-stitch cause: the
//! `envelope_refuse!` detail read bare "operand stitch refused" and named no
//! operand. This suite pins the two RZ-00 emissions:
//!
//! * the detail renderer names the exact `StitchRefusal` variant and the
//!   refused operand's fingerprint (its `SolidSpec` variant plus local bbox),
//!   truncated to the packet's 300-char budget;
//! * behind `LOOK_FIXTURE_DUMP=<dir>` the refused operand's `SolidSpec` is
//!   written as one parseable JSON leaf fixture.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-TUBESHELL-READ-1
//! precedent). The realization leg (`stitch_placed_operand`) is compiled out
//! under `cfg(test)`, so the suite exercises the renderer and the dump helper
//! directly with a real refusal from the landed stitcher. Env mutation is
//! process-global, so the dump test serializes on one lock.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::redundant_closure,
    clippy::approx_constant,
    dead_code,
    unused_imports
)]

#[path = "../src/atlas/mod.rs"]
mod atlas;
#[path = "../src/bd_bridge.rs"]
mod bd_bridge;
#[path = "../src/bo020_shim.rs"]
mod bo020_shim;
#[path = "../src/exceptions.rs"]
mod exceptions;
#[path = "../src/facade.rs"]
mod facade;
#[path = "../src/gil.rs"]
mod gil;
#[path = "../src/glb_emit.rs"]
mod glb_emit;
#[path = "../src/marshal.rs"]
mod marshal;
#[path = "../src/python.rs"]
mod python;
#[path = "../src/stitch.rs"]
mod stitch;

pub use exceptions::{Refused, TruckError, Unresolved};
pub use marshal::ExceptionClass;

use bd_bridge::SolidSpec;
use stitch::{StitchRefusal, operand_stitch_refusal_detail, stitch_solid_spec};

/// `LOOK_FIXTURE_DUMP` is process-global; serialize the env-touching test.
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A `SolidSpec` the landed stitcher refuses: a sphere has no extracted patch
/// 2-cycle, so `stitch_solid_spec` returns `StitchRefusal::Extraction`.
fn failing_spec() -> SolidSpec {
    SolidSpec::Sphere { radius: 1.0 }
}

#[test]
fn failing_stitch_refusal_names_the_variant_and_operand_fingerprint() {
    let spec = failing_spec();
    let err = stitch_solid_spec(&spec).expect_err("a sphere has no extracted patch cycle");
    assert!(matches!(err, StitchRefusal::Extraction), "got {err:?}");

    let detail = operand_stitch_refusal_detail(&spec, &err);
    assert!(detail.contains("StitchRefusal::"), "got {detail}");
    assert!(detail.contains("Extraction"), "got {detail}");
    assert!(detail.contains("operand=Sphere"), "got {detail}");
    assert!(detail.contains("bbox="), "got {detail}");
    assert!(
        detail.len() <= 300,
        "detail overflowed the budget: {}",
        detail.len()
    );
}

#[test]
fn fixture_dump_writes_a_parseable_solid_spec() {
    let _guard = ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = std::env::temp_dir().join(format!("rz00_fixture_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: the env is process-global; the lock above serializes this test.
    unsafe {
        std::env::set_var("LOOK_FIXTURE_DUMP", &root);
    }

    let spec = failing_spec();
    let err = stitch_solid_spec(&spec).expect_err("the failing spec refuses");
    let _ = operand_stitch_refusal_detail(&spec, &err);

    // SAFETY: see above.
    unsafe {
        std::env::remove_var("LOOK_FIXTURE_DUMP");
    }

    let leaf = root.join("leaf");
    let entries: Vec<_> = std::fs::read_dir(&leaf)
        .expect("the fixture leaf directory exists")
        .collect();
    assert_eq!(entries.len(), 1, "exactly one refused operand is dumped");
    let path = entries[0].as_ref().expect("a directory entry").path();
    let text = std::fs::read_to_string(&path).expect("the fixture is readable");
    let parsed: SolidSpec = serde_json::from_str(&text).expect("the fixture parses as a SolidSpec");
    assert_eq!(parsed, spec);
}
