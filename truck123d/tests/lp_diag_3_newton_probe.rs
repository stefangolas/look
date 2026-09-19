//! LP-DIAG-3-NEWTON-PROBE required suite — the float Newton existence probe.
//!
//! The probe is a DIAGNOSTIC: it asks whether the pair's contact system has a
//! zero in the searched box at all, in plain f64, and certifies nothing. This
//! suite pins the four packet invariants:
//!
//! * (a) a synthetic pair with a known interior zero is FOUND (residual below
//!   `1e-9 * scale(w)`, point near the known zero);
//! * (b) a synthetic pair with a provably zero-free box is NOT found (best
//!   residual bounded away from zero);
//! * (c) the probe-off path is inert: the gate refuses every class and the
//!   production census writes its counters only inside the armed guard;
//! * (d) determinism: two probe-on runs are byte-identical (fixed starts).
//!
//! `bd_bridge` is a private module of the `truck123d` library and `lib.rs` is
//! outside this packet's `write_allow`, so the suite compiles the crate's module
//! tree directly with `#[path]` (the LP-DIAG-1 / LP-ADM-2P precedent).

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity
)]

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/mod.rs"]
pub mod atlas_spine;

#[path = "../src/atlas/tangent_tube.rs"]
pub mod atlas_tangent_tube;

mod atlas {
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_spine::{contract, refusal};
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

use bd_bridge::membership::{newton_probe_rows, newton_probe_should_probe};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// The synthetic unit-weight bilinear pair substrate.
// ---------------------------------------------------------------------------

/// A unit-weight row from its `2 x 2` numerator control net.
fn row(numerator: Vec<Vec<[f64; 3]>>) -> VolumeRow {
    let weights = numerator.iter().map(|line| vec![1.0; line.len()]).collect();
    VolumeRow {
        numerator,
        weights,
        orientation: 1.0,
    }
}

/// `P(u,v) = (u, v, 0)`, `Q(s,t) = (s, t, s + t - 1)`: the contact set is
/// `u = s`, `v = t`, `s + t = 1`, an interior zero at `(0.5, 0.5, 0.5, 0.5)`.
fn transversal_pair() -> (Vec<VolumeRow>, Vec<VolumeRow>) {
    let p = row(vec![
        vec![[0.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        vec![[1.0, 0.0, 0.0], [1.0, 1.0, 0.0]],
    ]);
    let q = row(vec![
        vec![[0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
        vec![[1.0, 0.0, 0.0], [1.0, 1.0, 1.0]],
    ]);
    (vec![p], vec![q])
}

/// `P(u,v) = (u, v, 0)`, `Q(s,t) = (s, t, 2 + s + t)`: the third residual
/// component is `-(2 + s + t) in [-4, -2]`, so the box is provably zero-free.
fn disjoint_pair() -> (Vec<VolumeRow>, Vec<VolumeRow>) {
    let p = row(vec![
        vec![[0.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        vec![[1.0, 0.0, 0.0], [1.0, 1.0, 0.0]],
    ]);
    let q = row(vec![
        vec![[0.0, 0.0, 2.0], [0.0, 1.0, 2.0]],
        vec![[1.0, 0.0, 3.0], [1.0, 1.0, 4.0]],
    ]);
    (vec![p], vec![q])
}

// ---------------------------------------------------------------------------
// (a) A known interior zero is found.
// ---------------------------------------------------------------------------

#[test]
fn known_interior_zero_is_found() {
    let (a, b) = transversal_pair();
    let probe = newton_probe_rows(&a, &b).expect("the fixture parses");

    assert!(
        probe.found,
        "the probe must find the interior zero: {probe:?}"
    );
    assert!(
        probe.residual < 1.0e-9,
        "the found residual {} must clear 1e-9 * scale(w)",
        probe.residual
    );
    let known = [0.5, 0.5, 0.5, 0.5];
    for axis in 0..4 {
        assert!(
            (probe.point[axis] - known[axis]).abs() < 1.0e-6,
            "the found point {:?} must sit near the known zero",
            probe.point
        );
    }
    assert!(
        probe.cond.is_finite() && probe.cond > 0.0,
        "a transversal zero must report a finite conditioning estimate: {}",
        probe.cond
    );
    assert!(
        probe.bdist > 0.0,
        "the known zero is interior, so the boundary distance is positive: {}",
        probe.bdist
    );
}

// ---------------------------------------------------------------------------
// (b) A provably zero-free pair is not found.
// ---------------------------------------------------------------------------

#[test]
fn zero_free_pair_is_not_found() {
    let (a, b) = disjoint_pair();
    let probe = newton_probe_rows(&a, &b).expect("the fixture parses");

    assert!(
        !probe.found,
        "a provably zero-free pair must not be found: {probe:?}"
    );
    assert!(
        probe.residual > 1.0e-3,
        "the best residual {} must be bounded away from zero",
        probe.residual
    );
}

// ---------------------------------------------------------------------------
// (c) The probe-off path is inert.
// ---------------------------------------------------------------------------

#[test]
fn probe_off_path_is_inert() {
    for code in [
        "boundary_nontransverse",
        "seed_direction_unresolved",
        "no_contact_curve",
        "pair_rank_floor_failed",
        "budget_exhausted",
        "certified",
    ] {
        assert!(
            !newton_probe_should_probe(false, code),
            "the probe-off path must never probe `{code}`"
        );
    }
    for code in ["boundary_nontransverse", "seed_direction_unresolved"] {
        assert!(
            newton_probe_should_probe(true, code),
            "an armed probe must probe the diagnostic class `{code}`"
        );
    }
    for code in ["no_contact_curve", "certified", "budget_exhausted"] {
        assert!(
            !newton_probe_should_probe(true, code),
            "an armed probe must still skip the non-diagnostic class `{code}`"
        );
    }

    // The production census writes the probe counters only inside the armed,
    // class-filtered guard, so the off path leaves every counter untouched.
    let source = include_str!("../src/bd_bridge.rs");
    assert!(
        source.contains("newton_probe_should_probe(newton_probe_armed(), code)"),
        "the census must gate the probe on the cached atomic + class filter"
    );
    assert!(
        source.contains("census.newton_probe_pairs += 1"),
        "the probe counter must be written in the census"
    );
}

// ---------------------------------------------------------------------------
// (d) Determinism of the fixed-start probe.
// ---------------------------------------------------------------------------

#[test]
fn probe_is_deterministic() {
    let (a, b) = transversal_pair();
    let first = newton_probe_rows(&a, &b).expect("first run parses");
    let second = newton_probe_rows(&a, &b).expect("second run parses");
    assert_eq!(first, second, "two probe-on runs must be identical");
    assert_eq!(
        first.format(),
        second.format(),
        "the emitted lines must be byte-identical"
    );
    assert!(
        first
            .format()
            .starts_with("newton_probe candidate=0 found=1 residual="),
        "the emitted line must carry the required fields: {}",
        first.format()
    );
}
