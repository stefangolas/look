//! TOPO-INTEGRATION-COST required suite -- the Phase 0 admission-cost census.
//!
//! The packet's decision gate is measured, not argued: the admission layer's
//! contact cover must be timed against the rest of the membership funnel and
//! every timer key must carry the `_us` suffix (the driver's wall-clock-key
//! convention, which excludes it from the bit-identity gate). This suite pins
//! the Phase 0 instrumentation without touching a certificate:
//!
//! 1. `clear_cover_is_preserved_and_charged` -- the separated configuration
//!    still certifies the empty cover (the case that certifies) while the stage
//!    census charges the cover work.
//! 2. `contact_cover_is_nonempty_for_coincident_patches` -- the contact case
//!    still reports contact leaves (no cover verdict was changed).
//! 3. `rational_cover_refusal_is_preserved` -- a non-unit weight row still
//!    refuses typed `RationalWeights` (the case that must refuse) and the
//!    refusal is charged to the census bookkeeping unchanged.
//! 4. `phase0_counters_are_deterministic` -- two fired covers produce
//!    bit-identical work counters.
//! 5. `phase0_timers_are_us_suffixed` -- every emitted timer key ends in `_us`.
//! 6. `classify_point_census_tracks_attempts` -- the witness wrapper records one
//!    call per certificate and the certificate's own retry count.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-TOPO-ADM-WIRE /
//! TOPO-LOCAL precedent).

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

pub use exceptions::{Refused, TruckError, Unresolved};
pub use marshal::ExceptionClass;

use bd_bridge::membership::{
    BooleanVolumeRefusal, MembershipVerdict, classify_point, contact_cover, format_phase0_diag,
    phase0_census, reset_cover_work_budget, reset_phase0_census, reset_work_budget,
};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

/// One unit-weight bilinear plane `z == z0` as a `VolumeRow` (the cover entry
/// parses rows, not `Patch`es).
fn plane_row(z0: f64) -> VolumeRow {
    VolumeRow {
        numerator: vec![
            vec![[0.0, 0.0, z0], [0.0, 1.0, z0]],
            vec![[1.0, 0.0, z0], [1.0, 1.0, z0]],
        ],
        weights: vec![vec![1.0, 1.0], vec![1.0, 1.0]],
        orientation: 1.0,
    }
}

/// The same plane with a non-unit weight, so `parse_patch` refuses typed.
fn rational_plane_row(z0: f64) -> VolumeRow {
    let mut row = plane_row(z0);
    row.weights = vec![vec![2.0, 2.0], vec![2.0, 2.0]];
    row
}

// ---------------------------------------------------------------------------
// (1) The certifying case: a separated cover stays empty.
// ---------------------------------------------------------------------------

#[test]
fn clear_cover_is_preserved_and_charged() {
    reset_work_budget();
    reset_phase0_census();
    let p = plane_row(0.0);
    let q = plane_row(10.0);
    // H-3: the two unit squares are one whole unit apart along z.
    let cover = contact_cover(&p, std::slice::from_ref(&q), 2)
        .expect("an admitted separated pair certifies an empty cover");
    assert!(cover.is_empty());
    let census = phase0_census();
    assert!(census.cover_cells >= 1);
    assert_eq!(census.cover_leaves, 0);
    assert!(census.ranges_separate_calls >= 1);
    assert!(census.is_clear_calls >= 1);
}

// ---------------------------------------------------------------------------
// (2) The contact case still reports contact leaves.
// ---------------------------------------------------------------------------

#[test]
fn contact_cover_is_nonempty_for_coincident_patches() {
    reset_work_budget();
    reset_phase0_census();
    let p = plane_row(0.0);
    let q = plane_row(0.0);
    let cover =
        contact_cover(&p, std::slice::from_ref(&q), 1).expect("a coincident pair admits a cover");
    assert!(!cover.is_empty());
    let census = phase0_census();
    assert!(census.cover_cells >= 1);
    assert_eq!(census.cover_leaves, cover.len() as u64);
}

// ---------------------------------------------------------------------------
// (3) The typed refusal is preserved.
// ---------------------------------------------------------------------------

#[test]
fn rational_cover_refusal_is_preserved() {
    reset_work_budget();
    reset_phase0_census();
    let p = rational_plane_row(0.0);
    let q = plane_row(0.0);
    let outcome = contact_cover(&p, std::slice::from_ref(&q), 1);
    assert_eq!(outcome.unwrap_err(), BooleanVolumeRefusal::RationalWeights);
}

