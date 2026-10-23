//! LP-M2-TANGENCY-ARM — certified tangent and near-coincident pair contact.
//!
//! The transversal machinery (the 2N chain) requires `rank DG = 3`; tangential
//! contact is rank-deficient by nature and refuses honestly today
//! (`boundary_nontransverse` after 2N2R2). This leaf adds the tangent regime's
//! own certificate family. It is additive and inert: it emits no seed, trace or
//! stitch, and the certified boolean funnel is untouched. Only the census
//! consults it, and only when the tightened transversality test is ambiguous.
//!
//! # Two regimes, one leaf (owner spec section 17)
//!
//! **(a) Near-coincident DISTINCT supports** (the common real case). Two
//! surfaces separated by a physical gap `delta`. The certificate is
//! separation: subdivide the pair domain until the certified hull localization
//! radius satisfies `2 Lambda h < delta` (Theorem 22). Then the supports are
//! certifiably distinct, the pair routes to the transversal path (it is an
//! ordinary separated pair after all), and the conditioning cost
//! `Theta(alpha (Lambda/delta)^2)` cells is recorded in
//! [`TangencyCensus::tangency_conditioning_cells`]. The componentwise residual
//! hull exclusion is the certificate; the localization radius is the cost
//! guard, so the hardness is bounded and tolerance-independent after
//! separation.
//!
//! **(b) TRUE tangency** (surfaces touching to first order). The contact set is
//! where the signed distance function changes sign structure. The first-order
//! condition is that the pair Jacobian `DG` is rank-deficient, equivalently
//! that the cofactor tangent `tau*(DG)` vanishes. The certificate is Krawczyk
//! containment on the AUGMENTED system `H = (G, tau*(DG)) : R^4 -> R^7` with
//! the rank deficiency carried as data, not assumed: four independent rows of
//! the augmented point Jacobian are selected canonically, the square subsystem
//! is Krawczyk-certified, and the unselected equations are verified to contain
//! zero over the certified enclosure. This is the standard isolated-singularity
//! certificate and is NOT circular: it requires the augmented system to be
//! regular (full column rank 4), which is exactly the statement that the
//! contact point is isolated. When the augmented system is rank-deficient (a
//! contact curve, a cubic or higher contact), the leaf refuses
//! [`TangencyOutcome::TangencyAmbiguous`] typed rather than fabricate a
//! certificate. The `theory_stop` condition is therefore avoided honestly: the
//! true-tangency class is certified where it is isolated and refused typed
//! everywhere else.
//!
//! # Dispatch
//!
//! The leaf returns one of [`TangencyOutcome::Separated`] (route transversal),
//! [`TangencyOutcome::TangencyCertified`] (the contact set's certified
//! enclosure), [`TangencyOutcome::TangencyAmbiguous`] (typed refusal,
//! census-counted), or [`TangencyOutcome::CoincidentSupportUncertified`]
//! (defer to the landed co-support oracle contract; CS3 Tier 3 stays out of
//! scope).
//!
//! # Soundness invariants
//!
//! No seed, trace or stitch is emitted from tangency evidence alone. A
//! [`TangencyOutcome::TangencyCertified`] contact set feeds the census/witness
//! accounting only; boolean verdicts still require the transversal path or the
//! co-support oracle.
//!
//! # Determinism
//!
//! Fixed subdivision order, fixed canonical dispatch, and Morton-order
//! canonical tie-breaking: children are ordered by the 4-bit mask with bit `k`
//! selecting the upper half of axis `k`; row selection is a deterministic
//! column-by-column rank-revealing elimination with the lowest index as the
//! pivot tie-break. Identical input gives bit-identical output.

