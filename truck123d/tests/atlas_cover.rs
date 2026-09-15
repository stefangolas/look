//! CT-402A-CHART-COVER required suite — T1: the certified chart cover is
//! finite and total.
//!
//! The harness under test is `truck123d/src/atlas/cover.rs`. The CT-000 spine
//! (`truck123d/src/atlas/mod.rs`) is frozen and does not declare this Wave-4
//! leaf, and the packet's `write_allow` covers only the module and this suite,
//! so no module-registration edit is made (that would be a writeset violation).
//! The suite compiles `contract.rs`, `chart_inclusion.rs`, `chart_exclusion.rs`
//! and `cover.rs` directly with `#[path]` and re-exports them under an `atlas`
//! module so the module's `crate::atlas::...` paths resolve exactly as they
//! will once a later integration packet registers it — the landed
//! `atlas_continuation.rs` / `atlas_chart_exclusion.rs` pattern.
//!
//! The suite pins the packet's three obligations:
//!
//! (a) two transversal boxes — the cover is finite, every terminal box is
//!     included or excluded, and the count matches the hand-computed bound on
//!     the analytic line intersection (a single affine line is one chart; the
//!     two-line fixture subdivides to four charts);
//! (b) a tangential contact — the cover terminates with `CoverIncomplete`
//!     refused on the tangential region (adversarial), and the refused boxes
//!     are never silently dropped;
//! (c) determinism — identical cover on repeated runs (box ids, order, count).

#[path = "../src/atlas/contract.rs"]
pub mod contract;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod chart_inclusion;

#[path = "../src/atlas/chart_exclusion.rs"]
pub mod chart_exclusion;

#[path = "../src/atlas/cover.rs"]
pub mod cover;

mod atlas {
    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the `contract.rs` symbols this suite pulls in.
    pub mod refusal {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
        }
    }
    pub use crate::{chart_exclusion, chart_inclusion, contract, cover};
}

use atlas::chart_inclusion::{ContactBox, ContactJacobian, ContactSystem, Interval};
use atlas::contract::{interval_add, interval_scale};
use atlas::cover::{
    ChartCover, CoverConfig, CoverRefusal, CoverTerminal, chart_cover, cover_contact_curve,
};

// ---------------------------------------------------------------------------
// Outward-rounded interval helpers for the analytic fixtures.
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

// ---------------------------------------------------------------------------
// Fixture (a): two transversal box faces, `F1 = x`, `F2 = y`. The contact curve
// is the analytic `z` axis.
// ---------------------------------------------------------------------------

/// `F1 = x`, `F2 = y`: two perpendicular box faces crossing in the `z` axis.
struct TwoBoxFaces;

impl ContactSystem for TwoBoxFaces {
    fn residual(&self, point: [f64; 3]) -> [f64; 2] {
        [point[0], point[1]]
    }

    fn residual_interval(&self, domain: &ContactBox) -> [Interval; 2] {
        [domain[0], domain[1]]
    }

    fn jacobian(&self, _domain: &ContactBox) -> ContactJacobian {
        [[iv(1.0), iv(0.0), iv(0.0)], [iv(0.0), iv(1.0), iv(0.0)]]
    }
}

// ---------------------------------------------------------------------------
// Fixture (a'): two transversal surfaces, `F1 = x^2 - 1`, `F2 = y`. The
// contact set is the pair of analytic lines `x = +-1, y = 0`, which forces the
// subdivision loop to run: the root contains two branches and cannot certify.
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
// Fixture (b): two internally tangent spheres. Their contact degenerates to the
// single tangential point `(0, 0, 1)`; the midpoint graph Jacobian is singular,
// so no chart exists there and the cover can only reach MIN_BOX.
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

/// Whether `terminal` is `Included` or `Excluded` (never `Incomplete`).
fn is_decided(terminal: &CoverTerminal) -> bool {
    matches!(
        terminal,
        CoverTerminal::Included(_) | CoverTerminal::Excluded
    )
}

// ---------------------------------------------------------------------------
// (a) Two transversal box faces: the analytic line is one certified chart and
// the cover is complete.
// ---------------------------------------------------------------------------

