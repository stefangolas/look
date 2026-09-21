//! CT-400-TRANSVERSALITY-MARGIN — the certified rank margin for pair
//! admission.
//!
//! Build-spec Wave 4 (`docs/CONTACT_ATLAS_SPEC.md` §11 selector uncertainty,
//! §6 certified pair search; theory gap `docs/THEORY_GAPS_ADMISSION_CONTACT.md`
//! Problem 1.2(c)). Admission currently switches on the scalar `Iσ` gate; this
//! module supplies the replacement device: a certified lower bound
//! `σ_min_lo > 0` on the smallest nonzero singular value of the contact
//! system's Jacobian `DG = [P_u P_v -Q_s -Q_t]`, evaluated as an interval over
//! the pair's common parameter box. When the enclosure cannot certify the
//! margin the honest answer is [`RankMargin::RankUncertified`] — never a
//! floating-point SVD, never a "probably positive" heuristic. A proven zero
//! rank is the `Iσ = 0` case the CT-300 co-support oracle already owns (planar
//! coincidence); this device only CERTIFIES strict transversality.
//!
//! The certificate is via the normal equations, not an interval SVD
//! (pre-made judgement 1). The nonzero singular values of `J` squared are the
//! eigenvalues of the symmetric PSD Gram matrix (`JᵀJ`, equivalently `J Jᵀ`),
//! and the smallest eigenvalue of such a matrix is bounded below by the
//! Gershgorin minimum `min_i (N_ii − Σ_{j≠i} |N_ij|)`. This module evaluates
//! that bound in outward-rounded interval arithmetic over the box. The `3 x 4`
//! contact Jacobian has `cols > rows`, so the Gram matrix used is the `3 x 3`
//! `J Jᵀ`; its smallest eigenvalue is `σ_3²`, exactly the rank margin of spec
//! §7 (the smallest nonzero singular value). A bound `<= 0` is
//! [`RankMargin::RankUncertified`], which maps to the landed refusal
//! [`AtlasRefusal::TransversalityUncertified`].
//!
//! The module is inert with respect to the scheduler: admission consumption is
//! CT-210/CT-310 integration, and this packet ships only the device and its
//! certificate record. The bound enters the record so the audit can re-derive
//! it. Only the landed CT-000 contracts are named, so the required suite
//! compiles this leaf directly with `#[path]` (the CT-202 precedent).

use crate::atlas::contract::{TraceSpanResidual, next_down, next_up};
use crate::atlas::refusal::AtlasRefusal;

// ---------------------------------------------------------------------------
// Correctly outward-rounded interval primitives.
//
// The landed `next_up` / `next_down` are the directed-rounding primitives.
// The landed `interval_add` / `interval_scale` add an extra ulp of widening
// unconditionally; that would round the exact identity configuration of
// done-when (d) to `1 - ε`. The helpers below apply the same directed rounding
// only when the operation actually rounds, so an exact operation stays a point
// interval and the certified bound stays exact. This is the same outward
// rounding, not a second arithmetic layer: products use the fused residual
// (`mul_add`) and sums use the Knuth two-sum to locate the exact value.
// ---------------------------------------------------------------------------

/// The correctly outward-rounded product `a * b`.
///
/// The exact product is enclosed, and an exactly representable product stays a
/// point interval (so the exact identity case is not rounded away).
fn mul_point(a: f64, b: f64) -> [f64; 2] {
    if (a == 0.0 && b.is_finite()) || (b == 0.0 && a.is_finite()) {
        return [0.0, 0.0];
    }
    let product = a * b;
    if !product.is_finite() {
        return [product, product];
    }
    // `a.mul_add(b, -product)` is the exact residual `a * b - product`, so its
    // sign tells which side of the nearest `f64` the exact product lies on.
    let residual = a.mul_add(b, -product);
    if residual > 0.0 {
        [product, next_up(product)]
    } else if residual < 0.0 {
        [next_down(product), product]
    } else {
        [product, product]
    }
}