#![allow(clippy::indexing_slicing)]
#![cfg_attr(
    not(test),
    warn(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

/// A closed interval with outward-rounded endpoints.
pub type Interval = [f64; 2];

/// A point in the four pair parameters `(u, v, s, t)`.
pub type Point4 = [f64; 4];

/// A box in the four pair parameters `(u, v, s, t)`.
pub type Box4 = [Interval; 4];

/// The recorded constant of the Theorem-22 conditioning bound
/// `cells <= TANGENCY_CONDITIONING_CONSTANT * (Lambda/delta)^2`. The pair
/// domain is four-dimensional, so the recorded constant absorbs the domain
/// dimension (a uniform depth-`J` cell count is `16^J` at the localization
/// boundary `2 Lambda 2^{-J} = delta`, i.e. `16 (Lambda/delta)^4`).
pub const TANGENCY_CONDITIONING_CONSTANT: f64 = 4096.0;

/// The pair contact system `G : R^4 -> R^3` and its second-order data, as the
/// tangency leaf consumes it.
///
/// The trait is deliberately minimal and names no other atlas type, so the leaf
/// is a genuinely inert module: the production bridge forwards its landed
/// `CharacteristicPair` adapter, and the test fixtures implement it directly.
/// All interval methods return coordinate-wise outward-rounded enclosures.
pub trait TangencySystem {
    /// `G` at a POINT (used for proposals and point Jacobians).
    fn residual(&self, point: Point4) -> [f64; 3];
    /// The outward-rounded coordinate enclosure of `G` over `box_`.
    fn residual_interval(&self, box_: &Box4) -> [Interval; 3];
    /// The outward-rounded `3 x 4` interval Jacobian over `box_`, row-major
    /// `[component][variable]`.
    fn jacobian(&self, box_: &Box4) -> [[Interval; 4]; 3];
    /// The outward-rounded interval Hessian over `box_`,
    /// `[component][variable_i][variable_j]`.
    fn hessian(&self, box_: &Box4) -> [[[Interval; 4]; 4]; 3];
}

/// The bounded configuration of the tangency leaf.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TangencyConfig {
    /// The maximum uniform subdivision depth of the separation phase.
    pub separation_ceiling: u32,
    /// The maximum subdivision depth of the augmented tangency phase.
    pub tangency_ceiling: u32,
    /// The widest-axis floor below which a box is not subdivided further.
    pub min_width: f64,
    /// The recorded derivative hull bound `Lambda` (the localization radius
    /// constant). It guards the cost, never the separation certificate.
    pub lambda_bound: f64,
    /// The pivot magnitude below which the augmented Jacobian is declared
    /// rank-deficient.
    pub rank_tolerance: f64,
}

impl Default for TangencyConfig {
    fn default() -> Self {
        TangencyConfig {
            separation_ceiling: 4,
            tangency_ceiling: 2,
            min_width: 1.0e-9,
            lambda_bound: 1.0e3,
            rank_tolerance: 1.0e-9,
        }
    }
}

/// The certified outcome of one tangency-suspect pair.
#[derive(Debug, Clone, PartialEq)]
pub enum TangencyOutcome {
    /// The supports are certifiably distinct at the recorded depth; the pair
    /// routes to the transversal path. `delta` is the certified gap lower
    /// bound.
    Separated {
        /// The subdivision depth at which separation certified.
        depth: u32,
        /// The certified gap lower bound.
        delta: f64,
    },
    /// A true tangency contact point certified by augmented Krawczyk
    /// containment. The contact enclosure feeds accounting only.
    TangencyCertified {
        /// The certified contact point (the enclosure midpoint).
        point: Point4,
        /// The certified enclosure of the contact point.
        contact: Box4,
    },
    /// The augmented system could not be certified and did not separate: a
    /// typed refusal, census-counted.
    TangencyAmbiguous {
        /// The depth reached before the refusal.
        depth: u32,
    },
    /// The co-support regime: the rank-deficiency holds identically over the
    /// cell (coincident supports). Deferred to the landed co-support oracle.
    CoincidentSupportUncertified,
}

impl TangencyOutcome {
    /// The stable machine slug of this outcome.
    pub fn code(&self) -> &'static str {
        match self {
            TangencyOutcome::Separated { .. } => "tangency_separated",
            TangencyOutcome::TangencyCertified { .. } => "tangency_certified",
            TangencyOutcome::TangencyAmbiguous { .. } => "tangency_ambiguous",
            TangencyOutcome::CoincidentSupportUncertified => "coincident_support_uncertified",
        }
    }
}

/// The additive census counters the bridge records alongside the existing 20.4
/// set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TangencyCensus {
    /// Tangency-suspect pairs certified separated (routed transversal).
    pub tangency_separated: usize,
    /// True tangency contact points certified.
    pub tangency_certified: usize,
    /// Tangency-suspect pairs that refused typed `tangency_ambiguous`.
    pub tangency_ambiguous: usize,
    /// The summed conditioning cells over the consulted pairs.
    pub tangency_conditioning_cells: usize,
}

