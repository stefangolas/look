//! CT-102-FALLBACK-LAWS — the subdivision fallback's width and cover laws
//! (`docs/CONTACT_ATLAS_SPEC.md` equations (21)-(24); obligations P14/P15).
//!
//! The Contact Atlas fallback covers unresolved geometry with cells of side
//! `h`. Two certified structural laws bound it:
//!
//! * the local width law `w(cell) <= K h^2` (eq. 22, P14);
//! * the cover law `M(h) <= A_d h^-d` (eq. 21, P15),
//!
//! which combine into the subdivision residual bound `W(h) <= K A_d h^(2-d)`
//! (eq. 23). For a regular transversal contact curve `d = 1` and the covering
//! work is `O(1/tau)` (eq. 25); for an isolated event `d = 0` (eq. 20); for an
//! area-like ambiguity `d = 2` and the covering strategy cannot converge
//! (Theorem 23). A measured `d >= 2` is a finding to record — the abutting
//! co-supported interface class — never a failure to hide.
//!
//! This module is the measurement harness, not the solver. It consumes the
//! certificate phase stats a subdivision run produces — the cell side `h` (from
//! the maximum subdivision depth), the unresolved-cell count `M`, and the
//! residual width `W` — and fits the recorded constants `(K, A_d, d)`. It
//! computes no geometry and changes no certification behavior.

/// One measured run of the subdivision fallback.
///
/// The cell side is `h = 2^-max_depth` on the unit parameter square, so
/// successive depths halve the side (equivalently halve the achievable width
/// budget on a regular curve, where `W = O(h)`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RunEvidence {
    /// The global width budget the run was asked to reach.
    pub budget: f64,
    /// The maximum subdivision depth of a surviving unresolved cell.
    pub max_depth: u32,
    /// The number of unresolved cells carrying the bracket at termination.
    pub unresolved_cells: usize,
    /// The residual (global bracket) width at termination.
    pub residual_width: f64,
}

impl RunEvidence {
    /// Records one measured run.
    pub const fn new(
        budget: f64,
        max_depth: u32,
        unresolved_cells: usize,
        residual_width: f64,
    ) -> Self {
        RunEvidence {
            budget,
            max_depth,
            unresolved_cells,
            residual_width,
        }
    }

    /// The cell side `h = 2^-max_depth` on the unit parameter square.
    pub fn cell_side(&self) -> f64 {
        2f64.powi(-(self.max_depth as i32))
    }

    /// The mean per-cell residual `W / M` (at least one cell), the `w(cell)`
    /// the aggregate run evidence certifies.
    pub fn cell_width(&self) -> f64 {
        let cells = self.unresolved_cells.max(1) as f64;
        self.residual_width / cells
    }
}

/// The regular-curve regime boundary: eq. (24)'s convergent branch is `d < 2`.
pub const REGULAR_CURVE_D_MAX: f64 = 2.0;

/// The measured constants of one fixture's fallback regime.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LawConstants {
    /// The local width constant: the supremum of `w(cell)/h^2` (eq. 22, P14).
    pub k: f64,
    /// The cover constant: the supremum of `M(h) h^d` (eq. 21, P15).
    pub a_d: f64,
    /// The fitted cover exponent (eq. 21, P15).
    pub d: f64,
}

/// The geometric class the measured cover exponent places the fixture in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LawRegime {
    /// `d < 2`: the covering residual converges as `h -> 0`.
    RegularCurve,
    /// `d >= 2`: area-like ambiguity; the covering residual cannot converge
    /// below the persistent ambiguity floor (Theorem 23).
    AreaLike,
}

impl LawConstants {
    /// The geometric class of the measured exponent.
    pub fn regime(&self) -> LawRegime {
        if self.d < REGULAR_CURVE_D_MAX {
            LawRegime::RegularCurve
        } else {
            LawRegime::AreaLike
        }
    }

    /// Whether the recorded constants are finite and non-negative.
    pub fn is_finite(&self) -> bool {
        self.k.is_finite()
            && self.a_d.is_finite()
            && self.d.is_finite()
            && self.k >= 0.0
            && self.a_d >= 0.0
            && self.d >= 0.0
    }

    /// `w(cell) <= K h^2` (eq. 22) on one run.
    pub fn width_law_holds(&self, run: &RunEvidence) -> bool {
        run.cell_width() <= self.k * run.cell_side().powi(2) * (1.0 + 1.0e-9)
    }

    /// `M(h) <= A_d h^-d` (eq. 21) on one run.
    pub fn cover_law_holds(&self, run: &RunEvidence) -> bool {
        let cells = run.unresolved_cells.max(1) as f64;
        cells <= self.a_d * run.cell_side().powf(-self.d) * (1.0 + 1.0e-9)
    }

    /// `W(h) <= K A_d h^(2-d)` (eq. 23) on one run.
    pub fn residual_law_holds(&self, run: &RunEvidence) -> bool {
        run.residual_width
            <= self.k * self.a_d * run.cell_side().powf(2.0 - self.d) * (1.0 + 1.0e-9)
    }
}

/// Fits the cover exponent `d = -slope` of `ln M` against `ln h` by ordinary
/// least squares. Returns `0.0` when fewer than two distinct sides carry
/// positive counts (the isolated-event/no-information case).
pub fn fit_cover_exponent(runs: &[RunEvidence]) -> f64 {
    let points: Vec<(f64, f64)> = runs
        .iter()
        .filter(|run| run.unresolved_cells > 0 && run.cell_side() > 0.0)
        .map(|run| (run.cell_side().ln(), (run.unresolved_cells as f64).ln()))
        .collect();
    if points.len() < 2 {
        return 0.0;
    }
    let count = points.len() as f64;
    let mean_x = points.iter().map(|point| point.0).sum::<f64>() / count;
    let mean_y = points.iter().map(|point| point.1).sum::<f64>() / count;
    let mut sxx = 0.0;
    let mut sxy = 0.0;
    for (x, y) in &points {
        sxx += (x - mean_x) * (x - mean_x);
        sxy += (x - mean_x) * (y - mean_y);
    }
    if sxx <= 0.0 {
        return 0.0;
    }
    -(sxy / sxx)
}

/// Measures the recorded constants `(K, A_d, d)` from a run series.
///
/// `K` is the supremum of `w(cell)/h^2` over the runs, `d` is the fitted decay
/// exponent of the unresolved count, and `A_d` is the supremum of `M(h) h^d`
/// at the fitted `d`. An empty series measures the all-zero constants.
pub fn measure(runs: &[RunEvidence]) -> LawConstants {
    if runs.is_empty() {
        return LawConstants {
            k: 0.0,
            a_d: 0.0,
            d: 0.0,
        };
    }
    let d = fit_cover_exponent(runs);
    let k = runs
        .iter()
        .map(|run| run.cell_width() / run.cell_side().powi(2))
        .fold(0.0f64, f64::max);
    let a_d = runs
        .iter()
        .map(|run| (run.unresolved_cells.max(1) as f64) * run.cell_side().powf(d))
        .fold(0.0f64, f64::max);
    LawConstants { k, a_d, d }
}
