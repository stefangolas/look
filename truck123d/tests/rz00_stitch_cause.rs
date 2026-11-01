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

use truck123d::test_internals::atlas;
use truck123d::test_internals::bd_bridge;
use truck123d::test_internals::bo020_shim;
use truck123d::test_internals::exceptions;
use truck123d::test_internals::facade;
use truck123d::test_internals::gil;
use truck123d::test_internals::glb_emit;
use truck123d::test_internals::marshal;
use truck123d::test_internals::python;
use truck123d::test_internals::stitch;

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
