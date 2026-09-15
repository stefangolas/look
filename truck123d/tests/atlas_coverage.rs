//! CT-402C-PROJECTION-COVERAGE-JUNCTIONS required suite — T4 projection
//! coverage and T5 junction isolation.
//!
//! The harness under test is `truck123d/src/atlas/coverage.rs`. The CT-000
//! spine (`truck123d/src/atlas/mod.rs`) is frozen and does not declare this
//! Wave-4 leaf, and the packet's `write_allow` covers only the module and this
//! suite, so no module-registration edit is made (that would be a writeset
//! violation). The suite compiles `contract.rs`, `chart_inclusion.rs`,
//! `chart_exclusion.rs`, `cover.rs`, `margin.rs` and `coverage.rs` directly
//! with `#[path]` and re-exports them under an `atlas` module so the module's
//! `crate::atlas::...` paths resolve exactly as they will once a later
//! integration packet registers it — the landed `atlas_cover.rs` pattern.
//!
//! The suite pins the packet's done-when:
//!
//! (a) two transversal contact lines: the partition is total — every leaf is
//!     excluded or charted, and the chart leaves reconnect to CT-402a's cover
//!     exactly (same domains and certificates);
//! (b) a line-contact junction: exactly one junction box, isolated on the
//!     crossing, with the rest of the partition excluded or charted;
//! (c) a tangential contact: the singular locus cannot be confined to one box,
//!     so the junction region refuses `ProjectionIncomplete` at MIN_BOX (the
//!     honest limit), and the refused boxes are never silently dropped;
//! (d) determinism: bit-identical coverage on repeated runs.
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

mod atlas {
    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the `contract.rs` and `margin.rs` symbols this suite pulls in.
    pub mod refusal {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
            TransversalityUncertified,
        }
    }
    pub use crate::{chart_exclusion, chart_inclusion, contract, cover, coverage, margin};
}

use atlas::chart_inclusion::{ContactBox, ContactJacobian, ContactSystem, Interval};
use atlas::contract::{interval_add, interval_scale};
use atlas::cover::{CoverConfig, CoverTerminal, chart_cover, cover_contact_curve};
use atlas::coverage::{
    CoverageConfig, LeafClass, ProjectionCoverage, ProjectionRefusal, cover_projection,
    projection_coverage,
};

// ---------------------------------------------------------------------------
// Outward-rounded interval helpers for the analytic fixtures.
//
// `chart_inclusion`'s own multiplication helpers are private to the module; the
// fixtures re-derive the same outward-rounded product so the ground truth is
// independent of the harness.
// ---------------------------------------------------------------------------

/// The degenerate interval `[x, x]`.
fn iv(x: f64) -> [f64; 2] {
    [x, x]
}

/// The outward-rounded interval product `a * b`.
fn mul(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [lo.next_down(), hi.next_up()]
}

/// The outward-rounded square `a * a`.
fn sq(a: [f64; 2]) -> [f64; 2] {
    mul(a, a)
}

/// The outward-rounded interval difference `a - b`.
fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[1], a[1] - b[0]]
}

/// The axis-aligned box `[center - half, center + half]^3`.
fn box_around(center: [f64; 3], half: f64) -> ContactBox {
    [
        [center[0] - half, center[0] + half],
        [center[1] - half, center[1] + half],
        [center[2] - half, center[2] + half],
    ]
}