/// The outcome together with the census that produced it.
#[derive(Debug, Clone, PartialEq)]
pub struct TangencyReport {
    /// The certified outcome.
    pub outcome: TangencyOutcome,
    /// The census.
    pub census: TangencyCensus,
}

/// The uniform separation depth predicted by `2 Lambda 2^{-d} < delta` for a
/// unit-side cell; `None` when the constants are not positive or the depth
/// ceiling of `60` is exceeded.
pub fn separation_depth(lambda: f64, delta: f64) -> Option<u32> {
    if !(lambda > 0.0) || !(delta > 0.0) || !lambda.is_finite() || !delta.is_finite() {
        return None;
    }
    let mut depth = 0u32;
    while 2.0 * lambda * 0.5_f64.powi(depth as i32) >= delta {
        depth += 1;
        if depth > 60 {
            return None;
        }
    }
    Some(depth)
}

/// Certifies the tangency-suspect pair: separation first, then the augmented
/// true-tangency certificate. Pure and deterministic.
pub fn certify_tangency<S: TangencySystem>(
    system: &S,
    cell: &Box4,
    config: TangencyConfig,
) -> TangencyReport {
    let mut census = TangencyCensus::default();
    if let Some((depth, delta, cells)) = separation_phase(system, cell, config) {
        census.tangency_separated = 1;
        census.tangency_conditioning_cells = cells;
        return TangencyReport {
            outcome: TangencyOutcome::Separated { depth, delta },
            census,
        };
    }
    let (outcome, cells) = tangency_phase(system, cell, config);
    census.tangency_conditioning_cells = cells;
    match outcome {
        TangencyOutcome::TangencyCertified { .. } => census.tangency_certified = 1,
        TangencyOutcome::TangencyAmbiguous { .. } => census.tangency_ambiguous = 1,
        TangencyOutcome::Separated { .. } => census.tangency_separated = 1,
        TangencyOutcome::CoincidentSupportUncertified => {}
    }
    TangencyReport { outcome, census }
}

// ---------------------------------------------------------------------------
// Regime (a): separation of near-coincident distinct supports.
// ---------------------------------------------------------------------------

/// The uniform subdivision separation certificate: `Some((depth, delta,
/// cells))` when every leaf's residual hull excludes zero and the localization
/// radius is met (or the ceiling is reached), `None` when a contact candidate
/// survives to the ceiling.
fn separation_phase<S: TangencySystem>(
    system: &S,
    cell: &Box4,
    config: TangencyConfig,
) -> Option<(u32, f64, usize)> {
    let mut leaves: Vec<Box4> = vec![*cell];
    let mut nodes = 0usize;
    let mut depth = 0u32;
    loop {
        nodes += leaves.len();
        let mut all_separated = true;
        let mut delta = f64::INFINITY;
        let mut max_side = 0.0_f64;
        for leaf in &leaves {
            match residual_separation(system, leaf) {
                Some(separation) => {
                    if separation < delta {
                        delta = separation;
                    }
                }
                None => all_separated = false,
            }
            let side = box_side(leaf);
            if side > max_side {
                max_side = side;
            }
        }
        if all_separated {
            let localised = 2.0 * config.lambda_bound * max_side < delta;
            if localised || depth >= config.separation_ceiling {
                return Some((depth, delta, nodes));
            }
        }
        if depth >= config.separation_ceiling {
            return None;
        }
        let mut next: Vec<Box4> = Vec::with_capacity(leaves.len().saturating_mul(16));
        for leaf in &leaves {
            for child in split_box(leaf) {
                next.push(child);
            }
        }
        leaves = next;
        depth += 1;
    }
}

/// The certified gap lower bound on one leaf: `Some(sep > 0)` when at least one
/// residual component hull excludes zero (which alone proves `G != 0` on the
/// leaf), `None` when every component hull contains zero.
fn residual_separation<S: TangencySystem>(system: &S, box_: &Box4) -> Option<f64> {
    let hull = system.residual_interval(box_);
    let mut best = 0.0_f64;
    let mut separated = false;
    for component in hull {
        if component[0] > 0.0 {
            if component[0] > best {
                best = component[0];
            }
            separated = true;
        } else if component[1] < 0.0 {
            let magnitude = -component[1];
            if magnitude > best {
                best = magnitude;
            }
            separated = true;
        }
    }
    if separated { Some(best) } else { None }
}

