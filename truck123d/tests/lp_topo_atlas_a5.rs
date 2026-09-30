//! TOPO-ATLAS-A5 required suite -- conservative composition of the atlas
//! pre-pass with the landed admission path (contact-atlas Theorem 19) and the
//! canonical aggregation of resolved intervals + outward envelopes
//! (Theorem 23E).
//!
//! The packet composes the atlas fast path into the funnel driver: resolved
//! contributions (exact intervals, Theorems 14-16) and unresolved contributions
//! (outward tube envelopes, Theorem 18) are folded into the landed acceptance
//! aggregate by one canonical outward summation, while every uncertified case
//! is delegated unchanged. Theorem 19 makes the composition sound whenever the
//! landed solver is; the seam is inert until a gate arms a certificate, so the
//! landed aggregation is byte-identical with an empty registry.
//!
//! (a) `atlas_prepass_is_inert_until_armed` -- the empty registry composes to
//!     the additive identity and the landed bracket is delegated unchanged.
//! (b) `resolved_contribution_contains_its_exact_value` -- a resolved interval
//!     is carried exactly (up to the outward rounding of the aggregate).
//! (c) `unresolved_envelope_is_outward_and_symmetric` -- Theorem 18's envelope
//!     widens the aggregate outward and contains its centre.
//! (d) `composition_is_canonical_across_orders` -- Theorem 23E: the aggregate is
//!     invariant to the insertion order of the contributions.
//! (e) `aggregation_contains_the_exact_partition_total` -- the resolved +
//!     unresolved partition total lies inside the composed interval.
//! (f) `composition_is_deterministic` -- three-run bit identity.
//!
//! `bd_bridge` and the atlas modules are private/frozen-spine leaves, so the
//! suite compiles the module tree directly with `#[path]` (the TOPO-ATLAS-A4 /
//! A4W precedent).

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

pub use exceptions::{Refused, TruckError, Unresolved};
pub use marshal::ExceptionClass;

use bd_bridge::membership::{
    AtlasContribution, arm_atlas_contribution, atlas_contributions, clear_atlas_prepass,
    compose_atlas_contributions, take_atlas_contributions,
};

fn resolved(value: f64) -> AtlasContribution {
    AtlasContribution::Resolved {
        lo: value,
        hi: value,
    }
}

fn unresolved(lo: f64, hi: f64) -> AtlasContribution {
    AtlasContribution::Unresolved { lo, hi }
}

fn contains(interval: (f64, f64), value: f64) -> bool {
    interval.0 <= value && value <= interval.1
}

// ---------------------------------------------------------------------------
// (a) The seam is inert until armed; an empty registry delegates unchanged.
// ---------------------------------------------------------------------------

#[test]
fn atlas_prepass_is_inert_until_armed() {
    clear_atlas_prepass();
    assert!(atlas_contributions().is_empty());

    // The empty composition is the additive identity, so the landed acceptance
    // aggregate is unchanged (the seam adds no certificate and no width).
    assert_eq!(compose_atlas_contributions(&[]), (0.0, 0.0));

    // The landed bracket is delegated unchanged: an unresolved envelope that IS
    // the landed bracket composes to an interval containing it exactly.
    let landed = unresolved(-0.25, 0.75);
    let (lo, hi) = compose_atlas_contributions(&[landed]);
    assert!(lo <= -0.25 && 0.75 <= hi, "the delegated bracket survives");

    // Arming then draining returns exactly the armed set in order.
    clear_atlas_prepass();
    arm_atlas_contribution(resolved(1.5));
    arm_atlas_contribution(unresolved(-0.5, 0.5));
    assert_eq!(
        atlas_contributions(),
        vec![resolved(1.5), unresolved(-0.5, 0.5)]
    );
    assert_eq!(
        take_atlas_contributions(),
        vec![resolved(1.5), unresolved(-0.5, 0.5)]
    );
    assert!(
        atlas_contributions().is_empty(),
        "the drain empties the registry"
    );
}

// ---------------------------------------------------------------------------
// (b) A resolved interval is carried exactly (outward-rounded aggregate).
// ---------------------------------------------------------------------------

