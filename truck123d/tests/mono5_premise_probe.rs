//! MONO-5-PREMISE-PROBE required suite — does the landed MEM-1 containment
//! oracle (`membership::classify_point`) certify a SINGLE-point containment
//! query on the spline-loft carrier class that refuses `uncertified_containment`
//! at the per-cell admission consult?
//!
//! This is a MEASUREMENT. The corpus rows (`f1/monocoque`, `f1/engine_cover`)
//! refuse before the membership phase and their recorded row JSON is produced
//! by the corpus tree at runtime (not loadable from Rust), so the probe uses a
//! same-class synthetic fixture: a genuinely curved spline-loft solid pair
//! (the `spline_loft*spline_loft` carrier class). Three configurations are
//! built:
//!
//! * `all-enclosure` — the tool B strictly encloses the base A, so B genuinely
//!   consumes A's arg-extremes (the 2G landing note's monocoque hard case);
//! * `partial-overlap` — A and B partially overlap across a shared boundary;
//! * `disjoint` — A and B are separated (the trivial control).
//!
//! For every configuration the query is the solver's own containment consult:
//! `classify_point(point, [0.37, 0.61, 0.70], tool_rows, 0x0000_4D4F_4E4F_3601)`
//! — the exact direction and seed the landed boolean flux/indicator consult
//! uses (`BooleanVolumeOptions::classify_seed`). Query points are sampled in
//! four regions: deep tool interior, deep base interior, deep exterior, and
//! near the tool boundary (the shared boundary the oracle must resolve). The
//! full distribution is recorded — certified `Inside` / certified `Outside` /
//! typed indeterminate with the refusal code — never compressed to pass/fail.
//!
//! Premise verdict rule (PACKET.md judgement 3): "the oracle certifies
//! single-point on this class" is claimable ONLY if the deep-interior /
//! deep-exterior cells certify at better than the recorded per-cell consult's
//! behaviour (which refuses `uncertified_containment` on every sampled cell).
//! The suite records the distribution; the verdict is written to RESULT.json.
//! No oracle arm is modified and no production code changes; `classify_point`,
//! `classify_ray`, `MAX_DEPTH` and `RETRY_BOUND` are read-only for this packet.
//!
//! `bd_bridge` is a private module of the `truck123d` library and `lib.rs` is
//! outside this packet's `write_allow`, so the suite compiles the crate's
//! module tree directly with `#[path]` (the LP-ADM-1A / 2G precedent).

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

use bd_bridge::ProfileEdge;
use bd_bridge::membership::{
    MembershipCertificate, MembershipRefusal, MembershipVerdict, classify_point,
};
use python::binding::VolumeRow;

/// The recorded consult's direction (the landed boolean consult's constant).
const CONSULT_DIRECTION: [f64; 3] = [0.37, 0.61, 0.70];
/// The recorded consult's seed (`BooleanVolumeOptions::classify_seed`).
const CONSULT_SEED: u64 = 0x0000_4D4F_4E4F_3601;
/// The true half-extent of the bulging lens section, in section units. The
/// recorded spline samples are interpolation nodes of the clamped cubic, so the
/// outward sample at `0.5 + 0.15` is ON the reconstructed section curve; the
/// section spans `[-0.15, 1.15]` in normalized coordinates, i.e. a half-extent
/// of `0.65` about the section centre.
const LENS_HALF_EXTENT: f64 = 0.65;

// ---------------------------------------------------------------------------
// The synthetic same-class fixture: a genuinely curved two-station lens loft.
// ---------------------------------------------------------------------------

/// One closed section loop of four quadratic spline edges bulging outward from
/// a `scale`-sized square centred on `(cx, cy)` in the plane `z`. A genuinely
/// curved spline carrier (the `spline_loft` section vocabulary).
fn lens_section(z: f64, scale: f64, cx: f64, cy: f64) -> Vec<ProfileEdge> {
    let corners = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let center = [0.5, 0.5];
    let point = |q: [f64; 2]| {
        [
            cx + scale * (q[0] - center[0]),
            cy + scale * (q[1] - center[1]),
            z,
        ]
    };
    (0..4)
        .map(|i| {
            let a = corners[i];
            let b = corners[(i + 1) % 4];
            let mid = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
            let dx = mid[0] - center[0];
            let dy = mid[1] - center[1];
            let len = (dx * dx + dy * dy).sqrt();
            let outward = [mid[0] + 0.15 * dx / len, mid[1] + 0.15 * dy / len];
            ProfileEdge::Spline {
                points: vec![point(a), point(outward), point(b)],
                net: None,
            }
        })
        .collect()
}