/// The widest side of a 4-box.
fn box_side(box_: &Box4) -> f64 {
    let mut side = 0.0_f64;
    for axis in 0..4 {
        let width = box_[axis][1] - box_[axis][0];
        if width > side {
            side = width;
        }
    }
    side
}

/// The 16 canonical dyadic children of a 4-box, ordered by the mask `0..16`
/// with bit `k` selecting the upper half of axis `k` (Morton order with the
/// fixed axis order as the tie-break).
fn split_box(box_: &Box4) -> [Box4; 16] {
    let mut mid = [0.0_f64; 4];
    for axis in 0..4 {
        mid[axis] = iv_mid(box_[axis]);
    }
    let mut children = [[[0.0_f64; 2]; 4]; 16];
    for mask in 0..16usize {
        for axis in 0..4 {
            let low = box_[axis][0];
            let high = box_[axis][1];
            children[mask][axis] = if (mask >> axis) & 1 == 0 {
                [low, mid[axis]]
            } else {
                [mid[axis], high]
            };
        }
    }
    children
}

// ---------------------------------------------------------------------------
// Regime (b): the augmented true-tangency certificate.
// ---------------------------------------------------------------------------

/// The augmented tangency phase: coincident-support detection, then a bounded
/// breadth-first search for an augmented Krawczyk containment.
fn tangency_phase<S: TangencySystem>(
    system: &S,
    cell: &Box4,
    config: TangencyConfig,
) -> (TangencyOutcome, usize) {
    if coincident_support(system, cell, config) {
        return (TangencyOutcome::CoincidentSupportUncertified, 1);
    }
    let mut nodes = 0usize;
    let mut level: Vec<Box4> = vec![*cell];
    let mut depth = 0u32;
    loop {
        for box_ in &level {
            nodes += 1;
            if let Some((point, contact)) = certify_augmented(system, box_, config) {
                return (TangencyOutcome::TangencyCertified { point, contact }, nodes);
            }
        }
        if depth >= config.tangency_ceiling {
            break;
        }
        let mut next: Vec<Box4> = Vec::with_capacity(level.len().saturating_mul(16));
        for box_ in &level {
            for child in split_box(box_) {
                next.push(child);
            }
        }
        level = next;
        depth += 1;
    }
    (TangencyOutcome::TangencyAmbiguous { depth }, nodes)
}

/// Whether the cofactor tangent vanishes identically over the cell: the
/// rank-deficiency is structural, so the pair is a co-support candidate and is
/// deferred to the landed co-support oracle.
fn coincident_support<S: TangencySystem>(system: &S, cell: &Box4, config: TangencyConfig) -> bool {
    let jacobian = system.jacobian(cell);
    let tau = tau_star(&jacobian);
    tau.iter().all(|component| {
        component[0].abs() <= config.rank_tolerance && component[1].abs() <= config.rank_tolerance
    })
}

/// Attempts the augmented Krawczyk certificate on one box, trying a fixed
/// shrinking sequence around the box midpoint.
fn certify_augmented<S: TangencySystem>(
    system: &S,
    box_: &Box4,
    config: TangencyConfig,
) -> Option<(Point4, Box4)> {
    let midpoint = box_midpoint(box_);
    let point_jacobian = augmented_point_jacobian(system, midpoint);
    let rows = select_rows(&point_jacobian, config.rank_tolerance)?;
    for factor in [1.0_f64, 0.5, 0.25, 0.125] {
        let candidate = shrink_box(box_, factor);
        let augmented = augmented_jacobian_interval(system, &candidate);
        let mut jacobian4 = [[degenerate(0.0); 4]; 4];
        for (slot, &row) in rows.iter().enumerate() {
            jacobian4[slot] = augmented[row];
        }
        let center_full = augmented_interval(system, &point_box(&midpoint));
        let mut center4 = [degenerate(0.0); 4];
        for (slot, &row) in rows.iter().enumerate() {
            center4[slot] = center_full[row];
        }
        let Some(image) = krawczyk4(&center4, &jacobian4, &candidate) else {
            continue;
        };
        if !krawczyk_certifies(&image, &candidate) {
            continue;
        }
        let residual_image = augmented_interval(system, &image);
        let mut selected = [false; 7];
        for &row in &rows {
            selected[row] = true;
        }
        let verified = (0..7).all(|row| selected[row] || iv_contains_zero(residual_image[row]));
        if verified {
            return Some((box_midpoint(&image), image));
        }
    }
    None
}

