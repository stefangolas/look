//! CT-406-ISOLATED-EVENTS required suite — the O(Δ log) certified event path
//! for isolated topology events (P19 / Theorem 19).
//!
//! The harness under test is `truck123d/src/atlas/events.rs`. The CT-000 spine
//! (`truck123d/src/atlas/mod.rs`) is frozen and does not declare this Wave-4
//! leaf, and the packet's `write_allow` covers only the module and this suite,
//! so no module-registration edit is made (the CT-202 / CT-400 / CT-402c
//! precedent). The suite compiles `contract.rs`, `chart_inclusion.rs`,
//! `chart_exclusion.rs`, `cover.rs`, `margin.rs`, `coverage.rs` and `events.rs`
//! directly with `#[path]` and re-exports them under an `atlas` module so the
//! module's `crate::atlas::...` paths resolve exactly as they will once a later
//! integration packet registers it.
//!
//! The suite pins the packet's done-when:
//!
//! (a) two transversal branches crossing at an isolated vertex: the event
//!     certifies with branch count `k = 2`, and the refinement work counter is
//!     asserted against the Theorem 19 logarithmic bound;
//! (b) a triple point (three branches through one vertex) refuses
//!     `UncertifiedBranchCount` (adversarial);
//! (c) the event's flux envelope contains the analytic residual-flux
//!     contribution of the hand-derived crossing;
//! (d) the certification is deterministic bit-for-bit.
//!
//! Geometry expectations are independent closed forms, never re-derived through
//! the harness.

#[path = "../src/atlas/contract.rs"]
pub mod contract;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod chart_inclusion;

#[path = "../src/atlas/chart_exclusion.rs"]
pub mod chart_exclusion;

#[path = "../src/atlas/cover.rs"]
pub mod cover;

#[path = "../src/atlas/margin.rs"]
pub mod margin;

#[path = "../src/atlas/coverage.rs"]
pub mod coverage;

#[path = "../src/atlas/events.rs"]
pub mod events;

mod atlas {
    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the `margin.rs`, `coverage.rs` and `events.rs` symbols this suite
    /// pulls in.
    pub mod refusal {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
            TransversalityUncertified,
            TraceAdjacencyUncertified,
            RefinementBudgetExceeded,
            ArrangementUncertified,
        }
    }
    pub use crate::{chart_exclusion, chart_inclusion, contract, cover, coverage, events, margin};
}

use atlas::chart_inclusion::{ContactBox, ContactJacobian, ContactSystem, Interval};
use atlas::coverage::JunctionBox;
use atlas::events::{EventConfig, EventRefusal, EventSystem, certify_event};

// ---------------------------------------------------------------------------
// Interval helpers for the analytic fixtures. The fixtures evaluate their
// residual and Jacobian directly on intervals; exact interval arithmetic is a
// valid enclosure for the monotone polynomial fixtures below.
// ---------------------------------------------------------------------------

/// The degenerate interval `[x, x]`.
fn iv(x: f64) -> Interval {
    [x, x]
}

/// The interval sum.
fn iv_add(a: Interval, b: Interval) -> Interval {
    [a[0] + b[0], a[1] + b[1]]
}

/// The interval difference `a - b`.
fn iv_sub(a: Interval, b: Interval) -> Interval {
    [a[0] - b[1], a[1] - b[0]]
}

/// The interval product `a * b`.
fn iv_mul(a: Interval, b: Interval) -> Interval {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [lo, hi]
}

/// The interval scaling by `s` (sign-aware).
fn iv_scale(a: Interval, s: f64) -> Interval {
    if s >= 0.0 {
        [a[0] * s, a[1] * s]
    } else {
        [a[1] * s, a[0] * s]
    }
}

/// The largest per-axis width of a box.
fn max_width(domain: &ContactBox) -> f64 {
    let mut width = 0.0_f64;
    for axis in domain {
        width = width.max(axis[1] - axis[0]);
    }
    width
}

// ---------------------------------------------------------------------------
// Fixture (a)/(c): two transversal branches. `F1 = (x - a)(y - b)` is the pair
// of planes `x = a` and `y = b`; `F2 = z - c`. The contact set is the two
// lines `x = a, z = c` and `y = b, z = c`, crossing at the isolated vertex
// `(a, b, c)`; the Jacobian is rank-deficient exactly on the line `x = a,
// y = b`, which meets the contact set only at the crossing.
// ---------------------------------------------------------------------------

