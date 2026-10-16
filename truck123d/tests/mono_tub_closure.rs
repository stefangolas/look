//! MONO-TUB-CLOSURE — the mono tub's section rings carry the floor chord (D5).
//!
//! The authored tub stations are half sketches mirrored across the centreline.
//! `surfaces.half_section_face` closed the mirror with a PERIODIC spline whose
//! closure curve is not among the recorded defining points, so the kernel
//! re-read the recorded section as an OPEN sheet: 42 planar arcs with
//! 33.5-57.9 mm endpoint gaps along the floor centreline (RZ-00's diagnosis;
//! `Loft_001f4e0d8657375f.json`).
//!
//! Owner decision D5 (2026-10-15) rules the tub a CLOSED SOLID with a RULED
//! FLAT FLOOR. `mono_tub._section_face` now records
//! `surfaces.section_face(x, full, periodic=False)`: an open spline through
//! the same points plus the straight closing chord that joins the last
//! recorded arc endpoint back to the first. Every section is a closed ring in
//! the recorded data, and the recorded floor is the flat chord D5 rules.
//!
//! This suite banks both fixtures and pins them in BOTH directions:
//!
//!   * `Loft_001f4e0d8657375f.json` (the OPEN sheet, kept for provenance): each
//!     section is a single spline that does NOT close -- the measured endpoint
//!     gaps are the recorded finding, not garbage;
//!   * `Loft_mono_tub_closed.json` (ACCEPTANCE, the re-dump): each section is
//!     the spline plus exactly one closing `Line` edge, so the ring closes.
//!
//! The row frontier is recorded honestly as the L4 BREAK. The closed tree's
//! leaf is still refused TYPED at `R1-leaf` -- but not because the section is
//! open: the Loft recipe family itself is `NotBuilt` (`R1-leaf: Loft (RZ-22d)`,
//! RZ-22a left it to RZ-22d). `check_leaf` (RZ-22a's checker) therefore returns
//! `Inconclusive` for a Loft recipe regardless of section closure, and the
//! first-unpassed residual does NOT advance to `R2-contact` in this packet.
//! That is the packet's L3/L4 stop; see RESULT.json.

use std::fs;
use std::path::{Path, PathBuf};

use truck123d::realize::{Backing, realize_tree};
use truck123d::{ProfileEdge, SolidSpec, TreeNode};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .canonicalize()
        .expect("the repo root resolves")
}

fn leaf_fixture(name: &str) -> SolidSpec {
    let path = repo_root()
        .join("loop")
        .join("fixtures")
        .join("realize")
        .join("leaf")
        .join("leaf")
        .join(name);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).expect("a banked leaf SolidSpec parses")
}

fn tree_fixture(name: &str) -> TreeNode {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).expect("a recorded construction tree parses")
}

/// The loft section profiles of a leaf fixture, in station order.
fn loft_sections(spec: &SolidSpec) -> &[Vec<ProfileEdge>] {
    match spec {
        SolidSpec::Loft { sections, .. } => sections,
        other => panic!("the mono tub fixture is a loft, got {other:?}"),
    }
}

/// The distance between a section's two UNMATCHED endpoints: `0.0` when the
/// recorded edges form a closed ring, the floor-chord gap when the section is
/// an open sheet. Endpoints are compared by exact bits (the closing `Line` is
/// authored from the spline's own recorded points, so the join is exact).
fn open_gap(section: &[ProfileEdge]) -> f64 {
    let mut ends: Vec<[f64; 3]> = Vec::new();
    for e in section {
        match e {
            ProfileEdge::Spline { points } => {
                if let (Some(first), Some(last)) = (points.first(), points.last()) {
                    ends.push(*first);
                    ends.push(*last);
                }
            }
            ProfileEdge::Line { a, b } => {
                ends.push(*a);
                ends.push(*b);
            }
            _ => {}
        }
    }
    let mut used = vec![false; ends.len()];
    let mut unmatched: Vec<[f64; 3]> = Vec::new();
    for i in 0..ends.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let mut paired = false;
        for j in (i + 1)..ends.len() {
            if !used[j] && ends[i] == ends[j] {
                used[j] = true;
                paired = true;
                break;
            }
        }
        if !paired {
            unmatched.push(ends[i]);
        }
    }
    match unmatched.as_slice() {
        [] => 0.0,
        [a, b] => ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt(),
        other => panic!(
            "a section has {} unmatched endpoints, not 0 or 2",
            other.len()
        ),
    }
}

#[test]
fn the_open_sheet_fixture_keeps_its_recorded_floor_gaps() {
    // Provenance: the open sheet is the recorded finding RZ-00 diagnosed. Its
    // 42 sections are single splines that do not close; the gaps run 33.5-57.9
    // mm along the floor centreline. Nothing here "heals" the fixture.
    let spec = leaf_fixture("Loft_001f4e0d8657375f.json");
    let sections = loft_sections(&spec);
    assert_eq!(sections.len(), 42, "the tub has 42 stations");
    let mut lo = f64::INFINITY;
    let mut hi: f64 = 0.0;
    for (i, section) in sections.iter().enumerate() {
        assert_eq!(section.len(), 1, "section {i} is a single open arc");
        let gap = open_gap(section);
        assert!(
            (30.0..60.0).contains(&gap),
            "open section {i} gap {gap} left the recorded 33.5-57.9 mm band"
        );
        lo = lo.min(gap);
        hi = hi.max(gap);
    }
    println!("open sheet: 42 sections, floor gaps {lo:.3}..{hi:.3} mm");
}

#[test]
fn the_closed_fixture_joins_every_section_ring_with_a_floor_chord() {
    let spec = leaf_fixture("Loft_mono_tub_closed.json");
    let sections = loft_sections(&spec);
    assert_eq!(sections.len(), 42, "the tub has 42 stations");
    for (i, section) in sections.iter().enumerate() {
        assert!(
            section.len() >= 2,
            "closed section {i} has {} edge(s)",
            section.len()
        );
        let lines: Vec<&ProfileEdge> = section
            .iter()
            .filter(|e| matches!(e, ProfileEdge::Line { .. }))
            .collect();
        assert_eq!(
            lines.len(),
            1,
            "closed section {i} carries exactly one floor chord"
        );
        let gap = open_gap(section);
        assert_eq!(
            gap, 0.0,
            "closed section {i} still has a {gap} mm open endpoint gap"
        );
    }
}

#[test]
fn the_closed_tree_records_the_unchanged_r1_leaf_frontier() {
    // L4 of the packet: the closed fixture is meant to advance the mono row
    // past leaf construction to `R2-contact`. It does NOT, and the reason is
    // not an open section: the Loft recipe family is `NotBuilt` (RZ-22d), so
    // `build_leaf` refuses before any section is inspected. The closure is a
    // real fix (it is what RZ-22d will consume) but the row frontier is
    // pinned by the missing family, recorded in both directions.
    for name in ["mono_skin.json", "mono_skin_closed.json"] {
        let tree = tree_fixture(name);
        let refusal = match realize_tree(&tree) {
            Ok(_) => panic!("{name}: the Loft leaf is NotBuilt, the row must refuse"),
            Err(refusal) => refusal,
        };
        assert_eq!(refusal.stage().id(), "R1-leaf", "{name}");
        assert_eq!(refusal.backing(), Backing::NotBuilt, "{name}");
        let residual = refusal.evidence().residual.clone().unwrap_or_default();
        assert!(
            residual.contains("Loft") && residual.contains("RZ-22d"),
            "{name}: the R1 refusal must name the missing Loft family, got {residual:?}"
        );
    }
}