/// Whether the closed box contains `point`.
fn contains_point(domain: &ContactBox, point: [f64; 3]) -> bool {
    (0..3).all(|axis| domain[axis][0] <= point[axis] && point[axis] <= domain[axis][1])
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
// Fixture (a): two transversal surfaces `F1 = x^2 - 1`, `F2 = y`. The contact
// set is the pair of analytic lines `x = +-1, y = 0` (the CT-402a fixture), so
// the chart cover subdivides and the coverage must reuse it exactly.
// ---------------------------------------------------------------------------

/// `F1 = x^2 - 1`, `F2 = y`: the two analytic lines `x = +-1, y = 0`.
struct TwoLines;

impl ContactSystem for TwoLines {
    fn residual(&self, point: [f64; 3]) -> [f64; 2] {
        [point[0] * point[0] - 1.0, point[1]]
    }

    fn residual_interval(&self, domain: &ContactBox) -> [Interval; 2] {
        [interval_add(sq(domain[0]), iv(-1.0)), domain[1]]
    }

    fn jacobian(&self, domain: &ContactBox) -> ContactJacobian {
        [
            [interval_scale(domain[0], 2.0), iv(0.0), iv(0.0)],
            [iv(0.0), iv(1.0), iv(0.0)],
        ]
    }
}

// ---------------------------------------------------------------------------
// Fixture (b): a line-contact junction. `F1 = (x - a)(y - b)`, `F2 = z - c`.
// The contact set is the two straight lines `x = a, z = c` and `y = b, z = c`,
// crossing at the junction `(a, b, c)`. The Jacobian is rank-deficient exactly
// on the line `x = a, y = b`, which meets the contact set only at the
// crossing: an isolated singular point. The crossing is placed off the
// subdivision grid so the isolation can confine it to a single MIN_BOX box.
// ---------------------------------------------------------------------------

/// `F1 = (x - a)(y - b)`, `F2 = z - c`: two plane-plane line contacts crossing
/// at the junction `(a, b, c)`.
struct LineJunction {
    a: f64,
    b: f64,
    c: f64,
}

impl ContactSystem for LineJunction {
    fn residual(&self, point: [f64; 3]) -> [f64; 2] {
        [(point[0] - self.a) * (point[1] - self.b), point[2] - self.c]
    }

    fn residual_interval(&self, domain: &ContactBox) -> [Interval; 2] {
        [
            mul(sub(domain[0], iv(self.a)), sub(domain[1], iv(self.b))),
            sub(domain[2], iv(self.c)),
        ]
    }

    fn jacobian(&self, domain: &ContactBox) -> ContactJacobian {
        [
            [
                sub(domain[1], iv(self.b)),
                sub(domain[0], iv(self.a)),
                iv(0.0),
            ],
            [iv(0.0), iv(0.0), iv(1.0)],
        ]
    }
}

// ---------------------------------------------------------------------------
// Fixture (c): two internally tangent spheres (the CT-402a adversarial
// fixture). Their contact is the single point `(0, 0, 1)`, but the Jacobian is
// rank-deficient along the whole `z` axis `x = y = 0`, so the singular locus
// has positive dimension and cannot be isolated to one box.
// ---------------------------------------------------------------------------

/// `F1 = x^2 + y^2 + z^2 - 1`, `F2 = x^2 + y^2 + (z - 2)^2 - 1`.
struct TangentSpheres;

impl ContactSystem for TangentSpheres {
    fn residual(&self, point: [f64; 3]) -> [f64; 2] {
        [
            point[0] * point[0] + point[1] * point[1] + point[2] * point[2] - 1.0,
            point[0] * point[0] + point[1] * point[1] + (point[2] - 2.0) * (point[2] - 2.0) - 1.0,
        ]
    }

    fn residual_interval(&self, domain: &ContactBox) -> [Interval; 2] {
        let first = interval_add(
            interval_add(interval_add(iv(-1.0), sq(domain[0])), sq(domain[1])),
            sq(domain[2]),
        );
        let shifted = [domain[2][0] - 2.0, domain[2][1] - 2.0];
        let second = interval_add(
            interval_add(interval_add(iv(-1.0), sq(domain[0])), sq(domain[1])),
            sq(shifted),
        );
        [first, second]
    }

    fn jacobian(&self, domain: &ContactBox) -> ContactJacobian {
        [
            [
                interval_scale(domain[0], 2.0),
                interval_scale(domain[1], 2.0),
                interval_scale(domain[2], 2.0),
            ],
            [
                interval_scale(domain[0], 2.0),
                interval_scale(domain[1], 2.0),
                interval_scale([domain[2][0] - 2.0, domain[2][1] - 2.0], 2.0),
            ],
        ]
    }
}

// ---------------------------------------------------------------------------
// (a) Two transversal lines: the partition is total and reuses CT-402a exactly.
// ---------------------------------------------------------------------------

#[test]
fn transversal_lines_partition_is_total_and_reuses_the_chart_cover() {
    let root = [[-1.9, 2.1], [-1.1, 0.9], [-1.0, 1.0]];
    let seed = [1.0, 0.0, 0.0];
    let config = CoverageConfig::new(1.0e-2);

    let coverage = cover_projection(&TwoLines, seed, root, config)
        .expect("the two-line coverage must be total");

    let counts = coverage.counts();
    assert_eq!(counts.refused, 0, "no MIN_BOX refusal on transversal lines");
    assert_eq!(counts.junction, 0, "a transversal line has no junction");
    assert_eq!(counts.chart, 4, "two lines x two z-halves");
    assert_eq!(counts.excluded, 8);
    assert_eq!(counts.terminal, 12, "hand-computed bound");
    assert!(coverage.is_total());
    assert!(coverage.refusal().is_none());

    // The chart leaves reconnect to CT-402a's cover exactly: same count, same
    // boxes (ids, domains, certificates) in the same order.
    let reference =
        cover_contact_curve(&TwoLines, seed, root, CoverConfig::new(1.0e-2)).expect("cover");
    let reference_charts: Vec<_> = reference
        .included()
        .map(|b| (b.id, b.domain, b.certificate().unwrap().clone()))
        .collect();
    let chart_leaves: Vec<_> = coverage
        .charts()
        .map(|b| (b.id, b.domain, b.certificate().unwrap().clone()))
        .collect();
    assert_eq!(
        chart_leaves, reference_charts,
        "charts must reconnect exactly"
    );

    // Every leaf is decided; nothing is silently dropped.
    assert!(
        coverage
            .leaves
            .iter()
            .all(|b| b.is_chart() || b.is_excluded())
    );
}

// ---------------------------------------------------------------------------
// (b) A line-contact junction: exactly one isolated junction box.
// ---------------------------------------------------------------------------

#[test]
fn line_contact_junction_is_isolated() {
    let a = 0.317;
    let b = -0.211;
    let c = 0.123;
    let system = LineJunction { a, b, c };
    let root = [[-0.5, 1.0], [-1.0, 0.5], [-0.5, 0.8]];
    let config = CoverageConfig::new(5.0e-2);

    let coverage = projection_coverage(&system, [a, b, c], root, config);

    let counts = coverage.counts();
    assert_eq!(
        counts.junction,
        1,
        "exactly one junction box on the crossing: {:?}",
        coverage
            .leaves
            .iter()
            .map(|b| (b.id, b.class.clone()))
            .collect::<Vec<_>>()
    );
    assert_eq!(counts.refused, 0, "the isolated junction is not a refusal");
    assert!(coverage.is_total());
    assert!(coverage.refusal().is_none());

    // The one junction is isolated, sits at MIN_BOX, and contains the crossing.
    let junction = coverage.junctions().next().expect("one junction leaf");
    let record = junction.junction().expect("a junction record");
    assert!(record.isolated, "the junction must be certified isolated");
    assert!(
        max_width(&junction.domain) <= config.min_width,
        "the junction is isolated at MIN_BOX: {:?}",
        junction.domain
    );
    assert!(
        contains_point(&junction.domain, [a, b, c]),
        "the junction box must contain the crossing: {:?}",
        junction.domain
    );

    // The rest of the partition is excluded or charted.
    assert!(
        coverage
            .leaves
            .iter()
            .filter(|b| !b.is_junction())
            .all(|b| b.is_chart() || b.is_excluded())
    );
}

// ---------------------------------------------------------------------------
// (c) A tangential contact: the junction region refuses `ProjectionIncomplete`.
// ---------------------------------------------------------------------------

#[test]
fn tangential_contact_refuses_projection_incomplete() {
    // Two internally tangent spheres: the contact is the single point
    // `(0, 0, 1)`, but the rank deficiency is the whole `z` axis through it, so
    // the singular region cannot be confined to one box.
    let point = [0.0, 0.0, 1.0];
    let root = box_around(point, 1.0e-2);
    let config = CoverageConfig::new(1.0e-2);

    let refusal = cover_projection(&TangentSpheres, point, root, config)
        .expect_err("a tangential contact must refuse the coverage");
    assert_eq!(refusal.code(), "projection_incomplete");
    let ProjectionRefusal::ProjectionIncomplete { boxes } = refusal;
    assert!(
        !boxes.is_empty(),
        "the refusal must carry the MIN_BOX boxes"
    );
    assert!(
        boxes.iter().all(|b| b.is_refused()),
        "every refused box must be a ProjectionIncomplete leaf"
    );
    assert!(
        boxes
            .iter()
            .all(|b| max_width(&b.domain) <= config.min_width),
        "the refusal is localised at MIN_BOX"
    );

    // The raw coverage keeps the same boxes; the typed accessor agrees with the
    // checked entry point (nothing is dropped between them).
    let raw = projection_coverage(&TangentSpheres, point, root, config);
    assert_eq!(raw.counts().refused, boxes.len());
    assert_eq!(raw.counts().junction, 0, "a spread locus is not a junction");
    assert!(!raw.is_total());
    assert_eq!(
        raw.refusal(),
        Some(ProjectionRefusal::ProjectionIncomplete { boxes })
    );
}

// ---------------------------------------------------------------------------
// (d) Determinism: bit-identical coverage on repeated runs.
// ---------------------------------------------------------------------------

#[test]
fn coverage_is_deterministic() {
    let cases: [(ProjectionCoverage, ProjectionCoverage); 3] = [
        (
            projection_coverage(
                &TwoLines,
                [1.0, 0.0, 0.0],
                [[-1.9, 2.1], [-1.1, 0.9], [-1.0, 1.0]],
                CoverageConfig::new(1.0e-2),
            ),
            projection_coverage(
                &TwoLines,
                [1.0, 0.0, 0.0],
                [[-1.9, 2.1], [-1.1, 0.9], [-1.0, 1.0]],
                CoverageConfig::new(1.0e-2),
            ),
        ),
        (
            projection_coverage(
                &LineJunction {
                    a: 0.317,
                    b: -0.211,
                    c: 0.123,
                },
                [0.317, -0.211, 0.123],
                [[-0.5, 1.0], [-1.0, 0.5], [-0.5, 0.8]],
                CoverageConfig::new(5.0e-2),
            ),
            projection_coverage(
                &LineJunction {
                    a: 0.317,
                    b: -0.211,
                    c: 0.123,
                },
                [0.317, -0.211, 0.123],
                [[-0.5, 1.0], [-1.0, 0.5], [-0.5, 0.8]],
                CoverageConfig::new(5.0e-2),
            ),
        ),
        (
            projection_coverage(
                &TangentSpheres,
                [0.0, 0.0, 1.0],
                box_around([0.0, 0.0, 1.0], 1.0e-2),
                CoverageConfig::new(1.0e-2),
            ),
            projection_coverage(
                &TangentSpheres,
                [0.0, 0.0, 1.0],
                box_around([0.0, 0.0, 1.0], 1.0e-2),
                CoverageConfig::new(1.0e-2),
            ),
        ),
    ];

    for (first, second) in cases {
        assert_eq!(first.leaves, second.leaves, "leaves must match bit-for-bit");
        assert_eq!(first.counts(), second.counts(), "counts must match");
        let first_ids: Vec<u64> = first.leaves.iter().map(|b| b.id).collect();
        let second_ids: Vec<u64> = second.leaves.iter().map(|b| b.id).collect();
        assert_eq!(first_ids, second_ids);
        assert!(first_ids.windows(2).all(|pair| pair[0] < pair[1]));

        let first_json = serde_json::to_string(&first).expect("coverage serializes");
        let second_json = serde_json::to_string(&second).expect("coverage serializes");
        assert_eq!(first_json, second_json);
    }
}

// ---------------------------------------------------------------------------
// The raw cover and the coverage agree on the chart/exclusion leaves: the
// coverage never reclassifies a decided CT-402a box.
// ---------------------------------------------------------------------------

#[test]
fn coverage_preserves_the_decided_chart_cover_leaves() {
    let root = [[-1.9, 2.1], [-1.1, 0.9], [-1.0, 1.0]];
    let seed = [1.0, 0.0, 0.0];
    let config = CoverageConfig::new(1.0e-2);
    let cover = chart_cover(&TwoLines, seed, root, CoverConfig::new(1.0e-2));
    let coverage = projection_coverage(&TwoLines, seed, root, config);

    assert_eq!(cover.terminal.len(), coverage.leaves.len());
    for (reference, leaf) in cover.terminal.iter().zip(coverage.leaves.iter()) {
        assert_eq!(reference.id, leaf.id);
        assert_eq!(reference.domain, leaf.domain);
        match &reference.terminal {
            CoverTerminal::Included(certificate) => {
                assert!(leaf.is_chart());
                assert_eq!(leaf.certificate(), Some(certificate));
            }
            CoverTerminal::Excluded => assert!(leaf.is_excluded()),
            CoverTerminal::Incomplete => {
                // On this fixture the cover is complete, so this arm is dead.
                assert!(matches!(leaf.class, LeafClass::Refused));
            }
        }
    }
}