/// Two transversal contact branches crossing at `(a, b, c)`.
struct CrossingBranches {
    a: f64,
    b: f64,
    c: f64,
}

impl ContactSystem for CrossingBranches {
    fn residual(&self, point: [f64; 3]) -> [f64; 2] {
        [(point[0] - self.a) * (point[1] - self.b), point[2] - self.c]
    }

    fn residual_interval(&self, domain: &ContactBox) -> [Interval; 2] {
        [
            iv_mul(iv_sub(domain[0], iv(self.a)), iv_sub(domain[1], iv(self.b))),
            iv_sub(domain[2], iv(self.c)),
        ]
    }

    fn jacobian(&self, domain: &ContactBox) -> ContactJacobian {
        [
            [
                iv_sub(domain[1], iv(self.b)),
                iv_sub(domain[0], iv(self.a)),
                iv(0.0),
            ],
            [iv(0.0), iv(0.0), iv(1.0)],
        ]
    }
}

impl EventSystem for CrossingBranches {
    fn residual_flux(&self, domain: &ContactBox) -> Interval {
        iv_add(
            iv_add(domain[0], iv_scale(domain[1], 2.0)),
            iv_scale(domain[2], 3.0),
        )
    }
}

// ---------------------------------------------------------------------------
// Fixture (b): a triple point. `F1 = (x - a)(y - b)((x - a) - 3(y - b))` is the
// product of the three lines `x = a`, `y = b`, `x - a = 3(y - b)` through
// `(a, b)`; `F2 = z - c` lifts them to `z = c`. Three branches cross at one
// vertex, so the Krawczyk boundary count is six and the path must refuse.
// ---------------------------------------------------------------------------

/// Three contact branches crossing at the triple point `(a, b, c)`.
struct TriplePoint {
    a: f64,
    b: f64,
    c: f64,
}

impl ContactSystem for TriplePoint {
    fn residual(&self, point: [f64; 3]) -> [f64; 2] {
        let x = point[0] - self.a;
        let y = point[1] - self.b;
        [x * y * (x - 3.0 * y), point[2] - self.c]
    }

    fn residual_interval(&self, domain: &ContactBox) -> [Interval; 2] {
        let x = iv_sub(domain[0], iv(self.a));
        let y = iv_sub(domain[1], iv(self.b));
        [
            iv_mul(iv_mul(x, y), iv_sub(x, iv_scale(y, 3.0))),
            iv_sub(domain[2], iv(self.c)),
        ]
    }

    fn jacobian(&self, domain: &ContactBox) -> ContactJacobian {
        let x = iv_sub(domain[0], iv(self.a));
        let y = iv_sub(domain[1], iv(self.b));
        [
            [
                iv_mul(iv_scale(y, 2.0), iv_sub(x, y)),
                iv_mul(x, iv_sub(x, iv_scale(y, 4.0))),
                iv(0.0),
            ],
            [iv(0.0), iv(0.0), iv(1.0)],
        ]
    }
}

impl EventSystem for TriplePoint {
    fn residual_flux(&self, domain: &ContactBox) -> Interval {
        iv_add(
            iv_add(domain[0], iv_scale(domain[1], 2.0)),
            iv_scale(domain[2], 3.0),
        )
    }
}

/// The `(a, b, c)` of the crossing fixture and its asymmetric event box.
fn crossing_fixture() -> (CrossingBranches, JunctionBox) {
    let a = 0.317;
    let b = -0.211;
    let c = 0.123;
    let domain = [
        [a - 0.03, a + 0.02],
        [b - 0.02, b + 0.03],
        [c - 0.03, c + 0.02],
    ];
    (
        CrossingBranches { a, b, c },
        JunctionBox {
            id: 7,
            domain,
            isolated: true,
        },
    )
}

/// The triple-point fixture and its asymmetric event box.
fn triple_fixture() -> (TriplePoint, JunctionBox) {
    let a = 0.317;
    let b = -0.211;
    let c = 0.123;
    let domain = [
        [a - 0.03, a + 0.045],
        [b - 0.03, b + 0.045],
        [c - 0.03, c + 0.045],
    ];
    (
        TriplePoint { a, b, c },
        JunctionBox {
            id: 11,
            domain,
            isolated: true,
        },
    )
}

// ---------------------------------------------------------------------------
// (a) Two transversal branches: branch count two and the log work bound.
// ---------------------------------------------------------------------------

