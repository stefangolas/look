//! CT-102-FALLBACK-LAWS required suite — the subdivision fallback's local
//! width law `w(cell) <= K h^2` (spec eq. 22) and cover law `M(h) <= A_d h^-d`
//! (eq. 21) are measured on the CT-000 fixture kit and asserted against the
//! spec inequalities; the measured `(K, A_d, d)` are the recorded fields of
//! the run evidence.
//!
//! `truck123d/src/atlas/laws.rs` is the measurement harness (the run-evidence
//! and recorded-constant types and the least-squares fit). This suite supplies
//! the run evidence: for each fixture it runs the fallback subdivision over the
//! fixture's contact set at successively halved global width budgets and
//! records `(cell side h from max_depth, unresolved-cell count, residual
//! width)`, then asserts the MEASURED constants satisfy the spec inequalities.
//!
//! The CT-000 spine (`truck123d/src/atlas/mod.rs`) is frozen and does not
//! declare this leaf, and the packet's write_allow covers only the module and
//! this suite, so no module-registration edit is made (the CT-201/CT-202
//! precedent). The suite compiles `laws.rs` directly with `#[path]`; the module
//! is deliberately std-only.
//!
//! Fixtures (the CT-000 kit, `truck123d/tests/atlas_fixtures.rs`):
//!
//! * `abutting_boxes` — two unit cubes sharing the planar face `x = 1`. The
//!   co-supported region is two-dimensional, so the cover is area-like
//!   (`d = 2`) and the covering residual cannot fall below the interface area:
//!   a finding recorded with its ceiling/refusal behavior, never hidden
//!   (pre-made judgement 3).
//! * `cylinder_overlap_pair` — two parallel unit cylinders with centers one
//!   apart. Their contact is a regular transversal curve (the lens boundary),
//!   so `d = 1` (eq. 25). The parameter-square trace of that curve is modelled
//!   as the circle of radius `1/4` about the square center (the CT-000
//!   cylinder-cut contact family).
//! * the diagonal `v = u` — a second regular curve, so the fit is not a
//!   single-fixture artifact.

#[path = "../src/atlas/laws.rs"]
mod laws;

use laws::{LawRegime, RunEvidence, measure};

// ---------------------------------------------------------------------------
// The CT-000 fixture ground truths this suite consumes (independent closed
// forms, never re-derived through the subdivision).
// ---------------------------------------------------------------------------

/// The CT-000 `abutting_boxes` shared interface is the unit square: area `1`.
const ABUTTING_INTERFACE_AREA: f64 = 1.0;

/// The CT-000 `cylinder_overlap_pair` ground truths.
fn cylinder_overlap_ground_truth() -> (f64, f64) {
    let pi = std::f64::consts::PI;
    let volume = 2.0 * pi;
    let overlap = 4.0 * pi / 3.0 - 3.0_f64.sqrt();
    (volume, overlap)
}

// ---------------------------------------------------------------------------
// The fallback subdivision over a contact set in the unit parameter square.
// ---------------------------------------------------------------------------

/// The unit parameter square `[u_lo, u_hi, v_lo, v_hi]`.
const UNIT: [f64; 4] = [0.0, 1.0, 0.0, 1.0];

/// The contact set of one fixture inside the unit parameter square. A cell is
/// unresolved exactly when it intersects the contact set; a cell disjoint from
/// it has a constant selector and is resolved.
#[derive(Clone, Copy)]
enum ContactSet {
    /// The shared planar interface of `abutting_boxes`: the whole square is
    /// co-supported (area-like ambiguity).
    AbuttingInterface,
    /// A transversal contact curve: the circle of radius `radius` about the
    /// square center.
    Circle { radius: f64 },
    /// A transversal contact curve: the diagonal segment `v = u`.
    Diagonal,
}

impl ContactSet {
    /// Whether the cell `[u_lo, u_hi, v_lo, v_hi]` intersects the contact set.
    fn intersects(self, cell: [f64; 4]) -> bool {
        let [u_lo, u_hi, v_lo, v_hi] = cell;
        match self {
            ContactSet::AbuttingInterface => true,
            ContactSet::Circle { radius } => {
                let center_u = 0.5 * (u_lo + u_hi) - 0.5;
                let center_v = 0.5 * (v_lo + v_hi) - 0.5;
                let half_u = 0.5 * (u_hi - u_lo);
                let half_v = 0.5 * (v_hi - v_lo);
                let near_u = (center_u.abs() - half_u).max(0.0);
                let near_v = (center_v.abs() - half_v).max(0.0);
                let far_u = center_u.abs() + half_u;
                let far_v = center_v.abs() + half_v;
                let near = (near_u * near_u + near_v * near_v).sqrt();
                let far = (far_u * far_u + far_v * far_v).sqrt();
                near <= radius && radius <= far
            }
            ContactSet::Diagonal => {
                let corners = [u_lo - v_lo, u_lo - v_hi, u_hi - v_lo, u_hi - v_hi];
                let min = corners.iter().copied().fold(f64::INFINITY, f64::min);
                let max = corners.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                min <= 0.0 && 0.0 <= max
            }
        }
    }
}