/// The closed oriented patch 2-cycle of one two-station lens loft: the landed
/// side rows plus the materialized planar fan caps (exactly the extraction the
/// boolean adapter consumes for `SolidSpec::Loft`).
fn loft_solid(z0: f64, z1: f64, scale: f64, cx: f64, cy: f64) -> Vec<VolumeRow> {
    let sections = vec![
        lens_section(z0, scale, cx, cy),
        lens_section(z1, scale, cx, cy),
    ];
    let boundary = bd_bridge::spline_loft_boundary_rows(&sections).expect("the lens loft extracts");
    let mut rows = boundary.rows;
    let caps = boundary.caps.expect("the planar lens caps materialize");
    rows.extend(caps.rows);
    rows
}

/// One probe configuration: the base A, the tool B, and B's known geometry
/// (used only to place the query points in the four regions).
struct Config {
    name: &'static str,
    base: Vec<VolumeRow>,
    tool: Vec<VolumeRow>,
    /// The centre of B's section in the query plane.
    tool_center: [f64; 3],
    /// B's true half-extent along `x` at its section centre.
    tool_half_x: f64,
    /// B's loft span `(z0, z1)`.
    tool_z: (f64, f64),
}

/// The three configurations. The base A is the same unit lens loft in every
/// configuration; only the tool B moves.
fn configs() -> Vec<Config> {
    let base = loft_solid(0.0, 2.0, 1.0, 0.0, 0.0);
    vec![
        // B strictly encloses A: B's control extremes contain A's on every
        // axis, so B genuinely consumes A's arg-extremes (the hard case).
        Config {
            name: "all-enclosure",
            base: base.clone(),
            tool: loft_solid(-1.0, 3.0, 3.0, 1.0, 0.0),
            tool_center: [1.0, 0.0, 1.0],
            tool_half_x: LENS_HALF_EXTENT * 3.0,
            tool_z: (-1.0, 3.0),
        },
        // A and B share a partial boundary around x in [0.225, 0.575].
        Config {
            name: "partial-overlap",
            base: base.clone(),
            tool: loft_solid(0.0, 2.0, 1.0, 0.8, 0.0),
            tool_center: [0.8, 0.0, 1.0],
            tool_half_x: LENS_HALF_EXTENT,
            tool_z: (0.0, 2.0),
        },
        // A and B are separated.
        Config {
            name: "disjoint",
            base,
            tool: loft_solid(0.0, 2.0, 1.0, 5.0, 0.0),
            tool_center: [5.0, 0.0, 1.0],
            tool_half_x: LENS_HALF_EXTENT,
            tool_z: (0.0, 2.0),
        },
    ]
}

/// The query points of one configuration, tagged by region. `deep-base-interior`
/// is A's section centre `(0, 0, 1)`; the tool regions are derived from B's
/// recorded geometry. Near-boundary points straddle B's caps and side wall by
/// `1e-3`, plus the exact side point.
fn region_points(config: &Config) -> Vec<(&'static str, [f64; 3])> {
    let [cx, cy, midz] = config.tool_center;
    let (z0, z1) = config.tool_z;
    let mid = 0.5 * (z0 + z1);
    let half = config.tool_half_x;
    let eps = 1.0e-3;
    vec![
        ("deep-tool-interior", [cx, cy, midz]),
        ("deep-base-interior", [0.0, 0.0, 1.0]),
        ("deep-exterior", [cx, cy, z1 + 20.0]),
        ("deep-exterior", [cx + 30.0, cy, midz]),
        ("near-boundary", [cx, cy, z0 + eps]),
        ("near-boundary", [cx, cy, z0 - eps]),
        ("near-boundary", [cx, cy, z1 - eps]),
        ("near-boundary", [cx, cy, z1 + eps]),
        ("near-boundary", [cx + half - eps, cy, mid]),
        ("near-boundary", [cx + half + eps, cy, mid]),
        ("near-boundary", [cx + half, cy, mid]),
    ]
}

// ---------------------------------------------------------------------------
// The distribution accumulator.
// ---------------------------------------------------------------------------

/// The tallied verdicts of one `(configuration, region)` cell.
#[derive(Clone, Default)]
struct Cell {
    inside: usize,
    outside: usize,
    indeterminate: usize,
    refusals: Vec<&'static str>,
}

impl Cell {
    fn record(&mut self, certificate: &MembershipCertificate) {
        match certificate.verdict {
            MembershipVerdict::Inside => self.inside += 1,
            MembershipVerdict::Outside => self.outside += 1,
            MembershipVerdict::Indeterminate => {
                self.indeterminate += 1;
                self.refusals
                    .push(refusal_code(certificate.refusal.expect("a typed refusal")));
            }
        }
    }

    fn refusals_display(&self) -> String {
        if self.refusals.is_empty() {
            "-".to_string()
        } else {
            self.refusals.join("+")
        }
    }
}

fn refusal_code(refusal: MembershipRefusal) -> &'static str {
    match refusal {
        MembershipRefusal::MembershipIndeterminate => "membership_indeterminate",
        MembershipRefusal::MalformedPatch => "malformed_patch",
        MembershipRefusal::RationalWeights => "rational_weights",
    }
}