/// The correctly outward-rounded sum `a + b` (Knuth two-sum).
fn add_point(a: f64, b: f64) -> [f64; 2] {
    let sum = a + b;
    if !sum.is_finite() {
        return [sum, sum];
    }
    let bb = sum - a;
    let residual = (a - (sum - bb)) + (b - bb);
    if residual > 0.0 {
        [sum, next_up(sum)]
    } else if residual < 0.0 {
        [next_down(sum), sum]
    } else {
        [sum, sum]
    }
}

/// The outward-rounded interval product: the min/max of the four corner
/// products, each already correctly rounded outward.
fn mul_interval(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    let p0 = mul_point(a[0], b[0]);
    let p1 = mul_point(a[0], b[1]);
    let p2 = mul_point(a[1], b[0]);
    let p3 = mul_point(a[1], b[1]);
    [
        p0[0].min(p1[0]).min(p2[0]).min(p3[0]),
        p0[1].max(p1[1]).max(p2[1]).max(p3[1]),
    ]
}

/// The outward-rounded interval sum.
fn add_interval(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    let lo = add_point(a[0], b[0]);
    let hi = add_point(a[1], b[1]);
    [lo[0], hi[1]]
}

/// The outward-rounded upper bound of the running sum `acc + value`.
fn add_upper(acc: f64, value: f64) -> f64 {
    add_point(acc, value)[1]
}

/// The outward-rounded lower bound of the difference `a - b`.
fn sub_lower(a: f64, b: f64) -> f64 {
    add_point(a, -b)[0]
}

// ---------------------------------------------------------------------------
// The interval contact Jacobian.
// ---------------------------------------------------------------------------

/// The contact system Jacobian `DG = [P_u P_v -Q_s -Q_t]`, evaluated as a
/// `rows x cols` matrix of intervals over the pair's common parameter box.
///
/// Each interval is the Φ support interval of the landed residual model
/// (`TraceSpanResidual::phi`, pre-made judgement 4); the entries are supplied
/// already outward-rounded by the caller's interval evaluation.
#[derive(Debug, Clone, PartialEq)]
pub struct ContactJacobian {
    rows: usize,
    cols: usize,
    entries: Vec<[f64; 2]>,
}

impl ContactJacobian {
    /// Builds the Jacobian from its `rows x cols` interval entries, row-major.
    pub fn from_entries(rows: usize, cols: usize, entries: Vec<[f64; 2]>) -> Self {
        debug_assert_eq!(
            entries.len(),
            rows * cols,
            "contact Jacobian shape does not match its entries"
        );
        ContactJacobian {
            rows,
            cols,
            entries,
        }
    }

    /// Builds the Jacobian from one residual column per common parameter.
    ///
    /// Each column carries one [`TraceSpanResidual`] per contact-residual
    /// component; its Φ support interval is the interval entry (judgement 4).
    pub fn from_residual_columns(columns: &[Vec<TraceSpanResidual>]) -> Self {
        let rows = columns.first().map_or(0, Vec::len);
        let cols = columns.len();
        let mut entries = Vec::with_capacity(rows * cols);
        for column in columns {
            debug_assert_eq!(column.len(), rows, "residual column height mismatch");
        }
        for row in 0..rows {
            for column in columns {
                entries.push(column[row].phi);
            }
        }
        ContactJacobian {
            rows,
            cols,
            entries,
        }
    }

    /// The number of contact-residual components (rows).
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// The number of common parameters (columns).
    pub fn cols(&self) -> usize {
        self.cols
    }

    /// The row-major interval entries.
    pub fn entries(&self) -> &[[f64; 2]] {
        &self.entries
    }

    /// The interval entry at `(row, col)`.
    fn entry(&self, row: usize, col: usize) -> [f64; 2] {
        self.entries[row * self.cols + col]
    }