#[test]
fn transversal_line_cover_is_one_chart() {
    // The two box faces `x = 0` and `y = 0` meet in the `z` axis, interior to
    // the root. The affine Krawczyk image collapses to the exact graph point,
    // so the whole root certifies as ONE chart: the hand-computed bound on the
    // analytic line intersection is exactly one box.
    let root = box_around([0.0, 0.0, 0.0], 1.0);
    let config = CoverConfig::new(1.0e-3);
    let cover = cover_contact_curve(&TwoBoxFaces, [0.0, 0.0, 0.0], root, config)
        .expect("the affine line must certify a complete cover");

    let counts = cover.counts();
    assert_eq!(
        counts.incomplete, 0,
        "no MIN_BOX refusal on a transversal line"
    );
    assert_eq!(counts.included, 1, "the analytic line is one chart");
    assert_eq!(counts.excluded, 0);
    assert_eq!(counts.terminal, 1, "hand-computed bound: one terminal box");
    assert!(cover.is_complete());
    assert!(
        cover
            .terminal
            .iter()
            .all(|b| is_decided(&b.terminal) && (b.is_included() || b.is_excluded()))
    );

    // The one chart covers the root and marches along `t` (`z`), with the
    // graph axes `(x, y)`.
    let chart = cover.included().next().expect("one included chart");
    assert_eq!(chart.domain, root);
    let certificate = chart
        .certificate()
        .expect("included boxes carry a certificate");
    assert_eq!(certificate.marching, 2);
    assert_eq!(certificate.marching_name(), "t");
    assert_eq!(certificate.graph_axes, [0, 1]);
    assert!(certificate.containment_ratio() < 1.0e-12);
}

// ---------------------------------------------------------------------------
// (a') Two transversal surfaces whose contact is two analytic lines: the root
// cannot certify, so the deterministic subdivision loop runs to a finite,
// complete cover.
// ---------------------------------------------------------------------------

#[test]
fn two_transversal_lines_cover_is_finite_and_complete() {
    // The root contains BOTH analytic lines `x = -1` and `x = +1`; no single
    // graph chart covers two branches, so the cover subdivides until each line
    // is isolated, then covers each line's `z` segment.
    //
    // Hand-computed bound. The root is
    // `x in [-1.9, 2.1]`, `y in [-1.1, 0.9]`, `z in [-1, 1]`, and MIN_BOX is
    // far below the chart scale. The two lines are isolated by the x/y splits;
    // the remaining `z` extent (width 2) is bisected once, so each line is
    // covered by exactly TWO charts: 2 lines * 2 z-halves = 4 charts. The rest
    // of the partition excludes, giving 12 terminal boxes in all.
    let root = [[-1.9, 2.1], [-1.1, 0.9], [-1.0, 1.0]];
    let config = CoverConfig::new(1.0e-2);
    let cover = cover_contact_curve(&TwoLines, [1.0, 0.0, 0.0], root, config)
        .expect("the two-line cover must be complete");

    let counts = cover.counts();
    assert_eq!(counts.incomplete, 0);
    assert_eq!(counts.included, 4, "two lines x two z-halves");
    assert_eq!(counts.excluded, 8);
    assert_eq!(counts.terminal, 12, "hand-computed bound");
    assert!(cover.is_complete());
    assert!(cover.terminal.iter().all(|b| is_decided(&b.terminal)));

    // Every chart contains exactly one of the two analytic lines in its
    // interior, and the included boxes cover both lines.
    for chart in cover.included() {
        let has_left = chart.domain[0][0] < -1.0 && -1.0 < chart.domain[0][1];
        let has_right = chart.domain[0][0] < 1.0 && 1.0 < chart.domain[0][1];
        assert!(
            has_left ^ has_right,
            "chart {} must isolate exactly one line: {:?}",
            chart.id,
            chart.domain
        );
    }
    let left_charts = cover
        .included()
        .filter(|b| b.domain[0][0] < -1.0 && -1.0 < b.domain[0][1])
        .count();
    let right_charts = cover
        .included()
        .filter(|b| b.domain[0][0] < 1.0 && 1.0 < b.domain[0][1])
        .count();
    assert_eq!((left_charts, right_charts), (2, 2));
}

// ---------------------------------------------------------------------------
// (b) A tangential contact terminates with `CoverIncomplete` refused on the
// tangential region, and the refused boxes are never silently dropped.
// ---------------------------------------------------------------------------