/// The `7 x 4` float augmented point Jacobian `[DG; D tau*]`.
fn augmented_point_jacobian<S: TangencySystem>(system: &S, point: Point4) -> [[f64; 4]; 7] {
    let degenerate_box = point_box(&point);
    let jacobian = system.jacobian(&degenerate_box);
    let hessian = system.hessian(&degenerate_box);
    let dtau = dtau_star(&jacobian, &hessian);
    let mut out = [[0.0_f64; 4]; 7];
    for row in 0..3 {
        for col in 0..4 {
            out[row][col] = iv_mid(jacobian[row][col]);
        }
    }
    for row in 0..4 {
        for col in 0..4 {
            out[3 + row][col] = iv_mid(dtau[row][col]);
        }
    }
    out
}

/// The `7 x 4` interval augmented Jacobian `[DG; D tau*]`.
fn augmented_jacobian_interval<S: TangencySystem>(system: &S, box_: &Box4) -> [[Interval; 4]; 7] {
    let jacobian = system.jacobian(box_);
    let hessian = system.hessian(box_);
    let dtau = dtau_star(&jacobian, &hessian);
    let mut out = [[degenerate(0.0); 4]; 7];
    out[..3].copy_from_slice(&jacobian);
    out[3..].copy_from_slice(&dtau);
    out
}

/// The `7` interval components of the augmented map `H = (G, tau*(DG))` over
/// `box_`.
fn augmented_interval<S: TangencySystem>(system: &S, box_: &Box4) -> [Interval; 7] {
    let residual = system.residual_interval(box_);
    let jacobian = system.jacobian(box_);
    let tau = tau_star(&jacobian);
    let mut out = [degenerate(0.0); 7];
    out[..3].copy_from_slice(&residual);
    out[3..].copy_from_slice(&tau);
    out
}

/// The deterministic column-by-column rank-revealing row selection: for each
/// column take the unused row of largest absolute pivot (lowest index breaks a
/// tie), then eliminate. Returns the four selected row indices, or `None` when
/// the augmented point Jacobian has rank below four.
fn select_rows(matrix: &[[f64; 4]; 7], tolerance: f64) -> Option<[usize; 4]> {
    let mut working = *matrix;
    let mut used = [false; 7];
    let mut rows = [0usize; 4];
    for col in 0..4 {
        let mut pivot = None;
        let mut best = tolerance;
        for row in 0..7 {
            if used[row] {
                continue;
            }
            if working[row][col].abs() > best {
                best = working[row][col].abs();
                pivot = Some(row);
            }
        }
        let chosen = pivot?;
        used[chosen] = true;
        rows[col] = chosen;
        let pivot_value = working[chosen][col];
        for row in 0..7 {
            if row == chosen {
                continue;
            }
            let factor = working[row][col] / pivot_value;
            if factor == 0.0 {
                continue;
            }
            for c in col..4 {
                working[row][c] -= factor * working[chosen][c];
            }
        }
    }
    Some(rows)
}

/// A box shrunk toward its midpoint by `factor` on every axis.
fn shrink_box(box_: &Box4, factor: f64) -> Box4 {
    let mid = box_midpoint(box_);
    let mut out = *box_;
    for axis in 0..4 {
        let half = 0.5 * (box_[axis][1] - box_[axis][0]) * factor;
        out[axis] = [mid[axis] - half, mid[axis] + half];
    }
    out
}

// ---------------------------------------------------------------------------
// Cofactor tangent and its gradient.
// ---------------------------------------------------------------------------

/// The interval cofactor tangent `tau*(J)`: the signed `3 x 3` minors.
fn tau_star(jacobian: &[[Interval; 4]; 3]) -> [Interval; 4] {
    let mut tau = [degenerate(0.0); 4];
    for axis in 0..4 {
        let (minor, _) = minor3(jacobian, axis);
        let determinant = det3(&minor);
        tau[axis] = if axis % 2 == 0 {
            determinant
        } else {
            iv_neg(determinant)
        };
    }
    tau
}