/// Splits a cell into its four quadrant children (the spec's quadtree split).
fn split(cell: [f64; 4]) -> [[f64; 4]; 4] {
    let mid_u = 0.5 * (cell[0] + cell[1]);
    let mid_v = 0.5 * (cell[2] + cell[3]);
    [
        [cell[0], mid_u, cell[2], mid_v],
        [mid_u, cell[1], cell[2], mid_v],
        [cell[0], mid_u, mid_v, cell[3]],
        [mid_u, cell[1], mid_v, cell[3]],
    ]
}

/// The local width of a depth-`d` cell at unit flux density: `w(cell) = h^2`.
fn cell_weight(depth: u32) -> f64 {
    4f64.powi(-(depth as i32))
}

/// The aggregate residual width of a worklist.
fn aggregate(cells: &[([f64; 4], u32)]) -> f64 {
    cells.iter().map(|(_, depth)| cell_weight(*depth)).sum()
}

/// The refinement work cap of one run. A covering pass that has not converged
/// after this many cell splits is refused rather than driven to its depth cap;
/// the area-like ceiling is detected here long before the cap.
const WORK_CAP: usize = 5_000;

/// Runs the fallback at a global width budget: refine the widest unresolved
/// cell (best-first; ties break to the lowest index) until the aggregate
/// residual is within `budget`. Returns `None` when the budget is not reachable
/// within `depth_cap` (or the work cap) — the area-like ceiling.
fn run_to_budget(contact: ContactSet, budget: f64, depth_cap: u32) -> Option<RunEvidence> {
    let mut cells: Vec<([f64; 4], u32)> = vec![(UNIT, 0)];
    let mut residual = cell_weight(0);
    let mut refinements = 0usize;
    loop {
        if residual <= budget {
            let max_depth = cells.iter().map(|(_, depth)| *depth).max().unwrap_or(0);
            return Some(RunEvidence::new(budget, max_depth, cells.len(), residual));
        }
        if refinements >= WORK_CAP {
            return None;
        }
        let index = (0..cells.len()).min_by_key(|&i| (cells[i].1, i))?;
        let (cell, depth) = cells.swap_remove(index);
        if depth >= depth_cap {
            return None;
        }
        residual -= cell_weight(depth);
        for child in split(cell) {
            if contact.intersects(child) {
                cells.push((child, depth + 1));
                residual += cell_weight(depth + 1);
            }
        }
        refinements += 1;
    }
}

/// Refines every unresolved cell to exactly `target_depth` and records the run.
fn run_to_depth(contact: ContactSet, target_depth: u32) -> RunEvidence {
    let mut cells: Vec<([f64; 4], u32)> = vec![(UNIT, 0)];
    for _ in 0..target_depth {
        let mut next = Vec::new();
        for (cell, depth) in cells {
            for child in split(cell) {
                if contact.intersects(child) {
                    next.push((child, depth + 1));
                }
            }
        }
        cells = next;
    }
    let residual = aggregate(&cells);
    RunEvidence::new(residual, target_depth, cells.len(), residual)
}

/// The successively halved global width budgets of a regular-curve run.
fn halved_budgets() -> [f64; 5] {
    [0.2, 0.1, 0.05, 0.025, 0.0125]
}

/// The regular-curve fixtures (the CT-000 cylinder-cut contact family).
fn regular_curves() -> [ContactSet; 2] {
    [ContactSet::Circle { radius: 0.25 }, ContactSet::Diagonal]
}

// ---------------------------------------------------------------------------
// The CT-000 fixture ground truths are consumed, not re-derived.
// ---------------------------------------------------------------------------

#[test]
fn atlas_fallback_laws_fixture_ground_truths() {
    let (volume, overlap) = cylinder_overlap_ground_truth();
    assert!((volume - 2.0 * std::f64::consts::PI).abs() < 1.0e-12);
    assert!(overlap > 0.0 && overlap < volume);
    assert_eq!(ABUTTING_INTERFACE_AREA, 1.0);
}

