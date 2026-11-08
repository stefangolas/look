//! PATHFIX-1: the production-path fixes measured on their own contracts.
//!
//! Synthetic contract cases for the Stage R unblockers live here; the real-row
//! measurements are in `trace1.rs` / `flow1_cells.rs`.
//!
//! ```console
//! cargo test --profile quick -p truck123d --test pathfix_rows
//! ```

#![deny(clippy::unwrap_used)]

use truck_shapeops::boolean::contact::centre_in_enclosure;

/// The enclosure check is off by rounding on a zero-width axis: a centre one
/// float step below the net hull's rounded `low` must pass, and a value farther
/// out than the documented slack must still be refused.
#[test]
fn centre_eval_slack_admits_two_ulps_and_refuses_beyond_it() {
    let low = 318.946_f64;
    let high = 318.946_f64;
    let step = f64::EPSILON * low.abs();
    let lo = [0.0, low, 0.0];
    let hi = [1.0, high, 1.0];

    let two_ulps_below = [0.5, low - 2.0 * step, 0.5];
    assert!(
        centre_in_enclosure(lo, hi, two_ulps_below),
        "a centre within 2 ulps of a zero-width axis must be contained"
    );

    let clearly_outside = [0.5, low - 10.0 * step, 0.5];
    assert!(
        !centre_in_enclosure(lo, hi, clearly_outside),
        "a centre farther outside the box than the slack must be refused"
    );

    let inside = [0.5, low, 0.5];
    assert!(centre_in_enclosure(lo, hi, inside));
}
