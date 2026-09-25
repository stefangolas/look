//! TOPO-PROBE-3 required suite — the admission-envelope probe.
//!
//! MEASUREMENT ONLY. Changes no production verdict, numeric result, or control
//! flow. This suite (1) evidences that with `TOPO_PROBE` off the production
//! admission mapping is untouched, (2) validates the A2 method — the landed
//! six-stage `certified_face_flux` cascade — against a synthetic rational face
//! whose flux is known in closed form, and (3) provides the ignored probe
//! driver that reads the PROBE-1 production dump and writes the A1/A2/A3/A4
//! CSVs through `probe_tub::run_probe3`.
//!
//! `bd_bridge` is a private module of the `truck123d` library and `lib.rs` is
//! outside this packet's `write_allow`, so the suite compiles the crate's
//! module tree directly with `#[path]` (the LP-DIAG-4 / PROBE-1 / PROBE-2
//! precedent).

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

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/mod.rs"]
pub mod atlas_spine;

#[path = "../src/atlas/tangent_tube.rs"]
pub mod atlas_tangent_tube;

#[path = "../src/atlas/flux_poly.rs"]
pub mod flux_poly;

#[path = "../src/atlas/flux_rational.rs"]
pub mod flux_rational;

mod atlas {
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_spine::{contract, refusal};
    pub use crate::atlas_tangent_tube::characteristic;
    pub use crate::{flux_poly, flux_rational};
}

#[path = "../src/bd_bridge.rs"]
mod bd_bridge;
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

#[path = "../src/probe_tub.rs"]
mod probe_tub;

pub use exceptions::{Refused, TruckError, Unresolved};
pub use marshal::ExceptionClass;

use flux_poly::Rat;
use flux_rational::{FacePrecision, certified_face_flux};

/// Flag-off evidence: the probe flag mirrors the environment and the
/// production mapping of the `uncertified_containment` refusal is unchanged.
#[test]
fn topo_probe_flag_off_keeps_the_production_mapping() {
    let env_set = std::env::var_os("TOPO_PROBE").is_some();
    assert_eq!(
        bd_bridge::topo_probe_enabled(),
        env_set,
        "the probe flag must mirror TOPO_PROBE"
    );
    let mapped = bd_bridge::boolean_volume_refusal_to_refusal(
        bd_bridge::membership::BooleanVolumeRefusal::MembershipIndeterminate,
    );
    assert!(
        format!("{mapped:?}").contains("UncertifiedContainment"),
        "the production mapping of MembershipIndeterminate must stay exactly the \
         uncertified_containment witness; got {mapped:?}"
    );
}

/// The A2 method fixture: a synthetic rational face `N(t)/(W(t)^k)` with a
/// closed-form flux. `N = t`, `W = 1 + t/3`, `k = 2`, so the true flux is
/// `9 (ln(4/3) - 1/4)`. The landed cascade's certified envelope must contain
/// it, and the constant-weight sibling must certify exactly.
#[test]
fn a2_method_fixture_on_synthetic_rational_pair_with_known_flux() {
    let numerator = vec![Rat::int(0), Rat::int(1)];
    let weight = vec![Rat::one(), Rat::new(1, 3)];
    let true_value = 9.0 * ((4.0f64 / 3.0).ln() - 0.25);
    let cert = certified_face_flux(&numerator, &weight, 2, &Rat::one(), FacePrecision::Full)
        .expect("the cascade must certify the rational face");
    let env = cert.certificate.envelope;
    assert!(
        env[0] <= true_value && true_value <= env[1], // H-3
        "the certified envelope [{}, {}] must contain the true flux {true_value}",
        env[0],
        env[1]
    );

    let constant = certified_face_flux(
        &[Rat::int(1), Rat::zero(), Rat::zero()],
        &[Rat::one()],
        2,
        &Rat::one(),
        FacePrecision::Full,
    )
    .expect("the constant-weight cascade must certify");
    let cenv = constant.certificate.envelope;
    assert!(
        cenv[0] <= 1.0 && 1.0 <= cenv[1], // H-3
        "the constant-weight envelope [{}, {}] must contain 1.0",
        cenv[0],
        cenv[1]
    );
}

/// The ignored probe driver: reads the PROBE-1 production dump
/// (`probe_out/2026-09-23` by default) and writes the TOPO-PROBE-3 CSVs.
#[test]
#[ignore = "TOPO-PROBE-3: reads the production dump; run with --ignored"]
fn topo_probe3_run() {
    let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let dump = std::env::var("PROBE1_DUMP")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| manifest.join("../probe_out/2026-09-23"));
    let nose = std::env::var("PROBE3_NOSE_DUMP")
        .ok()
        .map(std::path::PathBuf::from);
    let out = std::env::var("TOPO_PROBE_OUT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| manifest.join("../probe_out/2026-09-25"));
    match probe_tub::run_probe3(&dump, nose.as_deref(), &out) {
        Ok(msg) => eprintln!("{msg}"),
        Err(err) => panic!("probe3 failed: {err}"),
    }
}