#[test]
fn tangential_contact_refuses_with_cover_incomplete() {
    // Two internally tangent spheres: the contact is the single point
    // `(0, 0, 1)`. The root around that point contains no exclusion and no
    // chart; the loop subdivides down to MIN_BOX and refuses.
    let point = [0.0, 0.0, 1.0];
    let root = box_around(point, 1.0e-2);
    let config = CoverConfig::new(1.0e-2);

    let refusal = cover_contact_curve(&TangentSpheres, point, root, config)
        .expect_err("a tangential contact must refuse the cover");
    assert_eq!(refusal.code(), "cover_incomplete");
    let CoverRefusal::CoverIncomplete { boxes } = refusal;
    assert!(
        !boxes.is_empty(),
        "the refusal must carry the MIN_BOX boxes"
    );
    assert!(
        boxes.iter().all(|b| b.is_incomplete()),
        "every refused box must be a MIN_BOX CoverIncomplete"
    );
    assert!(
        boxes.iter().all(|b| contains_point(&b.domain, point)),
        "the refusal is localized on the tangential region"
    );
    assert!(
        boxes.iter().all(|b| !is_decided(&b.terminal)),
        "an incomplete box is not silently dropped or reclassified"
    );

    // The raw cover keeps the same boxes; the typed accessor agrees with the
    // checked entry point (nothing is dropped between them).
    let raw = chart_cover(&TangentSpheres, point, root, config);
    assert_eq!(raw.counts().incomplete, boxes.len());
    assert!(!raw.is_complete());
    assert_eq!(raw.refusal(), Some(CoverRefusal::CoverIncomplete { boxes }));
}

// ---------------------------------------------------------------------------
// (c) Determinism: identical cover on repeated runs (box ids, order, count).
// ---------------------------------------------------------------------------

#[test]
fn cover_is_deterministic() {
    let cases: [(ChartCover, ChartCover); 2] = [
        (
            chart_cover(
                &TwoLines,
                [1.0, 0.0, 0.0],
                [[-1.9, 2.1], [-1.1, 0.9], [-1.0, 1.0]],
                CoverConfig::new(1.0e-2),
            ),
            chart_cover(
                &TwoLines,
                [1.0, 0.0, 0.0],
                [[-1.9, 2.1], [-1.1, 0.9], [-1.0, 1.0]],
                CoverConfig::new(1.0e-2),
            ),
        ),
        (
            chart_cover(
                &TangentSpheres,
                [0.0, 0.0, 1.0],
                box_around([0.0, 0.0, 1.0], 1.0e-2),
                CoverConfig::new(1.0e-2),
            ),
            chart_cover(
                &TangentSpheres,
                [0.0, 0.0, 1.0],
                box_around([0.0, 0.0, 1.0], 1.0e-2),
                CoverConfig::new(1.0e-2),
            ),
        ),
    ];

    for (first, second) in cases {
        // Box ids, order (the terminal vector is id-ascending), and counts.
        assert_eq!(first.terminal, second.terminal, "terminal boxes must match");
        assert_eq!(first.counts(), second.counts(), "counts must match");
        let first_ids: Vec<u64> = first.terminal.iter().map(|b| b.id).collect();
        let second_ids: Vec<u64> = second.terminal.iter().map(|b| b.id).collect();
        assert_eq!(first_ids, second_ids);
        assert!(first_ids.windows(2).all(|pair| pair[0] < pair[1]));

        // The full serialized cover is bit-identical too.
        let first_json = serde_json::to_string(&first).expect("cover serializes");
        let second_json = serde_json::to_string(&second).expect("cover serializes");
        assert_eq!(first_json, second_json);
    }
}

// ---------------------------------------------------------------------------
// Totality: the MIN_BOX floor makes every finite root terminate, even a root
// that certifies nothing.
// ---------------------------------------------------------------------------

#[test]
fn cover_terminates_on_an_unresolvable_root() {
    // A root with no contact point at all (the unit sphere and the plane
    // `z = 5` are disjoint) must terminate by exclusion alone.
    struct SphereFarPlane;

    impl ContactSystem for SphereFarPlane {
        fn residual(&self, point: [f64; 3]) -> [f64; 2] {
            [
                point[0] * point[0] + point[1] * point[1] + point[2] * point[2] - 1.0,
                point[2] - 5.0,
            ]
        }

        fn residual_interval(&self, domain: &ContactBox) -> [Interval; 2] {
            [
                interval_add(
                    interval_add(interval_add(iv(-1.0), sq(domain[0])), sq(domain[1])),
                    sq(domain[2]),
                ),
                interval_add(domain[2], iv(-5.0)),
            ]
        }

        fn jacobian(&self, domain: &ContactBox) -> ContactJacobian {
            [
                [
                    interval_scale(domain[0], 2.0),
                    interval_scale(domain[1], 2.0),
                    interval_scale(domain[2], 2.0),
                ],
                [iv(0.0), iv(0.0), iv(1.0)],
            ]
        }
    }

    let cover = chart_cover(
        &SphereFarPlane,
        [0.0, 0.0, 0.0],
        box_around([0.0, 0.0, 0.0], 1.0),
        CoverConfig::new(1.0e-3),
    );
    assert_eq!(cover.counts().included, 0);
    assert_eq!(cover.counts().incomplete, 0);
    assert_eq!(
        cover.counts().excluded,
        1,
        "the far root excludes as one box"
    );
    assert!(cover.is_complete());
}