    /// The symmetric Gram matrix whose smallest eigenvalue is `σ_min²`.
    ///
    /// For a tall or square Jacobian (`cols <= rows`) this is the normal matrix
    /// `JᵀJ`; for the `3 x 4` contact Jacobian (`cols > rows`) it is `J Jᵀ`.
    /// The two share the nonzero spectrum `{σ_i²}`, and only the smaller Gram
    /// matrix is full-rank-capable, so this is the matrix the Gershgorin bound
    /// must see (spec §7 defines `σ_min` as the smallest nonzero singular
    /// value).
    fn normal_matrix(&self) -> (usize, Vec<[f64; 2]>) {
        if self.cols <= self.rows {
            let n = self.cols;
            let mut normal = vec![[0.0, 0.0]; n * n];
            for i in 0..n {
                for j in 0..n {
                    let mut acc = [0.0, 0.0];
                    for k in 0..self.rows {
                        acc = add_interval(acc, mul_interval(self.entry(k, i), self.entry(k, j)));
                    }
                    normal[i * n + j] = acc;
                }
            }
            (n, normal)
        } else {
            let n = self.rows;
            let mut normal = vec![[0.0, 0.0]; n * n];
            for i in 0..n {
                for j in 0..n {
                    let mut acc = [0.0, 0.0];
                    for k in 0..self.cols {
                        acc = add_interval(acc, mul_interval(self.entry(i, k), self.entry(j, k)));
                    }
                    normal[i * n + j] = acc;
                }
            }
            (n, normal)
        }
    }

    /// Certifies the rank margin of this contact system.
    pub fn certify(&self) -> RankMarginCertificate {
        certify_rank_margin(self)
    }
}

// ---------------------------------------------------------------------------
// The three-way answer and its certificate record.
// ---------------------------------------------------------------------------

/// The certified rank margin of a contact system: the CT-300-shaped answer.
///
/// There is deliberately no "not transversal" positive answer. A proven zero
/// rank is the coincident-support case the CT-300 oracle owns; this device
/// either certifies strict transversality or refuses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RankMargin {
    /// The contact system is certified transversal: `sigma_min_lo > 0`.
    Transversal {
        /// The certified lower bound on the smallest nonzero singular value.
        sigma_min_lo: f64,
    },
    /// The rank enclosure contains zero: the margin is not certified (maps to
    /// [`AtlasRefusal::TransversalityUncertified`]).
    RankUncertified,
}

impl RankMargin {
    /// The typed refusal this answer maps to, if any.
    pub fn refusal(self) -> Option<AtlasRefusal> {
        match self {
            RankMargin::Transversal { .. } => None,
            RankMargin::RankUncertified => Some(AtlasRefusal::TransversalityUncertified),
        }
    }

    /// The certified lower bound, if the system is transversal.
    pub fn sigma_min_lo(self) -> Option<f64> {
        match self {
            RankMargin::Transversal { sigma_min_lo } => Some(sigma_min_lo),
            RankMargin::RankUncertified => None,
        }
    }

    /// Whether strict transversality is certified.
    pub fn is_transversal(self) -> bool {
        matches!(self, RankMargin::Transversal { .. })
    }
}

/// One Gershgorin row of the certificate record.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GershgorinRow {
    /// The normal-matrix row index.
    pub index: usize,
    /// The diagonal lower bound `N_ii_lo`.
    pub diagonal_lo: f64,
    /// The Gershgorin radius `Σ_{j≠i} upper(|N_ij|)`.
    pub radius: f64,
    /// The row's eigenvalue lower bound `diagonal_lo − radius`.
    pub lower_bound: f64,
}

/// The certificate record: the normal matrix and the per-row Gershgorin data,
/// so the audit can re-derive the bound bit-for-bit.
#[derive(Debug, Clone, PartialEq)]
pub struct RankMarginCertificate {
    /// The dimension `n` of the (square) normal matrix.
    pub dimension: usize,
    /// The normal-matrix entries, row-major, outward-rounded.
    pub normal: Vec<[f64; 2]>,
    /// The per-row Gershgorin records, in row order.
    pub gershgorin: Vec<GershgorinRow>,
    /// The certified lower bound on `λ_min` of the normal matrix.
    pub lambda_min_lo: f64,
    /// The three-way answer.
    pub answer: RankMargin,
}