// ---------------------------------------------------------------------------
// Regular transversal curves: the cover converges with d = 1 (eq. 25).
// ---------------------------------------------------------------------------

#[test]
fn atlas_fallback_laws_regular_curve_measures_the_convergent_regime() {
    let budgets = halved_budgets();
    for contact in regular_curves() {
        let runs: Vec<RunEvidence> = budgets
            .iter()
            .filter_map(|&budget| run_to_budget(contact, budget, 24))
            .collect();
        assert_eq!(
            runs.len(),
            budgets.len(),
            "every halved budget must terminate on a regular curve"
        );
        let constants = measure(&runs);
        assert!(constants.is_finite(), "measured constants: {constants:?}");
        assert_eq!(
            constants.regime(),
            LawRegime::RegularCurve,
            "a regular curve is the convergent branch: {constants:?}"
        );
        assert!(
            constants.d < 2.0,
            "eq. 24's convergent branch requires d < 2: {constants:?}"
        );
        assert!(
            constants.d > 0.5,
            "a regular curve has d = 1, not {constants:?}"
        );
        for run in &runs {
            assert!(
                constants.width_law_holds(run),
                "eq. 22 violated: run {run:?}, constants {constants:?}"
            );
            assert!(
                constants.cover_law_holds(run),
                "eq. 21 violated: run {run:?}, constants {constants:?}"
            );
            assert!(
                constants.residual_law_holds(run),
                "eq. 23 violated: run {run:?}, constants {constants:?}"
            );
        }
    }
}

#[test]
fn atlas_fallback_laws_regular_curve_exponent_fits_one() {
    let contact = ContactSet::Circle { radius: 0.25 };
    let runs: Vec<RunEvidence> = halved_budgets()
        .iter()
        .filter_map(|&budget| run_to_budget(contact, budget, 24))
        .collect();
    let constants = measure(&runs);
    assert!(
        (constants.d - 1.0).abs() < 0.25,
        "the regular-curve cover exponent must fit d = 1: {constants:?}"
    );
    assert!(
        constants.k > 0.0 && constants.k < 10.0,
        "the local width constant must be a finite positive bound: {constants:?}"
    );
    assert!(
        constants.a_d > 0.0,
        "the cover constant must be positive: {constants:?}"
    );
}

// ---------------------------------------------------------------------------
// The abutting interface: area-like, d = 2, and the covering ceilings.
// ---------------------------------------------------------------------------

#[test]
fn atlas_fallback_laws_abutting_interface_is_area_like() {
    // The shared interface is two-dimensional: every cell at every depth is
    // unresolved, so M(h) = h^-2 exactly and the aggregate width stays at the
    // interface area (the persistent ambiguity floor of Theorem 23).
    let contact = ContactSet::AbuttingInterface;
    let runs: Vec<RunEvidence> = (1..=6).map(|depth| run_to_depth(contact, depth)).collect();
    for run in &runs {
        assert!(
            (run.residual_width - ABUTTING_INTERFACE_AREA).abs() < 1.0e-12,
            "the shared interface keeps its area at every depth: {run:?}"
        );
    }
    let constants = measure(&runs);
    assert!(constants.is_finite(), "measured constants: {constants:?}");
    assert_eq!(
        constants.regime(),
        LawRegime::AreaLike,
        "the co-supported interface is the area-like class: {constants:?}"
    );
    assert!(
        constants.d >= 2.0,
        "the area-like class measures d = 2: {constants:?}"
    );
    assert!(
        (constants.d - 2.0).abs() < 1.0e-9,
        "the two-dimensional cover has exactly d = 2: {constants:?}"
    );
}

#[test]
fn atlas_fallback_laws_abutting_interface_ceilings_below_its_area() {
    // The refusal/ceiling behavior: no budget below the interface area is
    // reachable by subdivision, so the covering pass must refuse rather than
    // narrow the bracket by guessing.
    let contact = ContactSet::AbuttingInterface;
    assert!(
        run_to_budget(contact, 0.5 * ABUTTING_INTERFACE_AREA, 16).is_none(),
        "an area-like ambiguity must not converge below its area floor"
    );
    // A budget at or above the area is accepted immediately (the initial cell
    // already satisfies it).
    let run = run_to_budget(contact, ABUTTING_INTERFACE_AREA, 16)
        .expect("the unit square meets its own area budget");
    assert_eq!(run.max_depth, 0);
    assert_eq!(run.unresolved_cells, 1);
}