fn verdict_name(verdict: MembershipVerdict) -> &'static str {
    match verdict {
        MembershipVerdict::Inside => "inside",
        MembershipVerdict::Outside => "outside",
        MembershipVerdict::Indeterminate => "indeterminate",
    }
}

fn region_names() -> [&'static str; 4] {
    [
        "deep-tool-interior",
        "deep-base-interior",
        "deep-exterior",
        "near-boundary",
    ]
}

// ---------------------------------------------------------------------------
// The measurement.
// ---------------------------------------------------------------------------

#[test]
fn mono5_single_point_distribution_is_recorded() {
    let mut report = String::new();
    report.push_str(
        "MONO-5-PREMISE-PROBE: classify_point(point, [0.37,0.61,0.70], tool_rows, \
         0x4D4F4E4F3601)\n",
    );
    report.push_str(&format!(
        "{:<16} {:<20} {:>6} {:>7} {:>5}  {}\n",
        "config", "region", "inside", "outside", "indet", "refusals"
    ));

    let mut grand_inside = 0usize;
    let mut grand_outside = 0usize;
    let mut grand_indeterminate = 0usize;
    let mut detail = String::new();

    for config in configs() {
        assert!(
            !config.base.is_empty(),
            "{}: the base fixture must carry boundary rows",
            config.name
        );
        assert!(
            !config.tool.is_empty(),
            "{}: the tool fixture must carry boundary rows",
            config.name
        );
        let points = region_points(&config);
        let mut cells: Vec<(&'static str, Cell)> = region_names()
            .iter()
            .map(|name| (*name, Cell::default()))
            .collect();
        detail.push_str(&format!("config {}\n", config.name));
        for (region, point) in points {
            let certificate = classify_point(point, CONSULT_DIRECTION, &config.tool, CONSULT_SEED);
            detail.push_str(&format!(
                "  {:<20} [{:>8.4},{:>7.4},{:>7.4}]  {:<14} {}\n",
                region,
                point[0],
                point[1],
                point[2],
                verdict_name(certificate.verdict),
                certificate.refusal.map(refusal_code).unwrap_or("-")
            ));
            let Some(cell) = cells.iter_mut().find(|(name, _)| *name == region) else {
                panic!("unknown region {region}");
            };
            cell.1.record(&certificate);
        }
        for (region, cell) in &cells {
            grand_inside += cell.inside;
            grand_outside += cell.outside;
            grand_indeterminate += cell.indeterminate;
            report.push_str(&format!(
                "{:<16} {:<20} {:>6} {:>7} {:>5}  {}\n",
                config.name,
                region,
                cell.inside,
                cell.outside,
                cell.indeterminate,
                cell.refusals_display()
            ));
        }
    }

    report.push_str(&format!(
        "{:<16} {:<20} {:>6} {:>7} {:>5}\n",
        "TOTAL", "", grand_inside, grand_outside, grand_indeterminate
    ));
    print!("{report}\n{detail}");

    let expected: usize = configs().iter().map(|c| region_points(c).len()).sum();
    assert_eq!(
        grand_inside + grand_outside + grand_indeterminate,
        expected,
        "every query point must return exactly one verdict"
    );
}

// ---------------------------------------------------------------------------
// The oracle is deterministic on the fixture (a measurement precondition).
// ---------------------------------------------------------------------------

#[test]
fn mono5_probe_is_deterministic() {
    for config in configs() {
        for (region, point) in region_points(&config) {
            let first = classify_point(point, CONSULT_DIRECTION, &config.tool, CONSULT_SEED);
            let second = classify_point(point, CONSULT_DIRECTION, &config.tool, CONSULT_SEED);
            assert_eq!(
                first, second,
                "{} / {region} at {point:?} must classify deterministically",
                config.name
            );
        }
    }
}

// ---------------------------------------------------------------------------
// The fixture itself is well-formed (the measurement precondition).
// ---------------------------------------------------------------------------

#[test]
fn mono5_fixture_builds() {
    for config in configs() {
        assert!(
            !config.base.is_empty(),
            "{}: the base carries boundary rows",
            config.name
        );
        assert!(
            !config.tool.is_empty(),
            "{}: the tool carries boundary rows",
            config.name
        );
        for row in config.base.iter().chain(config.tool.iter()) {
            let rows = row.numerator.len();
            let cols = row.numerator.first().map_or(0, Vec::len);
            assert!(
                rows >= 2 && cols >= 2,
                "{}: every patch carries a >= 2 x 2 control grid",
                config.name
            );
            assert_eq!(row.weights.len(), rows, "{}: weight rows", config.name);
            assert!(
                row.weights.iter().all(|weights| weights.len() == cols),
                "{}: weight columns",
                config.name
            );
            assert!(
                row.weights.iter().flatten().all(|weight| *weight == 1.0),
                "{}: the spline-loft carrier is non-rational (unit weights)",
                config.name
            );
        }
    }
}