impl RankMarginCertificate {
    /// The certified lower bound `σ_min_lo`, if transversal.
    pub fn sigma_min_lo(&self) -> Option<f64> {
        self.answer.sigma_min_lo()
    }

    /// Whether strict transversality is certified.
    pub fn is_transversal(&self) -> bool {
        self.answer.is_transversal()
    }
}

/// Certifies the rank margin of `jacobian` via the interval normal equations.
///
/// The normal matrix is evaluated in outward-rounded interval arithmetic; each
/// Gershgorin radius is the outward-rounded sum of the off-diagonal magnitude
/// upper bounds; the certified eigenvalue bound is the minimum row bound. A
/// strictly positive bound is square-rooted into `σ_min_lo` (the square root
/// is monotone, so the result remains a lower bound); a non-positive or
/// non-finite bound is [`RankMargin::RankUncertified`].
pub fn certify_rank_margin(jacobian: &ContactJacobian) -> RankMarginCertificate {
    let (n, normal) = jacobian.normal_matrix();
    let mut gershgorin = Vec::with_capacity(n);
    let mut lambda_min_lo = f64::INFINITY;
    for i in 0..n {
        let diagonal_lo = normal[i * n + i][0];
        let mut radius = 0.0;
        for j in 0..n {
            if j == i {
                continue;
            }
            let entry = normal[i * n + j];
            let magnitude = entry[0].abs().max(entry[1].abs());
            radius = add_upper(radius, magnitude);
        }
        let lower_bound = sub_lower(diagonal_lo, radius);
        lambda_min_lo = lambda_min_lo.min(lower_bound);
        gershgorin.push(GershgorinRow {
            index: i,
            diagonal_lo,
            radius,
            lower_bound,
        });
    }
    let answer = if n > 0 && lambda_min_lo > 0.0 {
        RankMargin::Transversal {
            sigma_min_lo: lambda_min_lo.sqrt(),
        }
    } else {
        RankMargin::RankUncertified
    };
    RankMarginCertificate {
        dimension: n,
        normal,
        gershgorin,
        lambda_min_lo,
        answer,
    }
}

// ---------------------------------------------------------------------------
// LP-WAVE2-SIGMA-MIN -- the `3 x 4` characteristic-Jacobian adapter.
// ---------------------------------------------------------------------------

/// One interval entry of the characteristic `3 x 4` Jacobian.
pub type Iv = [f64; 2];

/// Certifies the regularity of the `3 x 4` characteristic Jacobian of one pair
/// leaf, as a certified `sigma_min` floor.
///
/// This is GLUE ONLY (LP-WAVE2-SIGMA-MIN pre-made judgement 1): the row-major
/// interval entries are fed through the existing [`ContactJacobian::from_entries`]
/// and the landed [`certify_rank_margin`] device decides. The device's
/// arithmetic (interval Gram + Gershgorin, outward-rounded) is untouched, so the
/// answer keeps the three-way semantics of [`RankMargin`] -- a certified
/// positive floor or [`RankMargin::RankUncertified`], never a "not transversal"
/// claim.
///
/// The characteristic Jacobian is `3 x 4` (`cols > rows`), so the device forms
/// the `3 x 3` Gram `J J^T` and its smallest eigenvalue is `sigma_3^2`, exactly
/// the rank margin of the characteristic pair system.
pub fn certify_characteristic_regularity(jacobian: &[[Iv; 4]; 3]) -> RankMarginCertificate {
    let mut entries = Vec::with_capacity(3 * 4);
    for row in jacobian {
        entries.extend_from_slice(row);
    }
    certify_rank_margin(&ContactJacobian::from_entries(3, 4, entries))
}