/// The interval gradient of the cofactor tangent,
/// `d tau*_i / d x_k = (-1)^i sum_{r,c} cofactor(M_i)[r][c] * H[r][var(c)][k]`.
fn dtau_star(
    jacobian: &[[Interval; 4]; 3],
    hessian: &[[[Interval; 4]; 4]; 3],
) -> [[Interval; 4]; 4] {
    let mut dtau = [[degenerate(0.0); 4]; 4];
    for axis in 0..4 {
        let (minor, variables) = minor3(jacobian, axis);
        let sign = if axis % 2 == 0 { 1.0 } else { -1.0 };
        for variable in 0..4 {
            let mut sum = degenerate(0.0);
            for row in 0..3 {
                for col in 0..3 {
                    let cofactor = cofactor2(&minor, row, col);
                    sum = iv_add(
                        sum,
                        iv_mul(cofactor, hessian[row][variables[col]][variable]),
                    );
                }
            }
            dtau[axis][variable] = if sign > 0.0 { sum } else { iv_neg(sum) };
        }
    }
    dtau
}

/// The `3 x 3` interval minor of a `3 x 4` Jacobian with column `axis` deleted,
/// together with the retained original variable indices.
fn minor3(jacobian: &[[Interval; 4]; 3], axis: usize) -> ([[Interval; 3]; 3], [usize; 3]) {
    let mut minor = [[degenerate(0.0); 3]; 3];
    let mut variables = [0usize; 3];
    let mut col = 0usize;
    for source in 0..4 {
        if source == axis {
            continue;
        }
        variables[col] = source;
        for row in 0..3 {
            minor[row][col] = jacobian[row][source];
        }
        col += 1;
    }
    (minor, variables)
}

/// The interval `(row, col)` cofactor of a `3 x 3` matrix.
fn cofactor2(matrix: &[[Interval; 3]; 3], row: usize, col: usize) -> Interval {
    let rows: Vec<usize> = (0..3).filter(|&r| r != row).collect();
    let cols: Vec<usize> = (0..3).filter(|&c| c != col).collect();
    let minor = iv_sub(
        iv_mul(matrix[rows[0]][cols[0]], matrix[rows[1]][cols[1]]),
        iv_mul(matrix[rows[0]][cols[1]], matrix[rows[1]][cols[0]]),
    );
    if (row + col).is_multiple_of(2) {
        minor
    } else {
        iv_neg(minor)
    }
}

/// The outward-rounded interval `3 x 3` determinant.
fn det3(matrix: &[[Interval; 3]; 3]) -> Interval {
    let a = iv_mul(
        matrix[0][0],
        iv_sub(
            iv_mul(matrix[1][1], matrix[2][2]),
            iv_mul(matrix[1][2], matrix[2][1]),
        ),
    );
    let b = iv_mul(
        matrix[0][1],
        iv_sub(
            iv_mul(matrix[1][0], matrix[2][2]),
            iv_mul(matrix[1][2], matrix[2][0]),
        ),
    );
    let c = iv_mul(
        matrix[0][2],
        iv_sub(
            iv_mul(matrix[1][0], matrix[2][1]),
            iv_mul(matrix[1][1], matrix[2][0]),
        ),
    );
    iv_add(iv_sub(a, b), c)
}

// ---------------------------------------------------------------------------
// The 4 x 4 Krawczyk certificate.
// ---------------------------------------------------------------------------

/// The interval Krawczyk image `K(X) = m - Y H(m) + (I - Y DH(X))(X - m)` of
/// the square subsystem, with `Y` the float inverse of the midpoint Jacobian.
fn krawczyk4(
    center: &[Interval; 4],
    jacobian: &[[Interval; 4]; 4],
    domain: &Box4,
) -> Option<[Interval; 4]> {
    let midpoint = box_midpoint(domain);
    let point_jacobian = midpoint_matrix4(jacobian);
    let inverse = inverse_square(&point_jacobian)?;
    let mut image = [degenerate(0.0); 4];
    for row in 0..4 {
        let mut contraction = degenerate(0.0);
        for col in 0..4 {
            contraction = iv_add(
                contraction,
                iv_mul(degenerate(inverse[row][col]), center[col]),
            );
        }
        let mut linear = degenerate(0.0);
        for col in 0..4 {
            let mut inner = degenerate(if col == row { 1.0 } else { 0.0 });
            for k in 0..4 {
                inner = iv_sub(inner, iv_mul(degenerate(inverse[row][k]), jacobian[k][col]));
            }
            linear = iv_add(
                linear,
                iv_mul(inner, iv_sub(domain[col], degenerate(midpoint[col]))),
            );
        }
        image[row] = iv_add(iv_sub(degenerate(midpoint[row]), contraction), linear);
    }
    Some(image)
}