// ---------------------------------------------------------------------------
// (4) The work counters are deterministic.
// ---------------------------------------------------------------------------

#[test]
fn phase0_counters_are_deterministic() {
    let run = |depth: u32| {
        reset_work_budget();
        reset_phase0_census();
        let p = plane_row(0.0);
        let q = plane_row(0.0);
        let cover = contact_cover(&p, std::slice::from_ref(&q), depth).expect("cover");
        let census = phase0_census();
        (cover.len(), census)
    };
    let (leaves_a, first) = run(2);
    let (leaves_b, second) = run(2);
    assert_eq!(leaves_a, leaves_b);
    assert_eq!(first.cover_cells, second.cover_cells);
    assert_eq!(first.cover_leaves, second.cover_leaves);
    assert_eq!(first.separation_cap_hits, second.separation_cap_hits);
    assert_eq!(first.ranges_separate_calls, second.ranges_separate_calls);
    assert_eq!(first.is_clear_calls, second.is_clear_calls);
}

// ---------------------------------------------------------------------------
// (5) Every new timer key is `_us`-suffixed.
// ---------------------------------------------------------------------------

#[test]
fn phase0_timers_are_us_suffixed() {
    reset_phase0_census();
    let diag = format_phase0_diag(&phase0_census());
    for token in diag.split_whitespace().skip(1) {
        let Some((key, _value)) = token.split_once('=') else {
            assert!(false, "malformed diag token {token:?}");
            continue;
        };
        if key.ends_with("_us") || key.ends_with("_calls") || key.ends_with("_cells") {
            continue;
        }
        if key.ends_with("_leaves") || key.ends_with("_hits") || key.ends_with("_attempts") {
            continue;
        }
        if key.ends_with("_misses") {
            continue;
        }
        assert!(false, "unsuffixed stage key {key:?}");
    }
    for required in [
        "cover_us",
        "is_clear_us",
        "ranges_separate_us",
        "restriction_us",
        "classify_point_us",
        "classify_rational_us",
        "cell_flux_us",
        "clear_flux_us",
        "escalation_us",
    ] {
        assert!(
            diag.contains(&format!("{required}=")),
            "missing timer {required}"
        );
    }
}

// ---------------------------------------------------------------------------
// (6) The witness wrapper charges one call per certificate.
// ---------------------------------------------------------------------------

#[test]
fn classify_point_census_tracks_attempts() {
    reset_work_budget();
    reset_cover_work_budget();
    let p = plane_row(0.0);
    let patches = vec![p];
    let point = [0.5, 0.5, 0.0];
    let first = classify_point(point, [0.37, 0.61, 0.70], &patches, 7);
    let second = classify_point(point, [0.37, 0.61, 0.70], &patches, 7);
    assert_eq!(first.verdict, second.verdict);
    assert_eq!(first.attempts, second.attempts);
    let census = phase0_census();
    assert_eq!(census.classify_calls, 2);
    assert_eq!(
        census.classify_retry_attempts,
        (first.attempts + second.attempts) as u64
    );
    // The verdict is one of the landed three (never a new shape).
    assert!(matches!(
        first.verdict,
        MembershipVerdict::Inside | MembershipVerdict::Outside | MembershipVerdict::Indeterminate
    ));
}

// ---------------------------------------------------------------------------
// (7) Phase 1: the parse-once witness substrate reuses the parse and preserves
//     the certified verdict bit-for-bit.
// ---------------------------------------------------------------------------

#[test]
fn witness_parse_cache_reuses_and_preserves_verdict() {
    reset_work_budget();
    reset_cover_work_budget();
    let patches = vec![plane_row(0.0), plane_row(10.0)];
    let point = [0.5, 0.5, 0.0];
    let first = classify_point(point, [0.37, 0.61, 0.70], &patches, 7);
    let after_first = phase0_census();
    assert_eq!(
        after_first.witness_parse_cache_misses, 1,
        "the first classify must parse once"
    );
    assert_eq!(after_first.witness_parse_cache_hits, 0);
    let second = classify_point(point, [0.37, 0.61, 0.70], &patches, 7);
    let after_second = phase0_census();
    assert_eq!(after_second.witness_parse_cache_misses, 1);
    assert_eq!(
        after_second.witness_parse_cache_hits, 1,
        "the second classify must reuse the cached parse"
    );
    // A cached parse is bit-identical by construction: the certificate must not
    // move (verdict, retry count and every crossing interval).
    assert_eq!(first.verdict, second.verdict);
    assert_eq!(first.attempts, second.attempts);
    assert_eq!(first.crossings, second.crossings);
}