#[test]
fn atlas_events_two_transversal_branches_certify_with_branch_count_two() {
    let (system, junction) = crossing_fixture();
    let config = EventConfig::new(1.0e-6, 1.0e-12, 256);

    let event = certify_event(&system, &junction, 1, config)
        .expect("the transversal crossing must certify");

    assert_eq!(event.id, 7);
    assert_eq!(event.selector, 1);
    assert_eq!(
        event.branch_count, 2,
        "the crossing is a transversal crossing of exactly two branches"
    );
    assert!(
        event.envelope_width <= config.envelope_target,
        "the envelope must meet the target: width {}",
        event.envelope_width
    );
    assert!(
        max_width(&event.event_box) <= max_width(&junction.domain),
        "localisation may only shrink the event box"
    );

    // The O(Δ log) work counter against the structural Theorem 19 bound. Each
    // level bisects the longest axis, so after `d` levels every axis is at most
    // `max_width / 2^(d/3)`; the flux density has max-norm Lipschitz constant
    // `|1| + |2| + |3| = 6`, so `d` levels suffice once `6 * max_width / tau`
    // has been halved `d/3` times.
    let flux_lipschitz = 6.0;
    let halvings = (flux_lipschitz * max_width(&junction.domain) / config.envelope_target).log2();
    let bound = 3 * (halvings.ceil() as usize + 1) + 1;
    assert!(
        event.depth <= bound,
        "the event path must terminate in bounded work: depth {} <= {}",
        event.depth,
        bound
    );
    assert!(
        event.work > 2 * event.depth,
        "the work counter must count the margin evaluations"
    );
    eprintln!(
        "CT-406 fixture (a): k={} depth={} work={} envelope_width={:.6e}",
        event.branch_count, event.depth, event.work, event.envelope_width
    );
}

#[test]
fn atlas_events_refinement_work_is_logarithmic_in_the_target() {
    let (system, junction) = crossing_fixture();
    let coarse = certify_event(
        &system,
        &junction,
        1,
        EventConfig::new(1.0e-3, 1.0e-12, 512),
    )
    .expect("coarse target certifies");
    let fine = certify_event(
        &system,
        &junction,
        1,
        EventConfig::new(1.0e-9, 1.0e-12, 512),
    )
    .expect("fine target certifies");

    // A million-fold target shrink is a factor 20 in log2; the width is a sum
    // over the three axes, so the level count may grow by at most three splits
    // per halving plus the constant initial level.
    let halvings = (1.0e-3_f64 / 1.0e-9_f64).log2().ceil() as usize;
    let allowed = 3 * (halvings + 1) + 1;
    assert!(
        fine.depth <= coarse.depth + allowed,
        "the level count must grow logarithmically: {} -> {} (allowed +{})",
        coarse.depth,
        fine.depth,
        allowed
    );
    assert!(
        fine.work <= 4 * fine.depth + 64,
        "the event work must stay proportional to the level count: work {} depth {}",
        fine.work,
        fine.depth
    );
    eprintln!(
        "CT-406 fixture (a, log law): depth {} -> {} (halvings {}), work {} -> {}",
        coarse.depth, fine.depth, halvings, coarse.work, fine.work
    );
}

// ---------------------------------------------------------------------------
// (b) A triple point refuses `UncertifiedBranchCount`.
// ---------------------------------------------------------------------------

#[test]
fn atlas_events_triple_point_refuses_uncertified_branch_count() {
    let (system, junction) = triple_fixture();
    let refusal = certify_event(
        &system,
        &junction,
        1,
        EventConfig::new(1.0e-6, 1.0e-12, 256),
    )
    .expect_err("a triple point must refuse the event path");

    assert_eq!(
        refusal,
        EventRefusal::UncertifiedBranchCount,
        "the adversarial triple point must be refused, not covered"
    );
    assert_eq!(refusal.code(), "uncertified_branch_count");
    assert_eq!(
        refusal.atlas_refusal(),
        atlas::refusal::AtlasRefusal::TraceAdjacencyUncertified
    );
    eprintln!("CT-406 fixture (b): refusal={}", refusal.code());
}

// ---------------------------------------------------------------------------
// (c) The envelope contains the analytic crossing flux.
// ---------------------------------------------------------------------------