/// The strict interior Krawczyk containment `K(X) subset int(X)`.
fn krawczyk_certifies(image: &[Interval; 4], domain: &[Interval; 4]) -> bool {
    (0..4).all(|axis| {
        image[axis][0] <= image[axis][1]
            && image[axis][0] > domain[axis][0]
            && image[axis][1] < domain[axis][1]
    })
}

/// The Gauss-Jordan float inverse of a square matrix, or `None` when singular.
fn inverse_square<const N: usize>(matrix: &[[f64; N]; N]) -> Option<[[f64; N]; N]> {
    let mut a = *matrix;
    let mut inverse = [[0.0_f64; N]; N];
    for (axis, row) in inverse.iter_mut().enumerate() {
        row[axis] = 1.0;
    }
    for col in 0..N {
        let mut pivot = col;
        let mut best = a[col][col].abs();
        for row in (col + 1)..N {
            if a[row][col].abs() > best {
                best = a[row][col].abs();
                pivot = row;
            }
        }
        if !best.is_finite() || best <= 0.0 {
            return None;
        }
        a.swap(col, pivot);
        inverse.swap(col, pivot);
        let scale = a[col][col];
        for c in 0..N {
            a[col][c] /= scale;
            inverse[col][c] /= scale;
        }
        for row in 0..N {
            if row == col {
                continue;
            }
            let factor = a[row][col];
            if factor == 0.0 {
                continue;
            }
            for c in 0..N {
                a[row][c] -= factor * a[col][c];
                inverse[row][c] -= factor * inverse[col][c];
            }
        }
    }
    Some(inverse)
}

// ---------------------------------------------------------------------------
// Box helpers and outward-rounded interval operators.
// ---------------------------------------------------------------------------

/// The componentwise midpoints of a `4 x 4` interval matrix.
fn midpoint_matrix4(matrix: &[[Interval; 4]; 4]) -> [[f64; 4]; 4] {
    let mut out = [[0.0_f64; 4]; 4];
    for row in 0..4 {
        for col in 0..4 {
            out[row][col] = iv_mid(matrix[row][col]);
        }
    }
    out
}

/// The componentwise midpoint of a 4-box.
fn box_midpoint(domain: &Box4) -> Point4 {
    [
        iv_mid(domain[0]),
        iv_mid(domain[1]),
        iv_mid(domain[2]),
        iv_mid(domain[3]),
    ]
}

/// The degenerate 4-box at a point.
fn point_box(point: &Point4) -> Box4 {
    [
        degenerate(point[0]),
        degenerate(point[1]),
        degenerate(point[2]),
        degenerate(point[3]),
    ]
}

fn iv_add(a: Interval, b: Interval) -> Interval {
    let lo = a[0] + b[0];
    let hi = a[1] + b[1];
    if !lo.is_finite() || !hi.is_finite() {
        return [f64::NEG_INFINITY, f64::INFINITY];
    }
    [next_down(lo), next_up(hi)]
}

fn iv_sub(a: Interval, b: Interval) -> Interval {
    let lo = a[0] - b[1];
    let hi = a[1] - b[0];
    if !lo.is_finite() || !hi.is_finite() {
        return [f64::NEG_INFINITY, f64::INFINITY];
    }
    [next_down(lo), next_up(hi)]
}

fn iv_mul(a: Interval, b: Interval) -> Interval {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    if products.iter().any(|product| !product.is_finite()) {
        return [f64::NEG_INFINITY, f64::INFINITY];
    }
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [next_down(lo), next_up(hi)]
}

fn iv_neg(a: Interval) -> Interval {
    [next_down(-a[1]), next_up(-a[0])]
}

fn iv_contains_zero(a: Interval) -> bool {
    a[0] <= 0.0 && a[1] >= 0.0
}

fn degenerate(x: f64) -> Interval {
    [x, x]
}

fn iv_mid(a: Interval) -> f64 {
    0.5 * a[0] + 0.5 * a[1]
}

/// The next representable `f64` below `x`. Re-stated locally so the leaf names
/// no other atlas module and builds unchanged as an isolated `#[path]` module;
/// the semantics match `crate::atlas::contract::next_down`.
fn next_down(value: f64) -> f64 {
    value.next_down()
}

/// The next representable `f64` above `x`. Re-stated locally so the leaf names
/// no other atlas module and builds unchanged as an isolated `#[path]` module;
/// the semantics match `crate::atlas::contract::next_up`.
fn next_up(value: f64) -> f64 {
    value.next_up()
}