#[test]
fn resolved_contribution_contains_its_exact_value() {
    let (lo, hi) = compose_atlas_contributions(&[resolved(0.5)]);
    assert!(contains((lo, hi), 0.5), "the exact value is enclosed");
    // A zero-width exact interval introduces no more than the outward rounding
    // of the aggregate: both endpoints bracket the value.
    assert!(lo <= 0.5 && 0.5 <= hi);

    // A non-degenerate resolved interval from a certified evaluation encloses
    // every value it certifies.
    let interval = AtlasContribution::Resolved {
        lo: 0.25,
        hi: 0.375,
    };
    let (lo, hi) = compose_atlas_contributions(&[interval]);
    assert!(lo <= 0.25 && 0.375 <= hi);
}

// ---------------------------------------------------------------------------
// (c) An unresolved tube envelope widens the aggregate outward (Theorem 18).
// ---------------------------------------------------------------------------

#[test]
fn unresolved_envelope_is_outward_and_symmetric() {
    let exact = resolved(0.8);
    let tube = unresolved(-0.1, 0.1);
    let exact_total = 0.8 + 0.0;
    let (lo, hi) = compose_atlas_contributions(&[exact, tube]);
    // The composed interval contains the exact value and is strictly wider than
    // the resolved interval alone.
    assert!(lo <= exact_total && exact_total <= hi);
    let (resolved_lo, resolved_hi) = compose_atlas_contributions(&[exact]);
    assert!(lo <= resolved_lo && resolved_hi <= hi);
    assert!(lo < resolved_lo && resolved_hi < hi);
}

// ---------------------------------------------------------------------------
// (d) Theorem 23E: canonical aggregation is insertion-order independent.
// ---------------------------------------------------------------------------

#[test]
fn composition_is_canonical_across_orders() {
    let parts = vec![
        resolved(1.25),
        unresolved(-1.0 / 3.0, 1.0 / 7.0),
        resolved(-0.5),
        unresolved(-1.0 / 11.0, 1.0 / 13.0),
        resolved(2.0),
    ];
    let forward = compose_atlas_contributions(&parts);
    let mut reversed = parts.clone();
    reversed.reverse();
    assert_eq!(compose_atlas_contributions(&reversed), forward);

    // An interleaving permutation gives the identical bit pattern.
    let permuted = vec![parts[2], parts[0], parts[4], parts[1], parts[3]];
    assert_eq!(compose_atlas_contributions(&permuted), forward);
}

// ---------------------------------------------------------------------------
// (e) The composed interval contains the exact partition total.
// ---------------------------------------------------------------------------

#[test]
fn aggregation_contains_the_exact_partition_total() {
    // Resolved regions contribute exactly; unresolved tubes contribute a signed
    // uncertainty inside their envelope. Pick the exact total, then verify the
    // composed interval contains it for every admissible tube value.
    let resolved_parts = [1.0 / 2.0, 2.0 / 5.0, 7.0 / 11.0];
    let tubes = [(-1.0 / 10.0, 1.0 / 10.0), (-1.0 / 20.0, 1.0 / 20.0)];
    let mut contributions: Vec<AtlasContribution> =
        resolved_parts.iter().copied().map(resolved).collect();
    contributions.extend(tubes.iter().map(|&(lo, hi)| unresolved(lo, hi)));

    let (lo, hi) = compose_atlas_contributions(&contributions);

    let resolved_total: f64 = resolved_parts.iter().sum();
    // Every admissible tube selection keeps the exact total inside the bracket.
    for &t0 in &[tubes[0].0, 0.0, tubes[0].1] {
        for &t1 in &[tubes[1].0, 0.0, tubes[1].1] {
            assert!(
                contains((lo, hi), resolved_total + t0 + t1),
                "the exact total must lie inside the composed interval"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// (f) Determinism of the composition across three runs.
// ---------------------------------------------------------------------------

fn run_composition() -> ((f64, f64), Vec<AtlasContribution>) {
    clear_atlas_prepass();
    arm_atlas_contribution(resolved(0.5));
    arm_atlas_contribution(unresolved(-0.125, 0.125));
    arm_atlas_contribution(AtlasContribution::Resolved { lo: 0.25, hi: 0.75 });
    let armed = atlas_contributions();
    let composed = compose_atlas_contributions(&armed);
    (composed, armed)
}

#[test]
fn composition_is_deterministic() {
    let first = run_composition();
    let second = run_composition();
    let third = run_composition();
    assert_eq!(first, second, "run 2 must be bit-identical to run 1");
    assert_eq!(second, third, "run 3 must be bit-identical to run 2");
}