#[test]
fn atlas_events_envelope_contains_the_analytic_crossing_flux() {
    let (system, junction) = crossing_fixture();
    let a = 0.317;
    let b = -0.211;
    let c = 0.123;
    let analytic = a + 2.0 * b + 3.0 * c;
    let config = EventConfig::new(1.0e-8, 1.0e-12, 256);

    let event = certify_event(&system, &junction, 1, config).expect("certifies");
    assert!(
        event.envelope[0] <= analytic && analytic <= event.envelope[1],
        "the envelope must contain the analytic crossing flux {analytic}: {:?}",
        event.envelope
    );

    // The selector negates the contribution.
    let negated = certify_event(&system, &junction, -1, config).expect("certifies");
    assert!(
        negated.envelope[0] <= -analytic && -analytic <= negated.envelope[1],
        "the negated envelope must contain -{analytic}: {:?}",
        negated.envelope
    );
    eprintln!(
        "CT-406 fixture (c): analytic={analytic:.17e} envelope=[{:.17e}, {:.17e}]",
        event.envelope[0], event.envelope[1]
    );
}

// ---------------------------------------------------------------------------
// (d) Determinism: the certification reproduces bit-for-bit.
// ---------------------------------------------------------------------------

#[test]
fn atlas_events_are_deterministic_bit_for_bit() {
    let (system, junction) = crossing_fixture();
    let config = EventConfig::new(1.0e-7, 1.0e-12, 256);

    let first = certify_event(&system, &junction, 1, config).expect("first run");
    let second = certify_event(&system, &junction, 1, config).expect("second run");

    assert_eq!(first, second, "the event must rebuild identically");
    assert_eq!(
        first.envelope[0].to_bits(),
        second.envelope[0].to_bits(),
        "the envelope lower endpoint must reproduce bit-for-bit"
    );
    assert_eq!(
        first.envelope[1].to_bits(),
        second.envelope[1].to_bits(),
        "the envelope upper endpoint must reproduce bit-for-bit"
    );
    assert_eq!(first.depth, second.depth);
    assert_eq!(first.work, second.work);
    assert_eq!(first.event_box, second.event_box);
    eprintln!(
        "CT-406 fixture (d): envelope_bits=[{:#018x}, {:#018x}] depth={} work={}",
        first.envelope[0].to_bits(),
        first.envelope[1].to_bits(),
        first.depth,
        first.work
    );
}

// ---------------------------------------------------------------------------
// Supporting: the typed refusals and the not-an-event controls.
// ---------------------------------------------------------------------------

#[test]
fn atlas_events_regular_box_refuses_margin_certified() {
    let (system, _) = crossing_fixture();
    let a = 0.317;
    let b = -0.211;
    let c = 0.123;
    let domain = [[a + 0.5, a + 0.6], [b + 0.5, b + 0.6], [c - 0.01, c + 0.01]];
    let junction = JunctionBox {
        id: 3,
        domain,
        isolated: true,
    };
    let refusal = certify_event(&system, &junction, 1, EventConfig::new(1.0e-6, 1.0e-12, 64))
        .expect_err("a regular box is not an event");
    assert_eq!(refusal, EventRefusal::MarginCertified);
    assert_eq!(refusal.code(), "margin_certified");
}

#[test]
fn atlas_events_unisolated_junction_refuses_uncertified() {
    let (system, junction) = crossing_fixture();
    let unisolated = JunctionBox {
        id: junction.id,
        domain: junction.domain,
        isolated: false,
    };
    let refusal = certify_event(
        &system,
        &unisolated,
        1,
        EventConfig::new(1.0e-6, 1.0e-12, 64),
    )
    .expect_err("a junction that CT-402c did not certify isolated is refused");
    assert_eq!(refusal, EventRefusal::EventUncertified);
    assert_eq!(refusal.code(), "event_uncertified");
    assert_eq!(
        refusal.atlas_refusal(),
        atlas::refusal::AtlasRefusal::ArrangementUncertified
    );
}

#[test]
fn atlas_events_refusal_codes_are_stable() {
    for (refusal, slug) in [
        (EventRefusal::MarginCertified, "margin_certified"),
        (EventRefusal::UncertifiedIsolation, "uncertified_isolation"),
        (
            EventRefusal::UncertifiedBranchCount,
            "uncertified_branch_count",
        ),
        (
            EventRefusal::EnvelopeBudgetExceeded,
            "envelope_budget_exceeded",
        ),
        (EventRefusal::EventUncertified, "event_uncertified"),
    ] {
        assert_eq!(refusal.code(), slug);
    }
    assert_eq!(
        EventRefusal::EnvelopeBudgetExceeded.atlas_refusal(),
        atlas::refusal::AtlasRefusal::RefinementBudgetExceeded
    );
}
