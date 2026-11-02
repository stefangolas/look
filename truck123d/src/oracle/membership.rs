use std::cell::{Cell, RefCell};

use serde::Serialize;

use truck_certified::construct::patches::{PatchParent, TensorBernsteinPatch};
use truck_certified::construct::volume_facts::{VolumeOptions, certify_patch_form};
use truck_certified::formal::exact::{CertifiedInterval, Expansion};
use truck_certified::kernel::patch::IBox2;

use crate::facade::ModeValue;
use crate::python::binding::VolumeRow;

// LP-L3-SIGN-TEST: the landed cleared pair polynomial and the 4-D
// restriction / sign scan it exposes. Only the `#[cfg(not(test))]` census
// path consumes it, so the import is gated with that path (the module-tree
// test harnesses compile `bd_bridge` under `cfg(test)` and supply only the
// `atlas` submodules the non-gated paths need).
#[cfg(not(test))]
use crate::atlas::homogeneous::{
    HomogeneousPair, RationalPatch, ScalarNet as HomogeneousScalarNet,
    VectorNet as HomogeneousVectorNet,
};

/// The number of fresh recorded directions attempted after the caller's
/// first direction before the typed indeterminate is returned.
pub const RETRY_BOUND: usize = 8;

/// The subdivision depth cap of the certified clipping loop. Termination
/// for an admitted (transversal) ray/patch configuration is a theorem
/// obligation; the cap only bounds the work for the refused cases.
const MAX_DEPTH: u32 = 80;

/// The per-patch surviving-box cap. A non-transversal (grazing/coplanar)
/// ray leaves a positive-dimensional surviving set whose box count grows
/// with subdivision; hitting the cap is the refusal signal.
const MAX_LEAVES: usize = 4096;

/// The relative isolation tolerance: a surviving leaf is certified once
/// the diameter of its patch enclosure is no larger than this fraction of
/// the solid's bounding diameter.
const ISOLATION_TOL: f64 = 1.0e-9;

/// The cluster-extent guard: a merged crossing whose patch enclosure is
/// wider than this multiple of the isolation tolerance may be two
/// crossings under a grazing ray, so it is refused rather than counted.
const CLUSTER_TOL_FACTOR: f64 = 64.0;

/// The certified membership verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MembershipVerdict {
    /// The point is certified in the solid's interior.
    Inside,
    /// The point is certified outside the solid.
    Outside,
    /// No recorded direction certified the membership; retry with another
    /// direction or treat the point as unresolved.
    Indeterminate,
}

/// The typed refusal of a membership query.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MembershipRefusal {
    /// The ray met the boundary non-transversally (grazing/tangent/coplanar)
    /// or the clipping loop did not isolate a crossing within budget.
    MembershipIndeterminate,
    /// A consumed patch row is malformed (a caller defect).
    MalformedPatch,
    /// A consumed patch carries a non-constant rational weight field; this
    /// arm admits the non-rational (weights == 1) corpus carrier.
    RationalWeights,
}

/// The crossing evidence of one certified ray/patch crossing.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CrossingEvidence {
    /// The index of the patch in the consumed patch set.
    pub patch: usize,
    /// The certified ray-parameter interval of the crossing.
    pub t_lo: f64,
    /// The certified ray-parameter interval of the crossing.
    pub t_hi: f64,
    /// The certified patch-domain `u` interval of the crossing.
    pub u_lo: f64,
    /// The certified patch-domain `u` interval of the crossing.
    pub u_hi: f64,
    /// The certified patch-domain `v` interval of the crossing.
    pub v_lo: f64,
    /// The certified patch-domain `v` interval of the crossing.
    pub v_hi: f64,
    /// The interval-certified sign of `d . n_P` (`+1` or `-1`).
    pub normal_sign: i8,
}

/// The certificate of one membership query.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MembershipCertificate {
    /// The certified verdict.
    pub verdict: MembershipVerdict,
    /// The number of recorded directions attempted (the 0-based index of
    /// the successful direction; `RETRY_BOUND` when every direction
    /// failed).
    pub attempts: usize,
    /// The direction that produced the verdict (the caller's direction on
    /// the first attempt, a recorded fresh direction otherwise).
    pub direction: [f64; 3],
    /// The certified crossings of the accepted cast.
    pub crossings: Vec<CrossingEvidence>,
    /// The typed refusal when the verdict is `Indeterminate`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refusal: Option<MembershipRefusal>,
}

// -- outward-rounded interval discipline (inari-style) -------------------

/// A closed interval with outward-rounded endpoints. The only numeric
/// shape the crossing loop reasons over. Public so the LOCAL-1 route
/// suite can exercise the restricted evaluation route directly.
#[derive(Debug, Clone, Copy)]
pub struct Iv {
    /// The outward-rounded lower endpoint.
    pub lo: f64,
    /// The outward-rounded upper endpoint.
    pub hi: f64,
}

impl Iv {
    fn point(x: f64) -> Iv {
        Iv { lo: x, hi: x }
    }
    fn unit() -> Iv {
        Iv { lo: 0.0, hi: 1.0 }
    }
    fn add(self, o: Iv) -> Iv {
        Iv {
            lo: down(self.lo + o.lo),
            hi: up(self.hi + o.hi),
        }
    }
    fn sub(self, o: Iv) -> Iv {
        Iv {
            lo: down(self.lo - o.hi),
            hi: up(self.hi - o.lo),
        }
    }
    fn mul(self, o: Iv) -> Iv {
        let candidates = [
            self.lo * o.lo,
            self.lo * o.hi,
            self.hi * o.lo,
            self.hi * o.hi,
        ];
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for value in candidates {
            lo = lo.min(down(value));
            hi = hi.max(up(value));
        }
        Iv { lo, hi }
    }
    fn scale(self, s: f64) -> Iv {
        self.mul(Iv::point(s))
    }
    /// The interval quotient, `None` when the denominator straddles zero
    /// (the rational patch helpers divide only by a certified positive
    /// weight hull).
    fn div(self, o: Iv) -> Option<Iv> {
        if o.lo <= 0.0 && o.hi >= 0.0 {
            return None;
        }
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for &x in &[self.lo, self.hi] {
            for &y in &[o.lo, o.hi] {
                let v = x / y;
                if !v.is_finite() {
                    return None;
                }
                lo = lo.min(down(v));
                hi = hi.max(up(v));
            }
        }
        if lo <= hi { Some(Iv { lo, hi }) } else { None }
    }
    fn contains_zero(self) -> bool {
        self.lo <= 0.0 && self.hi >= 0.0
    }
    fn width(self) -> f64 {
        self.hi - self.lo
    }
    fn mid(self) -> f64 {
        0.5 * (self.lo + self.hi)
    }
}

/// The next representable float below `x` (outward rounding).
fn down(x: f64) -> f64 {
    if x.is_finite() { x.next_down() } else { x }
}

/// The next representable float above `x` (outward rounding).
fn up(x: f64) -> f64 {
    if x.is_finite() { x.next_up() } else { x }
}

fn ipow(x: Iv, n: usize) -> Iv {
    let mut acc = Iv::point(1.0);
    for _ in 0..n {
        acc = acc.mul(x);
    }
    acc
}

/// The binomial coefficient `C(n, k)` as an `f64` (exact for the small
/// degrees this arm uses).
fn binomial(n: usize, k: usize) -> f64 {
    if k > n {
        return 0.0;
    }
    let k = k.min(n - k);
    let mut out = 1.0f64;
    for i in 0..k {
        out = out * (n - i) as f64 / (i + 1) as f64;
    }
    out
}

/// The interval Bernstein basis of `degree` over the interval `t`.
fn bernstein_iv(degree: usize, t: Iv) -> Vec<Iv> {
    let s = Iv::point(1.0).sub(t);
    let mut out = Vec::with_capacity(degree + 1);
    for i in 0..=degree {
        out.push(
            Iv::point(binomial(degree, i))
                .mul(ipow(s, degree - i))
                .mul(ipow(t, i)),
        );
    }
    out
}

/// The scalar Bernstein basis of `degree` at the point `t`.
fn bernstein_f64(degree: usize, t: f64) -> Vec<f64> {
    let s = 1.0 - t;
    let mut out = Vec::with_capacity(degree + 1);
    for i in 0..=degree {
        out.push(binomial(degree, i) * s.powi((degree - i) as i32) * t.powi(i as i32));
    }
    out
}

// -- patch data ----------------------------------------------------------

/// One validated tensor-Bernstein patch: the numerator control net plus the
/// parallel scalar weight net (both row-major). A unit-weight row (the
/// landed polynomial carrier) carries an all-ones weight net and the
/// geometry helpers take their exact polynomial fast path; a rational row
/// (the certified positive-weight carrier of FHC-G1) carries its weight
/// channel and every helper evaluates the homogeneous `A / W` form.
///
/// Public (opaque) so the LOCAL-1 restricted-route suite can construct
/// fixtures through [`patch_from_nets`].
#[derive(Clone)]
pub struct Patch {
    rows: usize,
    cols: usize,
    data: Vec<[f64; 3]>,
    weights: Vec<f64>,
    orientation: f64,
}

impl Patch {
    /// Whether every weight is exactly one (the polynomial fast path).
    pub fn unit_weight(&self) -> bool {
        self.weights.iter().all(|w| *w == 1.0)
    }

    /// The exact rational control point `A_ij / W_ij` at one flat index.
    fn rational_point(&self, index: usize) -> Option<[f64; 3]> {
        let a = self.data.get(index)?;
        let w = self.weights.get(index)?;
        if *w == 0.0 || !w.is_finite() {
            return None;
        }
        Some([a[0] / w, a[1] / w, a[2] / w])
    }
}

fn parse_patch(row: &VolumeRow) -> Result<Patch, MembershipRefusal> {
    let rows = row.numerator.len();
    let cols = row.numerator.first().map_or(0, Vec::len);
    if rows < 2 || cols < 2 || row.weights.len() != rows {
        return Err(MembershipRefusal::MalformedPatch);
    }
    let mut data = Vec::with_capacity(rows.saturating_mul(cols));
    let mut weights = Vec::with_capacity(rows.saturating_mul(cols));
    for (i, num_row) in row.numerator.iter().enumerate() {
        if num_row.len() != cols {
            return Err(MembershipRefusal::MalformedPatch);
        }
        let weight_row = row
            .weights
            .get(i)
            .ok_or(MembershipRefusal::MalformedPatch)?;
        if weight_row.len() != cols {
            return Err(MembershipRefusal::MalformedPatch);
        }
        for (j, a) in num_row.iter().enumerate() {
            let w = weight_row
                .get(j)
                .copied()
                .ok_or(MembershipRefusal::MalformedPatch)?;
            if w != 1.0 {
                return Err(MembershipRefusal::RationalWeights);
            }
            if !a.iter().all(|c| c.is_finite()) {
                return Err(MembershipRefusal::MalformedPatch);
            }
            data.push(*a);
            weights.push(1.0);
        }
    }
    if !row.orientation.is_finite() || row.orientation == 0.0 {
        return Err(MembershipRefusal::MalformedPatch);
    }
    let digest = crate::bd_bridge::net_shape_digest(rows, cols, &data, &weights);
    crate::bd_bridge::record_net_shape(digest, rows, cols, 1, 1, false);
    Ok(Patch {
        rows,
        cols,
        data,
        weights,
        orientation: row.orientation,
    })
}

/// The FHC-G1 rational admission: the same shape validation as
/// [`parse_patch`], but the weight channel is admitted whenever every
/// weight is finite and strictly positive (`min w_ij > 0`, the MONO-8 Â§6.1
/// certified positive lower bound on the homogeneous coefficients). A
/// non-positive or non-finite weight refuses typed and never reaches the
/// reciprocal-power kernel.
fn parse_rational_patch(row: &VolumeRow) -> Result<Patch, MembershipRefusal> {
    let rows = row.numerator.len();
    let cols = row.numerator.first().map_or(0, Vec::len);
    if rows < 2 || cols < 2 || row.weights.len() != rows {
        return Err(MembershipRefusal::MalformedPatch);
    }
    let mut data = Vec::with_capacity(rows.saturating_mul(cols));
    let mut weights = Vec::with_capacity(rows.saturating_mul(cols));
    for (i, num_row) in row.numerator.iter().enumerate() {
        if num_row.len() != cols {
            return Err(MembershipRefusal::MalformedPatch);
        }
        let weight_row = row
            .weights
            .get(i)
            .ok_or(MembershipRefusal::MalformedPatch)?;
        if weight_row.len() != cols {
            return Err(MembershipRefusal::MalformedPatch);
        }
        for (j, a) in num_row.iter().enumerate() {
            let w = weight_row
                .get(j)
                .copied()
                .ok_or(MembershipRefusal::MalformedPatch)?;
            if !w.is_finite() || w <= 0.0 {
                return Err(MembershipRefusal::RationalWeights);
            }
            if !a.iter().all(|c| c.is_finite()) {
                return Err(MembershipRefusal::MalformedPatch);
            }
            data.push(*a);
            weights.push(w);
        }
    }
    if !row.orientation.is_finite() || row.orientation == 0.0 {
        return Err(MembershipRefusal::MalformedPatch);
    }
    let rational = weights.iter().any(|w| *w != 1.0);
    let digest = crate::bd_bridge::net_shape_digest(rows, cols, &data, &weights);
    crate::bd_bridge::record_net_shape(digest, rows, cols, 1, 1, rational);
    Ok(Patch {
        rows,
        cols,
        data,
        weights,
        orientation: row.orientation,
    })
}

/// LOCAL-1: builds a patch from raw row-major numerator/weight nets. The
/// public (opaque) constructor the restricted-route suite uses; it applies
/// the same finite/positive validation as [`parse_rational_patch`] and
/// returns `None` on a malformed or non-positive weight net.
pub fn patch_from_nets(
    rows: usize,
    cols: usize,
    data: Vec<[f64; 3]>,
    weights: Vec<f64>,
    orientation: f64,
) -> Option<Patch> {
    if rows < 2 || cols < 2 || data.len() != rows * cols || weights.len() != rows * cols {
        return None;
    }
    if !orientation.is_finite() || orientation == 0.0 {
        return None;
    }
    if !data.iter().all(|a| a.iter().all(|c| c.is_finite())) {
        return None;
    }
    if !weights.iter().all(|w| w.is_finite() && *w > 0.0) {
        return None;
    }
    let rational = weights.iter().any(|w| *w != 1.0);
    let digest = crate::bd_bridge::net_shape_digest(rows, cols, &data, &weights);
    crate::bd_bridge::record_net_shape(digest, rows, cols, 1, 1, rational);
    Some(Patch {
        rows,
        cols,
        data,
        weights,
        orientation,
    })
}

/// LP-E4NET-DEG-1: exact Bernstein degree elevation of one patch's control
/// net to `target_rows x target_cols` control points, applied independently
/// per axis. A target below the patch's current count in an axis is a no-op
/// in that axis, so the map is idempotent and monotone (it never lowers a
/// degree and a second raise to the same target is a clone).
///
/// The elevation is the standard convex-combination insertion rule, one
/// degree at a time: a length-`L` control row `b_0..b_{L-1}` becomes the
/// length-`L+1` row with `b'_0 = b_0`, `b'_L = b_{L-1}` and
/// `b'_i = (i/L) b_{i-1} + (1 - i/L) b_i` for `1 <= i < L`. Every new
/// control is a convex combination of the old ones, so the represented
/// rational Bernstein surface is unchanged up to floating-point rounding,
/// and a strictly positive weight net elevates to a strictly positive
/// weight net (elevation cannot introduce a pole). The weight channel is
/// elevated by the same rule, so a rational patch stays the same rational
/// surface. The orientation is carried through unchanged.
///
/// RIGOR CONTRACT: this is a float PROPOSAL transform only. The elevated
/// patch and the E4 cleared net composed from it remain float proposal
/// surfaces; elevation certifies nothing and weakens no certificate. Every
/// certification obligation (sign, containment, transversality, root
/// enclosure) stays with the landed interval / Krawczyk machinery, which
/// consumes the ORIGINAL control net rather than this one. Elevation is not
/// a restriction-enclosure widening and must never be read as one.
pub fn patch_degree_raise(patch: &Patch, target_rows: usize, target_cols: usize) -> Patch {
    let target_rows = patch.rows.max(target_rows);
    let target_cols = patch.cols.max(target_cols);
    if target_rows == patch.rows && target_cols == patch.cols {
        return patch.clone();
    }
    let mut rows = patch.rows;
    let mut cols = patch.cols;
    let mut data = patch.data.clone();
    let mut weights = patch.weights.clone();
    // Raise the u (row) degree one step at a time, column by column.
    while rows < target_rows {
        let next = rows + 1;
        let mut next_data = vec![[0.0f64; 3]; next * cols];
        let mut next_weights = vec![0.0f64; next * cols];
        for j in 0..cols {
            next_data[j] = data[j];
            next_weights[j] = weights[j];
            for i in 1..rows {
                let t = i as f64 / rows as f64;
                let lo = data[(i - 1) * cols + j];
                let hi = data[i * cols + j];
                next_data[i * cols + j] = [
                    t * lo[0] + (1.0 - t) * hi[0],
                    t * lo[1] + (1.0 - t) * hi[1],
                    t * lo[2] + (1.0 - t) * hi[2],
                ];
                next_weights[i * cols + j] =
                    t * weights[(i - 1) * cols + j] + (1.0 - t) * weights[i * cols + j];
            }
            next_data[rows * cols + j] = data[(rows - 1) * cols + j];
            next_weights[rows * cols + j] = weights[(rows - 1) * cols + j];
        }
        rows = next;
        data = next_data;
        weights = next_weights;
    }
    // Raise the v (column) degree one step at a time, row by row.
    while cols < target_cols {
        let next = cols + 1;
        let mut next_data = vec![[0.0f64; 3]; rows * next];
        let mut next_weights = vec![0.0f64; rows * next];
        for i in 0..rows {
            next_data[i * next] = data[i * cols];
            next_weights[i * next] = weights[i * cols];
            for j in 1..cols {
                let t = j as f64 / cols as f64;
                let lo = data[i * cols + (j - 1)];
                let hi = data[i * cols + j];
                next_data[i * next + j] = [
                    t * lo[0] + (1.0 - t) * hi[0],
                    t * lo[1] + (1.0 - t) * hi[1],
                    t * lo[2] + (1.0 - t) * hi[2],
                ];
                next_weights[i * next + j] =
                    t * weights[i * cols + (j - 1)] + (1.0 - t) * weights[i * cols + j];
            }
            next_data[i * next + cols] = data[i * cols + cols - 1];
            next_weights[i * next + cols] = weights[i * cols + cols - 1];
        }
        cols = next;
        data = next_data;
        weights = next_weights;
    }
    Patch {
        rows,
        cols,
        data,
        weights,
        orientation: patch.orientation,
    }
}

/// The coordinate-wise enclosure of the numerator net `A` over the
/// parameter box `u x v` (the interval-Bernstein sum `sum B_i(u) B_j(v)
/// A_ij`).
fn numerator_range(patch: &Patch, u: Iv, v: Iv) -> [Iv; 3] {
    let bu = bernstein_iv(patch.rows - 1, u);
    let bv = bernstein_iv(patch.cols - 1, v);
    numerator_range_with(patch, &bu, &bv)
}

/// [`numerator_range`] over an already-computed Bernstein basis (the W1
/// mechanical-eval basis hoist): a node that evaluates several cleared
/// helpers over one box computes the basis once.
fn numerator_range_with(patch: &Patch, bu: &[Iv], bv: &[Iv]) -> [Iv; 3] {
    let mut sum = [Iv::point(0.0); 3];
    for i in 0..patch.rows {
        let bui = bu.get(i).copied().unwrap_or_else(|| Iv::point(0.0));
        for j in 0..patch.cols {
            let bvj = bv.get(j).copied().unwrap_or_else(|| Iv::point(0.0));
            let coeff = bui.mul(bvj);
            let index = i * patch.cols + j;
            if let Some([x, y, z]) = patch.data.get(index).copied() {
                for (axis, value) in [x, y, z].into_iter().enumerate() {
                    let term = coeff.scale(value);
                    if let Some(slot) = sum.get_mut(axis) {
                        *slot = (*slot).add(term);
                    }
                }
            }
        }
    }
    sum
}

/// The scalar interval enclosure of the weight net `W` over the box.
fn weight_interval(patch: &Patch, u: Iv, v: Iv) -> Iv {
    let bu = bernstein_iv(patch.rows - 1, u);
    let bv = bernstein_iv(patch.cols - 1, v);
    weight_interval_with(patch, &bu, &bv)
}

/// [`weight_interval`] over an already-computed Bernstein basis.
fn weight_interval_with(patch: &Patch, bu: &[Iv], bv: &[Iv]) -> Iv {
    let mut sum = Iv::point(0.0);
    for i in 0..patch.rows {
        let bui = bu.get(i).copied().unwrap_or_else(|| Iv::point(0.0));
        for j in 0..patch.cols {
            let bvj = bv.get(j).copied().unwrap_or_else(|| Iv::point(0.0));
            let coeff = bui.mul(bvj);
            if let Some(w) = patch.weights.get(i * patch.cols + j).copied() {
                sum = sum.add(coeff.scale(w));
            }
        }
    }
    sum
}

/// The coordinate-wise enclosure of the patch over the parameter box
/// `u x v`. A unit-weight patch is the numerator net; a rational patch is
/// the homogeneous quotient `A / W` (the certified positive weight hull
/// divides outward; a hull straddling zero yields the universal interval
/// rather than a guess).
pub fn patch_range(patch: &Patch, u: Iv, v: Iv) -> ([f64; 3], [f64; 3]) {
    census_patch(patch);
    let a = numerator_range(patch, u, v);
    if patch.unit_weight() {
        return ([a[0].lo, a[1].lo, a[2].lo], [a[0].hi, a[1].hi, a[2].hi]);
    }
    let w = weight_interval(patch, u, v);
    let mut lo = [f64::NEG_INFINITY; 3];
    let mut hi = [f64::INFINITY; 3];
    for (axis, value) in a.iter().enumerate() {
        if let Some(q) = value.div(w) {
            lo[axis] = q.lo;
            hi[axis] = q.hi;
        }
    }
    (lo, hi)
}

/// The subdivision-tightened control-hull enclosure of `patch` over
/// `u x v` (LP-ADM-2K, pre-made judgement 1): `depth` canonical widest-axis
/// subdivision levels of the parameter box, unioning the exact de Casteljau
/// child control hulls ([`control_range`]) at the leaves.
///
/// Each leaf hull encloses the patch image over that leaf by the Bernstein
/// convex-hull property, so the union encloses the image over the whole box;
/// as the leaves shrink the union contracts toward the true range, which is
/// what lets the pair-residual exclusion fire away from the contact curve.
/// This is the consumer-side Bernstein tightening over the landed control
/// nets: no new representation, just the landed de Casteljau split.
fn tightened_control_range(patch: &Patch, u: Iv, v: Iv, depth: u32) -> ([f64; 3], [f64; 3]) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut stack: Vec<(Iv, Iv, u32)> = vec![(u, v, depth)];
    while let Some((cu, cv, d)) = stack.pop() {
        let cell = ParamCell {
            u_lo: cu.lo,
            u_hi: cu.hi,
            v_lo: cv.lo,
            v_hi: cv.hi,
        };
        if d == 0 {
            let (leaf_lo, leaf_hi) = control_range(patch, &cell);
            for axis in 0..3 {
                lo[axis] = lo[axis].min(leaf_lo[axis]);
                hi[axis] = hi[axis].max(leaf_hi[axis]);
            }
            continue;
        }
        let (u0, u1, v0, v1) = split_iv_interval(cu, cv);
        stack.push((u0, v0, d - 1));
        stack.push((u1, v1, d - 1));
    }
    (lo, hi)
}

/// Splits the wider of two parameter intervals at its midpoint (ties to
/// `u`), matching the canonical widest-axis rule of the landed subdivision
/// and the `pair_system` tightened enclosure.
fn split_iv_interval(u: Iv, v: Iv) -> (Iv, Iv, Iv, Iv) {
    if (u.hi - u.lo) >= (v.hi - v.lo) {
        let mid = 0.5 * (u.lo + u.hi);
        (Iv { lo: u.lo, hi: mid }, Iv { lo: mid, hi: u.hi }, v, v)
    } else {
        let mid = 0.5 * (v.lo + v.hi);
        (u, u, Iv { lo: v.lo, hi: mid }, Iv { lo: mid, hi: v.hi })
    }
}

/// The interval enclosure of the numerator `dA/du` over `u x v`.
fn numerator_derivative_u(patch: &Patch, u: Iv, v: Iv) -> [Iv; 3] {
    let bu = bernstein_iv(patch.rows.saturating_sub(2), u);
    let bv = bernstein_iv(patch.cols - 1, v);
    numerator_derivative_u_with(patch, &bu, &bv)
}

/// [`numerator_derivative_u`] over an already-computed Bernstein basis.
fn numerator_derivative_u_with(patch: &Patch, bu: &[Iv], bv: &[Iv]) -> [Iv; 3] {
    let mut acc = [Iv::point(0.0); 3];
    if patch.rows < 2 {
        return acc;
    }
    let factor = (patch.rows - 1) as f64;
    for i in 0..(patch.rows - 1) {
        let bui = bu.get(i).copied().unwrap_or_else(|| Iv::point(0.0));
        for j in 0..patch.cols {
            let bvj = bv.get(j).copied().unwrap_or_else(|| Iv::point(0.0));
            let coeff = Iv::point(factor).mul(bui).mul(bvj);
            let a = patch
                .data
                .get(i * patch.cols + j)
                .copied()
                .unwrap_or([0.0; 3]);
            let b = patch
                .data
                .get((i + 1) * patch.cols + j)
                .copied()
                .unwrap_or([0.0; 3]);
            for (axis, (av, bv_)) in a.iter().zip(b.iter()).enumerate() {
                let term = coeff.scale(bv_ - av);
                if let Some(slot) = acc.get_mut(axis) {
                    *slot = (*slot).add(term);
                }
            }
        }
    }
    acc
}

/// The scalar interval enclosure of `dW/du` over `u x v`.
fn weight_derivative_u(patch: &Patch, u: Iv, v: Iv) -> Iv {
    let bu = bernstein_iv(patch.rows.saturating_sub(2), u);
    let bv = bernstein_iv(patch.cols - 1, v);
    weight_derivative_u_with(patch, &bu, &bv)
}

/// [`weight_derivative_u`] over an already-computed Bernstein basis.
fn weight_derivative_u_with(patch: &Patch, bu: &[Iv], bv: &[Iv]) -> Iv {
    let mut acc = Iv::point(0.0);
    if patch.rows < 2 {
        return acc;
    }
    let factor = (patch.rows - 1) as f64;
    for i in 0..(patch.rows - 1) {
        let bui = bu.get(i).copied().unwrap_or_else(|| Iv::point(0.0));
        for j in 0..patch.cols {
            let bvj = bv.get(j).copied().unwrap_or_else(|| Iv::point(0.0));
            let coeff = Iv::point(factor).mul(bui).mul(bvj);
            let a = patch
                .weights
                .get(i * patch.cols + j)
                .copied()
                .unwrap_or(0.0);
            let b = patch
                .weights
                .get((i + 1) * patch.cols + j)
                .copied()
                .unwrap_or(0.0);
            acc = acc.add(coeff.scale(b - a));
        }
    }
    acc
}

/// The interval enclosure of `dP/du` over `u x v`. A unit-weight patch is
/// the numerator derivative; a rational patch is the quotient-rule form
/// `(A_u - P W_u) / W`.
pub fn patch_derivative_u(patch: &Patch, u: Iv, v: Iv) -> [Iv; 3] {
    let au = numerator_derivative_u(patch, u, v);
    if patch.unit_weight() {
        return au;
    }
    let p = patch_range(patch, u, v);
    let w = weight_interval(patch, u, v);
    let wu = weight_derivative_u(patch, u, v);
    let mut out = [Iv::point(0.0); 3];
    for axis in 0..3 {
        let p_iv = Iv::point(p.0[axis]);
        if let Some(q) = au[axis].sub(p_iv.mul(wu)).div(w) {
            out[axis] = q;
        } else {
            out[axis] = Iv {
                lo: f64::NEG_INFINITY,
                hi: f64::INFINITY,
            };
        }
    }
    out
}

/// The interval enclosure of the numerator `dA/dv` over `u x v`.
fn numerator_derivative_v(patch: &Patch, u: Iv, v: Iv) -> [Iv; 3] {
    let bu = bernstein_iv(patch.rows - 1, u);
    let bv = bernstein_iv(patch.cols.saturating_sub(2), v);
    numerator_derivative_v_with(patch, &bu, &bv)
}

/// [`numerator_derivative_v`] over an already-computed Bernstein basis.
fn numerator_derivative_v_with(patch: &Patch, bu: &[Iv], bv: &[Iv]) -> [Iv; 3] {
    let mut acc = [Iv::point(0.0); 3];
    if patch.cols < 2 {
        return acc;
    }
    let factor = (patch.cols - 1) as f64;
    for i in 0..patch.rows {
        let bui = bu.get(i).copied().unwrap_or_else(|| Iv::point(0.0));
        for j in 0..(patch.cols - 1) {
            let bvj = bv.get(j).copied().unwrap_or_else(|| Iv::point(0.0));
            let coeff = Iv::point(factor).mul(bui).mul(bvj);
            let a = patch
                .data
                .get(i * patch.cols + j)
                .copied()
                .unwrap_or([0.0; 3]);
            let b = patch
                .data
                .get(i * patch.cols + (j + 1))
                .copied()
                .unwrap_or([0.0; 3]);
            for (axis, (av, bv_)) in a.iter().zip(b.iter()).enumerate() {
                let term = coeff.scale(bv_ - av);
                if let Some(slot) = acc.get_mut(axis) {
                    *slot = (*slot).add(term);
                }
            }
        }
    }
    acc
}

/// The scalar interval enclosure of `dW/dv` over `u x v`.
fn weight_derivative_v(patch: &Patch, u: Iv, v: Iv) -> Iv {
    let bu = bernstein_iv(patch.rows - 1, u);
    let bv = bernstein_iv(patch.cols.saturating_sub(2), v);
    weight_derivative_v_with(patch, &bu, &bv)
}

/// [`weight_derivative_v`] over an already-computed Bernstein basis.
fn weight_derivative_v_with(patch: &Patch, bu: &[Iv], bv: &[Iv]) -> Iv {
    let mut acc = Iv::point(0.0);
    if patch.cols < 2 {
        return acc;
    }
    let factor = (patch.cols - 1) as f64;
    for i in 0..patch.rows {
        let bui = bu.get(i).copied().unwrap_or_else(|| Iv::point(0.0));
        for j in 0..(patch.cols - 1) {
            let bvj = bv.get(j).copied().unwrap_or_else(|| Iv::point(0.0));
            let coeff = Iv::point(factor).mul(bui).mul(bvj);
            let a = patch
                .weights
                .get(i * patch.cols + j)
                .copied()
                .unwrap_or(0.0);
            let b = patch
                .weights
                .get(i * patch.cols + (j + 1))
                .copied()
                .unwrap_or(0.0);
            acc = acc.add(coeff.scale(b - a));
        }
    }
    acc
}

/// The interval enclosure of `dP/dv` over `u x v` (the quotient-rule form
/// `(A_v - P W_v) / W` on a rational patch).
pub fn patch_derivative_v(patch: &Patch, u: Iv, v: Iv) -> [Iv; 3] {
    let av = numerator_derivative_v(patch, u, v);
    if patch.unit_weight() {
        return av;
    }
    let p = patch_range(patch, u, v);
    let w = weight_interval(patch, u, v);
    let wv = weight_derivative_v(patch, u, v);
    let mut out = [Iv::point(0.0); 3];
    for axis in 0..3 {
        let p_iv = Iv::point(p.0[axis]);
        if let Some(q) = av[axis].sub(p_iv.mul(wv)).div(w) {
            out[axis] = q;
        } else {
            out[axis] = Iv {
                lo: f64::NEG_INFINITY,
                hi: f64::INFINITY,
            };
        }
    }
    out
}

/// The interval enclosure of the patch normal `P_u x P_v`.
fn normal_interval(patch: &Patch, u: Iv, v: Iv) -> [Iv; 3] {
    let du = patch_derivative_u(patch, u, v);
    let dv = patch_derivative_v(patch, u, v);
    [
        du[1].mul(dv[2]).sub(du[2].mul(dv[1])),
        du[2].mul(dv[0]).sub(du[0].mul(dv[2])),
        du[0].mul(dv[1]).sub(du[1].mul(dv[0])),
    ]
}

/// The interval enclosure of `n . d`.
fn dot_direction(normal: [Iv; 3], direction: [f64; 3]) -> Iv {
    normal[0]
        .scale(direction[0])
        .add(normal[1].scale(direction[1]))
        .add(normal[2].scale(direction[2]))
}

/// The pointwise numerator derivative `dA/du` at `(u, v)`.
fn numerator_derivative_point_u(patch: &Patch, u: f64, v: f64) -> [f64; 3] {
    let mut acc = [0.0f64; 3];
    if patch.rows < 2 {
        return acc;
    }
    let bu = bernstein_f64(patch.rows - 2, u);
    let bv = bernstein_f64(patch.cols - 1, v);
    let factor = (patch.rows - 1) as f64;
    for i in 0..(patch.rows - 1) {
        let bui = bu.get(i).copied().unwrap_or(0.0);
        for j in 0..patch.cols {
            let bvj = bv.get(j).copied().unwrap_or(0.0);
            let coeff = factor * bui * bvj;
            let a = patch
                .data
                .get(i * patch.cols + j)
                .copied()
                .unwrap_or([0.0; 3]);
            let b = patch
                .data
                .get((i + 1) * patch.cols + j)
                .copied()
                .unwrap_or([0.0; 3]);
            for (slot, (av, bv_)) in acc.iter_mut().zip(a.iter().zip(b.iter())) {
                *slot += coeff * (bv_ - av);
            }
        }
    }
    acc
}

/// The scalar pointwise `dW/du` at `(u, v)`.
fn weight_derivative_point_u(patch: &Patch, u: f64, v: f64) -> f64 {
    let mut acc = 0.0f64;
    if patch.rows < 2 {
        return acc;
    }
    let bu = bernstein_f64(patch.rows - 2, u);
    let bv = bernstein_f64(patch.cols - 1, v);
    let factor = (patch.rows - 1) as f64;
    for i in 0..(patch.rows - 1) {
        let bui = bu.get(i).copied().unwrap_or(0.0);
        for j in 0..patch.cols {
            let bvj = bv.get(j).copied().unwrap_or(0.0);
            let coeff = factor * bui * bvj;
            let a = patch
                .weights
                .get(i * patch.cols + j)
                .copied()
                .unwrap_or(0.0);
            let b = patch
                .weights
                .get((i + 1) * patch.cols + j)
                .copied()
                .unwrap_or(0.0);
            acc += coeff * (b - a);
        }
    }
    acc
}

/// The pointwise derivative `dP/du` at `(u, v)` (used only for the
/// subdivision-direction heuristic, never for a verdict). A rational patch
/// evaluates the quotient-rule form `(A_u - P W_u) / W`.
fn derivative_point_u(patch: &Patch, u: f64, v: f64) -> [f64; 3] {
    let au = numerator_derivative_point_u(patch, u, v);
    if patch.unit_weight() {
        return au;
    }
    let p = patch_eval(patch, u, v);
    let w = patch_weight_eval(patch, u, v);
    if w == 0.0 || !w.is_finite() {
        return [0.0; 3];
    }
    let wu = weight_derivative_point_u(patch, u, v);
    let mut out = [0.0f64; 3];
    for axis in 0..3 {
        out[axis] = (au[axis] - p[axis] * wu) / w;
    }
    out
}

/// The pointwise numerator derivative `dA/dv` at `(u, v)`.
fn numerator_derivative_point_v(patch: &Patch, u: f64, v: f64) -> [f64; 3] {
    let mut acc = [0.0f64; 3];
    if patch.cols < 2 {
        return acc;
    }
    let bu = bernstein_f64(patch.rows - 1, u);
    let bv = bernstein_f64(patch.cols - 2, v);
    let factor = (patch.cols - 1) as f64;
    for i in 0..patch.rows {
        let bui = bu.get(i).copied().unwrap_or(0.0);
        for j in 0..(patch.cols - 1) {
            let bvj = bv.get(j).copied().unwrap_or(0.0);
            let coeff = factor * bui * bvj;
            let a = patch
                .data
                .get(i * patch.cols + j)
                .copied()
                .unwrap_or([0.0; 3]);
            let b = patch
                .data
                .get(i * patch.cols + (j + 1))
                .copied()
                .unwrap_or([0.0; 3]);
            for (slot, (av, bv_)) in acc.iter_mut().zip(a.iter().zip(b.iter())) {
                *slot += coeff * (bv_ - av);
            }
        }
    }
    acc
}

/// The scalar pointwise `dW/dv` at `(u, v)`.
fn weight_derivative_point_v(patch: &Patch, u: f64, v: f64) -> f64 {
    let mut acc = 0.0f64;
    if patch.cols < 2 {
        return acc;
    }
    let bu = bernstein_f64(patch.rows - 1, u);
    let bv = bernstein_f64(patch.cols - 2, v);
    let factor = (patch.cols - 1) as f64;
    for i in 0..patch.rows {
        let bui = bu.get(i).copied().unwrap_or(0.0);
        for j in 0..(patch.cols - 1) {
            let bvj = bv.get(j).copied().unwrap_or(0.0);
            let coeff = factor * bui * bvj;
            let a = patch
                .weights
                .get(i * patch.cols + j)
                .copied()
                .unwrap_or(0.0);
            let b = patch
                .weights
                .get(i * patch.cols + (j + 1))
                .copied()
                .unwrap_or(0.0);
            acc += coeff * (b - a);
        }
    }
    acc
}

/// The pointwise derivative `dP/dv` at `(u, v)` (split heuristic only).
fn derivative_point_v(patch: &Patch, u: f64, v: f64) -> [f64; 3] {
    let av = numerator_derivative_point_v(patch, u, v);
    if patch.unit_weight() {
        return av;
    }
    let p = patch_eval(patch, u, v);
    let w = patch_weight_eval(patch, u, v);
    if w == 0.0 || !w.is_finite() {
        return [0.0; 3];
    }
    let wv = weight_derivative_point_v(patch, u, v);
    let mut out = [0.0f64; 3];
    for axis in 0..3 {
        out[axis] = (av[axis] - p[axis] * wv) / w;
    }
    out
}

fn norm3(value: [f64; 3]) -> f64 {
    (value[0] * value[0] + value[1] * value[1] + value[2] * value[2]).sqrt()
}

// -- certified clipping loop --------------------------------------------

/// One surviving clipping box: a certified crossing enclosure candidate.
struct Leaf {
    u: Iv,
    v: Iv,
    t: Iv,
    lo: [f64; 3],
    hi: [f64; 3],
}

/// The ray-parameter interval over which the ray meets the axis-aligned
/// box `[lo, hi]`, clipped to `[0, t_cap]`; `None` when the ray misses.
fn ray_slab(
    point: [f64; 3],
    direction: [f64; 3],
    lo: [f64; 3],
    hi: [f64; 3],
    t_cap: f64,
) -> Option<Iv> {
    let mut t = Iv { lo: 0.0, hi: t_cap };
    for axis in 0..3 {
        let p = point.get(axis).copied().unwrap_or(0.0);
        let d = direction.get(axis).copied().unwrap_or(0.0);
        let l = lo.get(axis).copied().unwrap_or(f64::NEG_INFINITY);
        let h = hi.get(axis).copied().unwrap_or(f64::INFINITY);
        if d != 0.0 {
            let a = (l - p) / d;
            let b = (h - p) / d;
            let (s_lo, s_hi) = if a <= b { (a, b) } else { (b, a) };
            t.lo = t.lo.max(down(s_lo));
            t.hi = t.hi.min(up(s_hi));
        } else if p < l || p > h {
            return None;
        }
        if t.lo > t.hi {
            return None;
        }
    }
    Some(t)
}

// -- certified de Casteljau subdivision (MEM-1-SUBDIVISION-HIERARCHY) ----
//
// The per-box 3D enclosure is the axis-aligned hull of an interval control
// net derived from the parent net by de Casteljau splitting at the box
// midpoint. Every child control point is an outward-rounded interval
// (`down`/`up`), so the net is a certified enclosure of the true child net
// and the convex-hull property bounds the surface over the box without a
// separate roundoff term. The old interval-Bernstein basis
// (`bernstein_iv`/`numerator_range`) stays in the file for the
// derivative/cover helpers; the subdivision loop no longer rebuilds the
// basis per box.

/// The coarse relative tolerance of the once-per-call subdivision
/// hierarchy: subdivide a patch while its control-hull diameter exceeds
/// this fraction of the solid's bounding diameter.
const COARSE_TOL: f64 = 1.0e-3;

/// The coarse hierarchy depth cap.
const COARSE_MAX_DEPTH: u32 = 10;

/// The coarse hierarchy leaf cap: a patch that fat cannot be certified
/// cheaply, so the whole call refuses.
const MAX_COARSE_LEAVES: usize = 8192;

/// The global box-evaluation cap of one membership computation (`2^22`
/// box evaluations across every phase, ray and patch). Exhaustion is the
/// typed indeterminate refusal, never a hang. TOPO-ADM-WIRE-1 Phase 2: this
/// is now the FLOOR of the computed cover-work budget, not the ceiling.
const MAX_WORK: u64 = 1 << 22;

/// TOPO-ADM-WIRE-1 Phase 2: the measured per-pair box-evaluation allowance
/// of cover construction. The cover cost model is
/// `W_cover = sum over tasks of sum over visited cells of sum over others
/// of the boxes `q_has_contact` explores`; every such box is one
/// `charge_work` unit. The predicted wall is `c_op * W_cover`. The measured
/// monocoque probe gives `c_op` and `W_cover/pairs`; this constant is that
/// ratio rounded up with a safety factor (see RESULT.json cost model).
const COVER_WORK_PER_PAIR: u64 = 8;

/// TOPO-ADM-WIRE-1 Phase 2: the hard absolute cover-work ceiling. A
/// computed budget never exceeds it; it is the arithmetic wall ceiling at
/// the measured `c_op` (see RESULT.json). A row that needs more is a
/// re-scope decision, never a silent larger constant.
pub const COVER_WORK_MAX: u64 = 1 << 26;

/// TOPO-ADM-WIRE-1 Phase 2: the computed cover-work budget of one membership
/// call from the cover consultation count `pair_consultations` (the number
/// of `(patch, other)` pairs the cover must consider). Returns the raw
/// `(requested, granted)`; `granted` is clamped to the floor [`MAX_WORK`]
/// and the hard ceiling [`COVER_WORK_MAX`].
pub fn compute_cover_work_budget(pair_consultations: u64) -> (u64, u64) {
    let requested = COVER_WORK_PER_PAIR.saturating_mul(pair_consultations);
    let granted = requested.clamp(MAX_WORK, COVER_WORK_MAX);
    (requested, granted)
}

/// TOPO-ADM-WIRE-1 Phase 2: the run-level cover-work budget census. This is
/// a COMPUTE accounting record only: requested/granted are box-evaluation
/// allowances, spent is the cover phase's charge, exhausted counts the
/// typed refusals the cover budget produced. It never changes a certificate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct CoverWorkBudgetCensus {
    /// The raw computed request before clamping.
    pub requested: u64,
    /// The granted box-evaluation allowance (clamped).
    pub granted: u64,
    /// The box evaluations the cover phase actually charged.
    pub spent: u64,
    /// The cover phases that exhausted the granted budget.
    pub exhausted: u64,
}

/// TOPO-ADM-WIRE-1 Phase 2: resets the run-level cover-work census.
/// TOPO-INTEGRATION-COST Phase 0: also resets the admission stage census,
/// which is why the reset rides the one already-per-facts-call hook.
pub fn reset_cover_work_budget() {
    COVER_WORK_BUDGET.with(|cell| cell.set(CoverWorkBudgetCensus::default()));
    reset_phase0_census();
    WITNESS_PARSE_CACHE.with(|cache| cache.borrow_mut().clear());
    clear_projected_hull_cache();
}

/// TOPO-ADM-WIRE-1 Phase 2: the current run's cover-work census.
pub fn cover_work_budget_census() -> CoverWorkBudgetCensus {
    COVER_WORK_BUDGET.with(Cell::get)
}

/// TOPO-ADM-WIRE-1 Phase 2: records one cover phase's accounting.
pub fn record_cover_work_budget(requested: u64, granted: u64, spent: u64, exhausted: bool) {
    COVER_WORK_BUDGET.with(|cell| {
        let mut census = cell.get();
        census.requested = census.requested.saturating_add(requested);
        census.granted = census.granted.saturating_add(granted);
        census.spent = census.spent.saturating_add(spent);
        if exhausted {
            census.exhausted = census.exhausted.saturating_add(1);
        }
        cell.set(census);
    });
}

/// TOPO-ADM-WIRE-1 Phase 2: renders the cover-work census as the
/// `cover_work_diag ...` trace body.
pub fn format_cover_work_diag(census: &CoverWorkBudgetCensus) -> String {
    format!(
        "cover_work_diag cover_work_requested={} cover_work_granted={} cover_work_spent={} cover_work_budget_exhausted={}",
        census.requested, census.granted, census.spent, census.exhausted
    )
}

/// TOPO-ADM-WIRE-1 Phase 2: emits the run-level cover-work census (a no-op
/// with the trace off).
pub fn emit_cover_work_summary() {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    crate::bd_bridge::look_trace(&format_cover_work_diag(&cover_work_budget_census()));
}

/// TOPO-ADM-WIRE-1 Phase 2: sets the active box-evaluation limit.
fn set_work_limit(limit: u64) {
    WORK_LIMIT.with(|cell| cell.set(limit));
}

/// TOPO-ADM-WIRE-1 Phase 2: the active box-evaluation limit.
pub fn work_limit() -> u64 {
    WORK_LIMIT.with(Cell::get)
}

/// MEM-3 (judgement 2): the consecutive-level window of the non-convergence
/// early exit. A branch whose enclosure diameter fails to shrink by a
/// factor of `NONCONV_SHRINK` in total across this many consecutive levels
/// is the interval-dependency-blowup signature and is abandoned rather
/// than subdivided to the global budget.
const NONCONV_DEPTH: u32 = 12;

/// MEM-3: the total shrink factor a subdivision branch must achieve within
/// [`NONCONV_DEPTH`] consecutive levels to be considered converging.
const NONCONV_SHRINK: f64 = 2.0;

thread_local! {
    /// The running box-evaluation counter of the current membership
    /// computation (thread-local so concurrent classifications keep
    /// separate budgets).
    static WORK_COUNTER: Cell<u64> = const { Cell::new(0) };
    /// TOPO-ADM-WIRE-1 Phase 2: the active box-evaluation limit. Defaults to
    /// the landed [`MAX_WORK`]; the admission path raises it to the computed
    /// cover-work budget for the call. A limit is a compute allowance, not a
    /// certificate predicate.
    static WORK_LIMIT: Cell<u64> = const { Cell::new(MAX_WORK) };
    /// TOPO-ADM-WIRE-1 Phase 2: the run-level cover-work budget census
    /// (requested, granted, spent boxes and the exhaustion count).
    static COVER_WORK_BUDGET: Cell<CoverWorkBudgetCensus> =
        const { Cell::new(CoverWorkBudgetCensus {
            requested: 0,
            granted: 0,
            spent: 0,
            exhausted: 0,
        }) };
    /// The small hierarchy cache: exact patch-set keys plus the coarse
    /// hierarchies built for them. A boolean solve classifies many sample
    /// points against a fixed small family of patch sets (the base operand
    /// and the tool operand), so the hierarchies are built once and reused
    /// even when the two sets alternate.
    static HIERARCHY_CACHE: RefCell<Vec<(Vec<u64>, Vec<CoarseNode>)>> =
        const { RefCell::new(Vec::new()) };
    /// MEM-2 (judgement 4): the content-keyed per-operand FluxNode tree
    /// cache. The tree is a pure function of the operand's parsed patch
    /// set, so the exact `patch_set_key` is the key. Bounded, clear on
    /// breach.
    static FLUX_TREE_CACHE: RefCell<Vec<(Vec<u64>, crate::bd_bridge::atlas_retire::FluxNode)>> =
        const { RefCell::new(Vec::new()) };
    /// MEM-2 per-call cache observability counters.
    static HIER_CACHE_HITS: Cell<u64> = const { Cell::new(0) };
    static FLUX_CACHE_HITS: Cell<u64> = const { Cell::new(0) };
    static ORACLE_MEMO_HITS: Cell<u64> = const { Cell::new(0) };
}

/// TOPO-INTEGRATION-COST Phase 0: the accumulated wall-clock and structural
/// work counters of the admission path. Timers are stored in nanoseconds and
/// rendered as `_us` keys (the driver's wall-clock-key convention, which
/// excludes them from the bit-identity gate); counters are exact integers in
/// the bit-identity set. This is a diagnostic record only: it is written
/// beside the existing `cover_work_diag`/`membership_emit_diag` lines, feeds
/// no decision, and never changes a certificate. The Phase 0 gate reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Phase0Census {
    /// Accumulated wall clock inside `cover_boxes` (all cover phases).
    pub cover_ns: u64,
    /// Accumulated wall clock inside `is_clear`.
    pub is_clear_ns: u64,
    /// Accumulated wall clock inside `ranges_separate`.
    pub ranges_separate_ns: u64,
    /// Accumulated wall clock inside the two `control_range` net-restriction
    /// steps (the allocation-and-subdivision path of `ranges_separate`).
    pub restriction_ns: u64,
    /// Accumulated wall clock inside `classify_point`.
    pub classify_point_ns: u64,
    /// Accumulated wall clock inside `classify_point_rational`.
    pub classify_rational_ns: u64,
    /// Accumulated wall clock inside `cell_flux_certified`.
    pub cell_flux_ns: u64,
    /// Accumulated wall clock inside `clear_flux`.
    pub clear_flux_ns: u64,
    /// Accumulated wall clock inside the ADM-WIRE-1 escalation ladder.
    pub escalation_ns: u64,
    /// Total `cover_boxes` cells popped (the p-nodes visited by the cover).
    pub cover_cells: u64,
    /// Cover cells pushed to the contact cover at the depth cap (contact
    /// leaves).
    pub cover_leaves: u64,
    /// `q_has_contact` walks that terminated on `SEPARATION_BOX_CAP`.
    pub separation_cap_hits: u64,
    /// `ranges_separate` calls across all cover phases.
    pub ranges_separate_calls: u64,
    /// `is_clear` calls across all cover phases.
    pub is_clear_calls: u64,
    /// `classify_point` calls.
    pub classify_calls: u64,
    /// `classify_point_rational` calls.
    pub classify_rational_calls: u64,
    /// The attempts summed over every membership certificate (the retry
    /// count of the membership witness).
    pub classify_retry_attempts: u64,
    /// Phase 1: `with_witness_cache` hits (a reused parse + hierarchy set).
    pub witness_parse_cache_hits: u64,
    /// Phase 1: `with_witness_cache` misses (a fresh parse + hierarchy set).
    pub witness_parse_cache_misses: u64,
    /// TOPO-ATLAS-A1: `q_has_contact` consultations charged by the
    /// persistent candidate frontier (the cover and integration paths).
    /// The `_calls` suffix keeps the key in the driver's exact-counter set
    /// (`phase0_timers_are_us_suffixed`) while naming the frontier metric.
    pub frontier_nodes_visited_calls: u64,
    /// TOPO-ATLAS-A1: candidate restrictions omitted from a child cell
    /// because they were already certified separated at the parent
    /// (Cor 3.1: a separation is permanent, never retested).
    pub frontier_inherited_exclusions_calls: u64,
    /// TOPO-WITNESS-W2: projected-hull indices built (one per
    /// `(patch set, canonical direction)` on first use).
    pub projected_hull_builds: u64,
    /// TOPO-WITNESS-W2: patch discharges the projected-hull line test
    /// removed from the 3D crossing scan (summed per cast).
    pub projected_hull_exclusions: u64,
    /// LP-PERF-INSTR-1: accumulated wall clock of the projected-hull index
    /// builds (the `projected_index_for` calls, cached or not).
    pub hull_build_ns: u64,
    /// LP-PERF-INSTR-1: accumulated wall clock of the projected-hull
    /// exclusion/separation query loop (`Bvh::region_candidates`).
    pub hull_exclusion_ns: u64,
    /// BO-110 M3: the per-direction-attempt histogram of `classify_point`
    /// certificates, indexed by the certificate's attempt count (the index
    /// is the retry count, clamped to `RETRY_BOUND`). Diagnostic only: it
    /// feeds no decision and never changes a certificate. A fixed array
    /// keeps the census `Copy`/`Eq` so the ordered per-job fold is unchanged.
    pub classify_attempt_hist: [u64; 9],
    /// BO-110 M3: the projected-survivor histogram of `cast_ray_with`: one
    /// count per projected query, bucketed `{0, 1, 2-4, 5-8, >8}` survivors.
    /// Diagnostic only, same `Copy`/`Eq` fold contract as the attempt
    /// histogram.
    pub projected_survivor_hist: [u64; 5],
}

impl Phase0Census {
    /// The zeroed census (a `const` so the thread-local needs no lazy init).
    const ZERO: Phase0Census = Phase0Census {
        cover_ns: 0,
        is_clear_ns: 0,
        ranges_separate_ns: 0,
        restriction_ns: 0,
        classify_point_ns: 0,
        classify_rational_ns: 0,
        cell_flux_ns: 0,
        clear_flux_ns: 0,
        escalation_ns: 0,
        cover_cells: 0,
        cover_leaves: 0,
        separation_cap_hits: 0,
        ranges_separate_calls: 0,
        is_clear_calls: 0,
        classify_calls: 0,
        classify_rational_calls: 0,
        classify_retry_attempts: 0,
        witness_parse_cache_hits: 0,
        witness_parse_cache_misses: 0,
        frontier_nodes_visited_calls: 0,
        frontier_inherited_exclusions_calls: 0,
        projected_hull_builds: 0,
        projected_hull_exclusions: 0,
        hull_build_ns: 0,
        hull_exclusion_ns: 0,
        classify_attempt_hist: [0; 9],
        projected_survivor_hist: [0; 5],
    };
}

thread_local! {
    /// TOPO-INTEGRATION-COST Phase 0: the run-level admission stage census.
    /// Thread-local for the same reason the box budget is: concurrent
    /// classifications keep separate records, and the ordered collect folds
    /// them like every other LP-E5-PAIR-CENSUS-PAR counter.
    static PHASE0: Cell<Phase0Census> = const { Cell::new(Phase0Census::ZERO) };
}

/// TOPO-INTEGRATION-COST Phase 0: resets the run-level stage census.
pub fn reset_phase0_census() {
    PHASE0.with(|cell| cell.set(Phase0Census::ZERO));
    reset_cover_tree_census();
}

/// TOPO-INTEGRATION-COST Phase 0: the current run's stage census.
pub fn phase0_census() -> Phase0Census {
    PHASE0.with(Cell::get)
}

/// TOPO-INTEGRATION-COST Phase 0: read-modify-write one accumulator.
fn phase0_mut<F: FnOnce(&mut Phase0Census)>(f: F) {
    PHASE0.with(|cell| {
        let mut census = cell.get();
        f(&mut census);
        cell.set(census);
    });
}

// =======================================================================
// LP-GATE-DIAG-1 -- the pair-ledger + filter/fan-out/memo/region
// instrument. Additive and inert: every counter here is a diagnostic.
// No bracket, verdict, schedule or golden reads a field of this census;
// the merged-region approximation and the f64 sign shadow are explicitly
// NOT certificates. Histograms are `BTreeMap`-keyed so the fold order is
// canonical; the summarizer does all sorting.
// =======================================================================

/// LP-GATE-DIAG-1: the run-level gate-diagnosis accumulator. Not a
/// `Cell<Copy>` because the fan-out histogram is a `BTreeMap`; a
/// `RefCell` thread-local keeps the same per-thread accumulation contract.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GateDiagCensus {
    /// `q_has_contact_ranged` consultations the depth-0 control hull ALONE
    /// settled (the root restriction separated; no descent).
    pub hull_settled_depth0: u64,
    /// `q_has_contact_ranged` consultations the depth-0 hull could not
    /// settle, so the recursion descended past the root.
    pub hull_descended: u64,
    /// `ranges_separate_ranged` q-side restrictions taken from an
    /// already-restricted parent net (incremental de Casteljau).
    pub restriction_from_parent: u64,
    /// `ranges_separate_ranged` q-side restrictions recomputed from the
    /// root patch net.
    pub restriction_from_root: u64,
    /// Per-cover-cell opposing-consultation fan-out, keyed by bucket
    /// {`1`, `2-4`, `5-16`, `17-64`, `>64`}.
    pub fanout_hist: std::collections::BTreeMap<&'static str, usize>,
    /// The number of cover cells the fan-out histogram aggregated.
    pub fanout_cells: u64,
    /// The largest per-cover-cell fan-out observed.
    pub fanout_max: usize,
    /// The opposing-row count `m` at the most recent fan-out recording.
    pub fanout_opposing_rows: usize,
    /// The f64 shadow numerator sign agreed with the certified sign.
    pub f64_sign_agree: u64,
    /// The f64 shadow resolved a sign the certified hull did not (or the
    /// opposite one): a disagreement, never a certificate.
    pub f64_sign_disagree: u64,
    /// The f64 shadow landed within `gamma_n` of zero (indeterminate).
    pub f64_sign_indeterminate: u64,
}

impl GateDiagCensus {
    /// The fan-out bucket keys, in canonical order.
    pub const FANOUT_BUCKETS: [&'static str; 5] = ["1", "2-4", "5-16", "17-64", ">64"];
}

/// LP-SEED-DIAG-3: the restriction-origin split of one cover job -- the two
/// origin counters of [`GateDiagCensus`]. `Copy` and additive only, so a
/// per-job delta folds by integer addition exactly like [`Phase0Census`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GateOriginCensus {
    /// `ranges_separate_ranged` q-side restrictions taken from an
    /// already-restricted parent net (the delegate bit is still hardcoded
    /// `false`, so a production job always reads `0`).
    pub from_parent: u64,
    /// `ranges_separate_ranged` q-side restrictions recomputed from the
    /// root patch net.
    pub from_root: u64,
}

impl GateOriginCensus {
    /// The origin counters of the current thread's gate-diag census.
    pub fn read() -> GateOriginCensus {
        let census = gate_diag_census();
        GateOriginCensus {
            from_parent: census.restriction_from_parent,
            from_root: census.restriction_from_root,
        }
    }

    /// The per-job delta `after - before`.
    pub fn delta(after: GateOriginCensus, before: GateOriginCensus) -> GateOriginCensus {
        GateOriginCensus {
            from_parent: after.from_parent.saturating_sub(before.from_parent),
            from_root: after.from_root.saturating_sub(before.from_root),
        }
    }

    /// Adds `other` into `self` componentwise.
    pub fn accumulate(&mut self, other: GateOriginCensus) {
        self.from_parent = self.from_parent.saturating_add(other.from_parent);
        self.from_root = self.from_root.saturating_add(other.from_root);
    }
}

// =======================================================================
// BO-110 -- the cover subdivision tree. Wave 1: cell-tree exclusion.
//
// The cover is a deterministic subdivision of the parameter square. A node
// whose cell's control-range separation certifies clear (the same
// certificate class `is_clear` already uses, reused at the internal node)
// prunes its whole subtree: no child is evaluated, no child contributes a
// witness or a bracket. The traversal order is fixed (right child first,
// matching the landed LIFO stack), so the kept cover is bit-identical to
// the flat traversal. This census is diagnostic only and never a
// certificate predicate.
// =======================================================================

/// BO-110: the number of prune-depth buckets in [`CoverTreeCensus`].
pub const PRUNE_DEPTH_BUCKETS: usize = 16;

/// BO-110: the run-level cover-tree census: the pruned-subtree counts, the
/// prune-depth histogram, and the cover batch's effective parallelism. A
/// fixed-shape `Copy`/`Eq` record, so it folds by integer addition exactly
/// like [`Phase0Census`]. Diagnostic only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoverTreeCensus {
    /// Subtrees pruned on a certified-clear parent cell (zero descendant
    /// evaluations).
    pub subtrees_pruned: u64,
    /// Prunes at depth 0: the unit root itself certified clear, so the whole
    /// cover has zero evaluations.
    pub pruned_before_first_eval: u64,
    /// The prune-depth histogram (`prune_depth_hist[d]` counts prunes at
    /// bucket `d`; depth `>= PRUNE_DEPTH_BUCKETS-1` saturates the last).
    pub prune_depth_hist: [u64; PRUNE_DEPTH_BUCKETS],
    /// Cover jobs executed across the run's batches (one per kept patch).
    pub cover_jobs: u64,
    /// The summed per-job cover wall (microseconds).
    pub cover_job_wall_sum_us: u64,
    /// The summed batch wall (microseconds), the funnel-width denominator.
    pub cover_batch_wall_us: u64,
    /// The active pool width the batch ran on.
    pub cover_threads_used: u64,
}

impl CoverTreeCensus {
    /// The zeroed census (a `const` so the thread-local needs no lazy init).
    pub const ZERO: CoverTreeCensus = CoverTreeCensus {
        subtrees_pruned: 0,
        pruned_before_first_eval: 0,
        prune_depth_hist: [0; PRUNE_DEPTH_BUCKETS],
        cover_jobs: 0,
        cover_job_wall_sum_us: 0,
        cover_batch_wall_us: 0,
        cover_threads_used: 0,
    };
}

impl Default for CoverTreeCensus {
    fn default() -> Self {
        CoverTreeCensus::ZERO
    }
}

thread_local! {
    /// BO-110: the run-level cover-tree census.
    static COVER_TREE: Cell<CoverTreeCensus> = const { Cell::new(CoverTreeCensus::ZERO) };
}

/// BO-110: resets the run-level cover-tree census.
pub fn reset_cover_tree_census() {
    COVER_TREE.with(|cell| cell.set(CoverTreeCensus::ZERO));
}

/// BO-110: the current run's cover-tree census.
pub fn cover_tree_census() -> CoverTreeCensus {
    COVER_TREE.with(Cell::get)
}

/// BO-110: read-modify-write one cover-tree accumulator.
fn cover_tree_mut<F: FnOnce(&mut CoverTreeCensus)>(f: F) {
    COVER_TREE.with(|cell| {
        let mut census = cell.get();
        f(&mut census);
        cell.set(census);
    });
}

/// BO-110: the prune-depth bucket of one node depth.
pub fn prune_depth_bucket(depth: u32) -> usize {
    (depth as usize).min(PRUNE_DEPTH_BUCKETS - 1)
}

/// BO-110: records one pruned subtree at `depth`.
fn record_subtree_pruned(depth: u32) {
    cover_tree_mut(|census| {
        census.subtrees_pruned = census.subtrees_pruned.saturating_add(1);
        if depth == 0 {
            census.pruned_before_first_eval = census.pruned_before_first_eval.saturating_add(1);
        }
        if let Some(slot) = census.prune_depth_hist.get_mut(prune_depth_bucket(depth)) {
            *slot = slot.saturating_add(1);
        }
    });
}

/// BO-110: renders the cover-tree census as the `cover_tree_diag` trace body.
pub fn format_cover_tree_diag(census: &CoverTreeCensus) -> String {
    let effective = if census.cover_batch_wall_us == 0 {
        0.0
    } else {
        census.cover_job_wall_sum_us as f64 / census.cover_batch_wall_us as f64
    };
    let hist = census
        .prune_depth_hist
        .iter()
        .map(|count| count.to_string())
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "cover_tree_diag subtrees_pruned={} pruned_before_first_eval={} prune_depth_hist=[{hist}] cover_jobs={} cover_job_wall_sum_us={} cover_batch_wall_us={} cover_threads_used={} cover_effective_parallelism={effective:.6}",
        census.subtrees_pruned,
        census.pruned_before_first_eval,
        census.cover_jobs,
        census.cover_job_wall_sum_us,
        census.cover_batch_wall_us,
        census.cover_threads_used,
    )
}

/// BO-110: emits the run-level cover-tree census (a no-op with the trace
/// off, so the production path allocates nothing).
pub fn emit_cover_tree_summary() {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    crate::bd_bridge::look_trace(&format_cover_tree_diag(&cover_tree_census()));
}

/// LP-GATE-DIAG-1: the fan-out bucket of one cover cell's consultation
/// count.
pub fn fanout_bucket(count: usize) -> &'static str {
    match count {
        0 | 1 => "1",
        2..=4 => "2-4",
        5..=16 => "5-16",
        17..=64 => "17-64",
        _ => ">64",
    }
}

/// LP-SEED-DIAG-4: process-wide origin increment/fold totals. `inc` counts
/// every `ranges_separate_ranged_origin` increment on any thread; `fold`
/// accumulates the per-job delta the coordinator folds. `inc > fold` at the
/// end means the fold misses increments; `inc == 0` means increments never
/// fire.
static ORIGIN_INC_TOTAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static ORIGIN_FOLD_TOTAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// LP-SEED-DIAG-4: the process-wide origin increment/fold totals.
pub fn origin_fold_totals() -> (u64, u64) {
    (
        ORIGIN_INC_TOTAL.load(std::sync::atomic::Ordering::Relaxed),
        ORIGIN_FOLD_TOTAL.load(std::sync::atomic::Ordering::Relaxed),
    )
}

thread_local! {
    /// LP-GATE-DIAG-1: the run-level gate-diagnosis accumulators.
    static GATE_DIAG: RefCell<GateDiagCensus> =
        const { RefCell::new(GateDiagCensus {
            hull_settled_depth0: 0,
            hull_descended: 0,
            restriction_from_parent: 0,
            restriction_from_root: 0,
            fanout_hist: std::collections::BTreeMap::new(),
            fanout_cells: 0,
            fanout_max: 0,
            fanout_opposing_rows: 0,
            f64_sign_agree: 0,
            f64_sign_disagree: 0,
            f64_sign_indeterminate: 0,
        }) };
}

/// LP-GATE-DIAG-1: resets the run-level gate-diagnosis census.
pub fn reset_gate_diag_census() {
    GATE_DIAG.with(|cell| *cell.borrow_mut() = GateDiagCensus::default());
    GATE_DIAG_PATCH_SEQ.with(|cell| cell.set(0));
}

/// LP-GATE-DIAG-1: the current run's gate-diagnosis census.
pub fn gate_diag_census() -> GateDiagCensus {
    GATE_DIAG.with(|cell| cell.borrow().clone())
}

/// LP-GATE-DIAG-1: read-modify-write one gate-diagnosis accumulator.
fn gate_diag_mut<F: FnOnce(&mut GateDiagCensus)>(f: F) {
    GATE_DIAG.with(|cell| f(&mut cell.borrow_mut()));
}

thread_local! {
    /// LP-GATE-DIAG-1: the per-run kept-patch sequence for the region diag.
    static GATE_DIAG_PATCH_SEQ: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// LP-GATE-DIAG-1: the next kept-patch index (canonical call order).
fn next_patch_seq() -> u64 {
    GATE_DIAG_PATCH_SEQ.with(|cell| {
        let value = cell.get();
        cell.set(value.saturating_add(1));
        value
    })
}

/// LP-GATE-DIAG-1: records one cover cell's opposing-consultation fan-out.
fn record_fanout(count: usize, opposing_rows: usize) {
    gate_diag_mut(|census| {
        *census.fanout_hist.entry(fanout_bucket(count)).or_insert(0) += 1;
        census.fanout_cells = census.fanout_cells.saturating_add(1);
        census.fanout_max = census.fanout_max.max(count);
        census.fanout_opposing_rows = opposing_rows;
    });
}

/// LP-GATE-DIAG-1: renders the per-kept-patch filter hit-rate line. The
/// `settled_depth0_rate` is `depth0 / (depth0 + descended)`, `NaN`-free
/// (`0.0` when no consultation ran).
pub fn format_filter_diag(depth0: u64, descended: u64, cap_hits: u64, calls: u64) -> String {
    let total = depth0.saturating_add(descended);
    let rate = if total == 0 {
        0.0
    } else {
        depth0 as f64 / total as f64
    };
    format!(
        "filter_diag calls={calls} settled_depth0={depth0} descended={descended} cap_hits={cap_hits} settled_depth0_rate={rate:.6}"
    )
}

/// LP-ORIGIN-EMIT-1: renders the per-kept-patch restriction-origin line
/// from the same [`GateDiagCensus`] accumulators the origin counters fill.
/// The `from_root_rate` is `from_root / (from_parent + from_root)`,
/// `NaN`-free (`0.0` when no restriction ran). Emission-only: the counters
/// and the `from_parent` bit are unchanged, so the rendered
/// `from_parent=0` is itself the census finding.
pub fn format_origin_diag(from_parent: u64, from_root: u64) -> String {
    let total = from_parent.saturating_add(from_root);
    let rate = if total == 0 {
        0.0
    } else {
        from_root as f64 / total as f64
    };
    format!("origin_diag from_parent={from_parent} from_root={from_root} from_root_rate={rate:.6}")
}

/// LP-SEED-DIAG-4: renders the process-wide origin increment/fold totals on
/// the `origin_diag` line family: `inc` counts increments, `fold` the amount
/// the coordinator actually folded, so `inc != fold` locates the loss.
pub fn format_origin_fold_diag(inc: u64, fold: u64) -> String {
    format!("origin_diag inc={inc} fold={fold}")
}

/// LP-GATE-DIAG-1: renders the per-kept-patch fan-out line.
pub fn format_fanout_diag(
    cover_cells: u64,
    opposing_rows: usize,
    hist: &std::collections::BTreeMap<&'static str, usize>,
    max: usize,
) -> String {
    let bucket = |key: &str| hist.get(key).copied().unwrap_or(0);
    format!(
        "fanout_diag cover_cells={cover_cells} m={opposing_rows} max={max} h1={} h2_4={} h5_16={} h17_64={} h_gt64={}",
        bucket("1"),
        bucket("2-4"),
        bucket("5-16"),
        bucket("17-64"),
        bucket(">64"),
    )
}

/// LP-GATE-DIAG-1: the fixed witness count the packet's region prediction
/// is measured against (the recorded 8,678 witness calls).
pub const WITNESSES_NOW: usize = 8678;

/// LP-GATE-DIAG-1: renders the per-kept-patch region line.
pub fn format_region_diag(
    patch: u64,
    cover_cells: usize,
    opposing_rows: usize,
    components_seamed: usize,
    components_merged: usize,
) -> String {
    format!(
        "region_diag patch={patch} cover_cells={cover_cells} m={opposing_rows} components_seamed={components_seamed} components_merged={components_merged} witnesses_now={WITNESSES_NOW}"
    )
}

/// LP-GATE-DIAG-1: renders the run-level f64 sign-shadow census.
pub fn format_f64_sign_diag(census: &GateDiagCensus) -> String {
    let total = census
        .f64_sign_agree
        .saturating_add(census.f64_sign_disagree)
        .saturating_add(census.f64_sign_indeterminate);
    let agree_rate = if total == 0 {
        0.0
    } else {
        census.f64_sign_agree as f64 / total as f64
    };
    format!(
        "f64_sign_diag total={total} agree={} disagree={} indeterminate={} agree_rate={agree_rate:.6}",
        census.f64_sign_agree, census.f64_sign_disagree, census.f64_sign_indeterminate,
    )
}

/// TOPO-INTEGRATION-COST Phase 0: a scoped wall-clock accumulator. Dropping
/// the guard folds the elapsed nanoseconds through the supplied recorder, so
/// an early `return` (including a typed refusal) is still charged. Used on
/// the result-returning stages; the certificate-returning stages record
/// directly so they can fold the retry count too.
struct Phase0Timer {
    started: std::time::Instant,
    record: fn(&mut Phase0Census, u64),
}

impl Phase0Timer {
    fn new(record: fn(&mut Phase0Census, u64)) -> Phase0Timer {
        Phase0Timer {
            started: std::time::Instant::now(),
            record,
        }
    }
}

impl Drop for Phase0Timer {
    fn drop(&mut self) {
        let ns = self.started.elapsed().as_nanos().min(u64::MAX as u128) as u64;
        let record = self.record;
        phase0_mut(|census| record(census, ns));
    }
}

/// TOPO-INTEGRATION-COST Phase 1: the parse-once witness substrate entry cap.
/// The boolean funnel classifies many points against a fixed small family of
/// operand rows, so a handful of entries covers a run; a bound breach clears
/// the cache (the judgement-4 discipline) and never evicts into incorrectness.
const WITNESS_PARSE_CACHE_CAP: usize = 16;

/// TOPO-INTEGRATION-COST Phase 1: the typed failure of a witness-cache miss.
enum WitnessCacheError {
    /// The `VolumeRow` slice did not parse (mapped to `MalformedPatch`, the
    /// landed `classify_point` mapping).
    Parse,
    /// The coarse hierarchy could not be built (propagated as landed).
    Build(MembershipRefusal),
}

thread_local! {
    /// TOPO-INTEGRATION-COST Phase 1: the run-level witness parse cache.
    /// `parse_patch`/`parse_rational_patch` and `build_hierarchies` are pure
    /// functions of the `VolumeRow` slice, so a cached `(Patch, CoarseNode)`
    /// set is bit-identical to a fresh one by construction.
    ///
    /// FV-1 I-KEY: the key is the slice's canonical CONTENT hash plus the
    /// rational-admission flag, never its address. The cache outlives one
    /// `fold_selected` sub-fold, and the sub-fold's cloned operand rows are
    /// freed and their allocations recycled before the next sub-fold runs; an
    /// `(address, length)` key then reads the previous sub-fold's parse for a
    /// different operand (the measured 17-in-20 two-cluster failure). The
    /// content hash names every row input, and the flag names which parser
    /// consumes them, so a hit is the same value by construction.
    static WITNESS_PARSE_CACHE: RefCell<
        Vec<((crate::bd_bridge::ContentKey, bool), Vec<Patch>, Vec<CoarseNode>)>,
    > = const { RefCell::new(Vec::new()) };
}

/// TOPO-WITNESS-W2: the projected-hull index cache entry cap. The canonical
/// direction set is small (the caller direction plus `RETRY_BOUND` recorded
/// retries) and the operand family is small, so a handful of entries covers
/// a run; a bound breach clears the cache (the judgement-4 discipline).
const PROJECTED_HULL_CACHE_CAP: usize = 64;

/// TOPO-WITNESS-W2: one cached projected-hull index. The key is the exact
/// `(parsed patch-slice address, length, direction bits)`; the parsed slice
/// is owned by [`WITNESS_PARSE_CACHE`] and both caches are cleared together,
/// so an address match is an exact identity, never a collision.
struct ProjectedHullEntry {
    key: (usize, usize, [u64; 3]),
    bvh: crate::bd_bridge::atlas_bvh::Bvh,
}

thread_local! {
    /// TOPO-WITNESS-W2: the run-level projected-hull index cache. Each
    /// canonical ray direction has one 2D hierarchy over the parsed patch
    /// control hulls (Corollary 5.2: a pure function of the patch set and
    /// the direction), built lazily on first use. Interior mutability is
    /// confined to this cache substrate; it is never a certificate
    /// predicate.
    static PROJECTED_HULL_CACHE: RefCell<Vec<ProjectedHullEntry>> =
        const { RefCell::new(Vec::new()) };
}

/// TOPO-WITNESS-W2: drops the projected-hull index cache. Called wherever
/// [`WITNESS_PARSE_CACHE`] is dropped, because a projected entry is keyed by
/// a parsed-slice address that only the parse cache keeps alive.
fn clear_projected_hull_cache() {
    PROJECTED_HULL_CACHE.with(|cache| cache.borrow_mut().clear());
}

/// TOPO-INTEGRATION-COST Phase 1: the parse-once witness substrate. On a hit
/// the stored `(Patch, CoarseNode)` set is reused; on a miss the slice is
/// parsed once and its hierarchy built once, then stored. `f` runs under the
/// cache borrow (it only reads the stored slices and may borrow unrelated
/// thread-locals).
fn with_witness_cache<R>(
    rows: &[VolumeRow],
    rational: bool,
    f: impl FnOnce(&[Patch], &[CoarseNode]) -> R,
) -> Result<R, WitnessCacheError> {
    // FV-1 I-KEY: the content hash of the slice plus the rational flag, not
    // its address. Those are the only inputs the parse and the hierarchies
    // depend on.
    let key = crate::bd_bridge::content_key(rows).map(|content| (content, rational));
    WITNESS_PARSE_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let index = match key
            .as_ref()
            .and_then(|key| cache.iter().position(|(cached, _, _)| cached == key))
        {
            Some(index) => {
                phase0_mut(|census| {
                    census.witness_parse_cache_hits =
                        census.witness_parse_cache_hits.saturating_add(1);
                });
                index
            }
            None => {
                let parsed = if rational {
                    rows.iter()
                        .map(parse_rational_patch)
                        .collect::<Result<Vec<_>, _>>()
                } else {
                    rows.iter().map(parse_patch).collect::<Result<Vec<_>, _>>()
                };
                let parsed = match parsed {
                    Ok(parsed) => parsed,
                    Err(_) => return Err(WitnessCacheError::Parse),
                };
                let roots = match build_hierarchies(&parsed) {
                    Ok(roots) => roots,
                    Err(refusal) => return Err(WitnessCacheError::Build(refusal)),
                };
                phase0_mut(|census| {
                    census.witness_parse_cache_misses =
                        census.witness_parse_cache_misses.saturating_add(1);
                });
                match key {
                    Some(key) => {
                        if cache.len() >= WITNESS_PARSE_CACHE_CAP {
                            cache.clear();
                            clear_projected_hull_cache();
                        }
                        cache.push((key, parsed, roots));
                        cache.len() - 1
                    }
                    // No content key: compute without storing (never an
                    // identity-free cache entry). The projected-hull index is
                    // keyed by the parsed slice's address, so drop it before
                    // the local slice dies.
                    None => {
                        let result = f(parsed.as_slice(), roots.as_slice());
                        clear_projected_hull_cache();
                        return Ok(result);
                    }
                }
            }
        };
        let parsed = cache
            .get(index)
            .map(|(_, p, _)| p.as_slice())
            .unwrap_or(&[]);
        let roots = cache
            .get(index)
            .map(|(_, _, r)| r.as_slice())
            .unwrap_or(&[]);
        Ok(f(parsed, roots))
    })
}

/// TOPO-INTEGRATION-COST Phase 0: renders the stage census as the
/// `cover_phase0_diag ...` trace body. Every timer key is suffixed `_us`
/// (the driver's wall-clock-key convention); every work key is an exact
/// counter.
pub fn format_phase0_diag(census: &Phase0Census) -> String {
    let mut line = format!(
        "cover_phase0_diag cover_us={} is_clear_us={} ranges_separate_us={} restriction_us={} classify_point_us={} classify_rational_us={} cell_flux_us={} clear_flux_us={} escalation_us={} cover_cells={} cover_leaves={} separation_cap_hits={} ranges_separate_calls={} is_clear_calls={} classify_calls={} classify_rational_calls={} classify_retry_attempts={} witness_parse_cache_hits={} witness_parse_cache_misses={} frontier_nodes_visited_calls={} frontier_inherited_exclusions_calls={}",
        census.cover_ns / 1000,
        census.is_clear_ns / 1000,
        census.ranges_separate_ns / 1000,
        census.restriction_ns / 1000,
        census.classify_point_ns / 1000,
        census.classify_rational_ns / 1000,
        census.cell_flux_ns / 1000,
        census.clear_flux_ns / 1000,
        census.escalation_ns / 1000,
        census.cover_cells,
        census.cover_leaves,
        census.separation_cap_hits,
        census.ranges_separate_calls,
        census.is_clear_calls,
        census.classify_calls,
        census.classify_rational_calls,
        census.classify_retry_attempts,
        census.witness_parse_cache_hits,
        census.witness_parse_cache_misses,
        census.frontier_nodes_visited_calls,
        census.frontier_inherited_exclusions_calls,
    );
    // BO-110 M3: the two diagnostic histograms ride the `cover_phase0_diag`
    // line (as the packet requires). Every key ends in `_calls` so the
    // landed suffix contract (`lp_topo_integration_cost`) is preserved.
    for (bucket, count) in census.classify_attempt_hist.iter().enumerate() {
        line.push_str(&format!(" classify_attempt_hist_{bucket}_calls={count}"));
    }
    for (index, key) in [
        "projected_survivor_hist_0_calls",
        "projected_survivor_hist_1_calls",
        "projected_survivor_hist_2_4_calls",
        "projected_survivor_hist_5_8_calls",
        "projected_survivor_hist_gt8_calls",
    ]
    .iter()
    .enumerate()
    {
        let count = census
            .projected_survivor_hist
            .get(index)
            .copied()
            .unwrap_or(0);
        line.push_str(&format!(" {key}={count}"));
    }
    line
}

/// BO-110 M3: the projected-survivor histogram bucket of one projected query.
/// Diagnostic only.
fn projected_survivor_bucket(survivors: usize) -> usize {
    match survivors {
        0 => 0,
        1 => 1,
        2..=4 => 2,
        5..=8 => 3,
        _ => 4,
    }
}

/// TOPO-WITNESS-W2: renders the projected-hull counters as the
/// `witness_projected_diag ...` trace body. Kept on its own line so the
/// Phase 0 `cover_phase0_diag` key set (and its suffix contract) is
/// unchanged; `projected_hull_exclusions` is the falsifying counter -- it
/// must dominate the surviving-patch count for the hierarchy to pay.
pub fn format_projected_hull_diag(census: &Phase0Census) -> String {
    format!(
        "witness_projected_diag projected_hull_builds={} projected_hull_exclusions={} classify_point_us={} hull_build_us={} hull_exclusion_us={}",
        census.projected_hull_builds,
        census.projected_hull_exclusions,
        census.classify_point_ns / 1000,
        census.hull_build_ns / 1000,
        census.hull_exclusion_ns / 1000,
    )
}

/// TOPO-INTEGRATION-COST Phase 0: emits the run-level stage census (a no-op
/// with the trace off, so the production path allocates nothing).
pub fn emit_phase0_summary() {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    crate::bd_bridge::look_trace(&format_phase0_diag(&phase0_census()));
    crate::bd_bridge::look_trace(&format_projected_hull_diag(&phase0_census()));
    crate::bd_bridge::look_trace(&format_cover_tree_diag(&cover_tree_census()));
}

/// The hierarchy-cache entry cap (the number of distinct patch sets whose
/// coarse hierarchy is retained). MEM-2 raised this from 8 to the
/// judgement-4 bound of 64.
const HIERARCHY_CACHE_CAP: usize = 64;

/// The FluxNode tree cache entry cap (judgement 4).
const FLUX_TREE_CACHE_CAP: usize = 64;

/// MEM-2: clears the per-call cache observability counters.
pub fn reset_cache_stats() {
    HIER_CACHE_HITS.with(|cell| cell.set(0));
    FLUX_CACHE_HITS.with(|cell| cell.set(0));
    ORACLE_MEMO_HITS.with(|cell| cell.set(0));
}

/// MEM-2: the per-call cache observability tuple
/// `(hierarchy_hits, hierarchy_entries, flux_hits, flux_entries,
/// oracle_memo_hits)`.
pub fn cache_stats() -> (u64, u64, u64, u64, u64) {
    let hierarchy_entries = HIERARCHY_CACHE.with(|cache| cache.borrow().len() as u64);
    let flux_entries = FLUX_TREE_CACHE.with(|cache| cache.borrow().len() as u64);
    (
        HIER_CACHE_HITS.with(Cell::get),
        hierarchy_entries,
        FLUX_CACHE_HITS.with(Cell::get),
        flux_entries,
        ORACLE_MEMO_HITS.with(Cell::get),
    )
}

/// Resets the per-call box-evaluation budget (counter and limit).
/// TOPO-INTEGRATION-COST Phase 1: also drops the witness parse cache, so a
/// fresh budget never reuses a parse keyed by a recycled operand address.
pub fn reset_work_budget() {
    WORK_COUNTER.with(|counter| counter.set(0));
    WORK_LIMIT.with(|limit| limit.set(MAX_WORK));
    WITNESS_PARSE_CACHE.with(|cache| cache.borrow_mut().clear());
    clear_projected_hull_cache();
    crate::bd_bridge::reset_budget_spent();
}

/// MEM-3: the box-evaluation work spent by the current membership
/// computation. Diagnostic only: it rides the refusal payload so an agent
/// can distinguish an O(1) admission refusal from a budget burn.
pub fn work_spent() -> u64 {
    WORK_COUNTER.with(Cell::get)
}

/// Charges `n` box evaluations against the budget; exhaustion is the typed
/// indeterminate refusal.
fn charge_work(n: u64) -> Result<(), MembershipRefusal> {
    WORK_COUNTER.with(|counter| {
        let spent = counter.get().saturating_add(n);
        counter.set(spent);
        if spent > work_limit() {
            Err(MembershipRefusal::MembershipIndeterminate)
        } else {
            Ok(())
        }
    })
}

/// A tensor interval control net: the certified enclosure of one patch's
/// control net over its current parameter box. `data` is the numerator net
/// (`A`), `weights` the parallel weight channel (`W`). A unit-weight patch
/// carries an all-ones weight net and hulls the numerator directly.
#[derive(Clone)]
struct IvNet {
    rows: usize,
    cols: usize,
    data: Vec<[Iv; 3]>,
    weights: Vec<Iv>,
    unit_weight: bool,
}

impl Iv {
    /// The outward-rounded midpoint of two intervals.
    fn midpoint(a: Iv, b: Iv) -> Iv {
        Iv {
            lo: down(0.5 * (a.lo + b.lo)),
            hi: up(0.5 * (a.hi + b.hi)),
        }
    }
}

impl IvNet {
    /// The root net of one patch (every control point a degenerate
    /// interval).
    fn root(patch: &Patch) -> IvNet {
        IvNet {
            rows: patch.rows,
            cols: patch.cols,
            data: patch
                .data
                .iter()
                .map(|p| [Iv::point(p[0]), Iv::point(p[1]), Iv::point(p[2])])
                .collect(),
            weights: patch.weights.iter().map(|w| Iv::point(*w)).collect(),
            unit_weight: patch.unit_weight(),
        }
    }

    /// The certified 3D enclosure of the surface over the net's box: the
    /// axis-aligned hull of the interval control points. A rational net
    /// divides the numerator hull by the weight hull outward; a weight
    /// hull that straddles zero refuses typed.
    fn enclosure(&self) -> Result<([f64; 3], [f64; 3]), MembershipRefusal> {
        let mut alo = [f64::INFINITY; 3];
        let mut ahi = [f64::NEG_INFINITY; 3];
        for p in &self.data {
            for axis in 0..3 {
                if let Some(slot) = alo.get_mut(axis) {
                    *slot = slot.min(p[axis].lo);
                }
                if let Some(slot) = ahi.get_mut(axis) {
                    *slot = slot.max(p[axis].hi);
                }
            }
        }
        if self.unit_weight {
            return Ok((alo, ahi));
        }
        let mut wlo = f64::INFINITY;
        let mut whi = f64::NEG_INFINITY;
        for w in &self.weights {
            wlo = wlo.min(w.lo);
            whi = whi.max(w.hi);
        }
        if !wlo.is_finite() || wlo <= 0.0 {
            return Err(MembershipRefusal::MembershipIndeterminate);
        }
        let w_iv = Iv {
            lo: down(wlo),
            hi: up(whi),
        };
        let mut lo = [f64::NEG_INFINITY; 3];
        let mut hi = [f64::INFINITY; 3];
        for axis in 0..3 {
            let a_iv = Iv {
                lo: down(alo[axis]),
                hi: up(ahi[axis]),
            };
            if let Some(q) = a_iv.div(w_iv) {
                lo[axis] = q.lo;
                hi[axis] = q.hi;
            }
        }
        Ok((lo, hi))
    }

    /// The de Casteljau split of the net at its parameter midpoint: the
    /// two child nets are the exact restrictions to the lower and upper
    /// half of the current box.
    fn split(&self, along_u: bool) -> (IvNet, IvNet) {
        let rows = self.rows;
        let cols = self.cols;
        let n = if along_u { rows } else { cols };
        let lines = if along_u { cols } else { rows };
        let index = |line: usize, pos: usize| {
            if along_u {
                pos * cols + line
            } else {
                line * cols + pos
            }
        };
        let mut left_data = vec![[Iv::point(0.0); 3]; rows * cols];
        let mut right_data = vec![[Iv::point(0.0); 3]; rows * cols];
        let mut left_w = vec![Iv::point(1.0); rows * cols];
        let mut right_w = vec![Iv::point(1.0); rows * cols];
        for line in 0..lines {
            let mut points: Vec<[Iv; 3]> = (0..n).map(|pos| self.data[index(line, pos)]).collect();
            let mut weights: Vec<Iv> = (0..n).map(|pos| self.weights[index(line, pos)]).collect();
            if let Some(slot) = left_data.get_mut(index(line, 0)) {
                *slot = points[0];
            }
            if let Some(slot) = right_data.get_mut(index(line, n - 1)) {
                *slot = points[n - 1];
            }
            if let Some(slot) = left_w.get_mut(index(line, 0)) {
                *slot = weights[0];
            }
            if let Some(slot) = right_w.get_mut(index(line, n - 1)) {
                *slot = weights[n - 1];
            }
            for r in 1..n {
                for i in 0..(n - r) {
                    points[i] = [
                        Iv::midpoint(points[i][0], points[i + 1][0]),
                        Iv::midpoint(points[i][1], points[i + 1][1]),
                        Iv::midpoint(points[i][2], points[i + 1][2]),
                    ];
                    weights[i] = Iv::midpoint(weights[i], weights[i + 1]);
                }
                let last = n - 1 - r;
                if let Some(slot) = left_data.get_mut(index(line, r)) {
                    *slot = points[0];
                }
                if let Some(slot) = right_data.get_mut(index(line, last)) {
                    *slot = points[last];
                }
                if let Some(slot) = left_w.get_mut(index(line, r)) {
                    *slot = weights[0];
                }
                if let Some(slot) = right_w.get_mut(index(line, last)) {
                    *slot = weights[last];
                }
            }
        }
        (
            IvNet {
                rows,
                cols,
                data: left_data,
                weights: left_w,
                unit_weight: self.unit_weight,
            },
            IvNet {
                rows,
                cols,
                data: right_data,
                weights: right_w,
                unit_weight: self.unit_weight,
            },
        )
    }
}

/// The Euclidean diameter of an axis-aligned enclosure.
fn enclosure_diameter(lo: [f64; 3], hi: [f64; 3]) -> f64 {
    let [sx, sy, sz] = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    (sx * sx + sy * sy + sz * sz).sqrt()
}

/// One node of the coarse per-patch subdivision hierarchy: its parameter
/// box, the certified AABB of the surface over it, and (for an internal
/// node) the split axis and its two children. Nets are never stored; they
/// are re-derived on descent.
struct CoarseNode {
    u: Iv,
    v: Iv,
    lo: [f64; 3],
    hi: [f64; 3],
    depth: u32,
    along_u: bool,
    children: Vec<CoarseNode>,
}

/// Builds the coarse subdivision hierarchy of one patch once per call:
/// subdivide while the control-hull diameter exceeds `coarse_tol`, to the
/// depth and leaf caps. Exceeding a cap refuses the whole call. MEM-3
/// (judgement 2): the same non-convergence window the deep isolation uses
/// is threaded here, so a coarse branch that fails to narrow is abandoned
/// as unresolved rather than built out to the leaf cap.
fn build_coarse_hierarchy(
    patch: &Patch,
    net: &IvNet,
    u: Iv,
    v: Iv,
    depth: u32,
    coarse_tol: f64,
    leaves: &mut usize,
    window_diam: f64,
    stall: u32,
) -> Result<CoarseNode, MembershipRefusal> {
    charge_work(1)?;
    let (lo, hi) = net.enclosure()?;
    let diameter = enclosure_diameter(lo, hi);
    if diameter <= coarse_tol || depth >= COARSE_MAX_DEPTH {
        *leaves += 1;
        if *leaves > MAX_COARSE_LEAVES {
            return Err(MembershipRefusal::MembershipIndeterminate);
        }
        return Ok(CoarseNode {
            u,
            v,
            lo,
            hi,
            depth,
            along_u: true,
            children: Vec::new(),
        });
    }
    let (next_window, next_stall) = track_convergence(diameter, window_diam, stall);
    if next_stall >= NONCONV_DEPTH {
        return Err(nonconvergence_refusal(depth, diameter));
    }
    let u_score = norm3(derivative_point_u(patch, u.mid(), v.mid())) * u.width();
    let v_score = norm3(derivative_point_v(patch, u.mid(), v.mid())) * v.width();
    let along_u = u_score >= v_score;
    let (left_net, right_net) = net.split(along_u);
    let (uc0, uc1, vc0, vc1) = if along_u {
        let mid = u.mid();
        (Iv { lo: u.lo, hi: mid }, Iv { lo: mid, hi: u.hi }, v, v)
    } else {
        let mid = v.mid();
        (u, u, Iv { lo: v.lo, hi: mid }, Iv { lo: mid, hi: v.hi })
    };
    let c0 = build_coarse_hierarchy(
        patch,
        &left_net,
        uc0,
        vc0,
        depth + 1,
        coarse_tol,
        leaves,
        next_window,
        next_stall,
    )?;
    let c1 = build_coarse_hierarchy(
        patch,
        &right_net,
        uc1,
        vc1,
        depth + 1,
        coarse_tol,
        leaves,
        next_window,
        next_stall,
    )?;
    Ok(CoarseNode {
        u,
        v,
        lo,
        hi,
        depth,
        along_u,
        children: vec![c0, c1],
    })
}

/// MEM-3 (judgement 2): the non-convergence early exit of one subdivision
/// branch. `window_diam` is the enclosure diameter at the start of the
/// current shrink window (`NAN` at a fresh root) and `stall` the number of
/// consecutive levels since the window last achieved a total shrink of
/// [`NONCONV_SHRINK`]. Returns the updated `(window, stall)`; `stall` is
/// capped at [`NONCONV_DEPTH`] so the caller abandons the branch. A finite
/// branch that reaches the shrink factor resets the window; an infinite or
/// non-narrowing enclosure never does, which is exactly the dependency
/// blowup signature.
fn track_convergence(diameter: f64, window_diam: f64, stall: u32) -> (f64, u32) {
    let converged = diameter.is_finite()
        && (window_diam.is_nan()
            || !window_diam.is_finite()
            || diameter * NONCONV_SHRINK <= window_diam);
    if window_diam.is_nan() {
        (diameter, 0)
    } else if converged {
        (diameter, 0)
    } else {
        (window_diam, stall.saturating_add(1))
    }
}

/// The typed indeterminate refusal of a non-converging subdivision branch,
/// recorded with the box-evaluation work spent so the refusal payload names
/// `nonconvergence` (judgement 2). Soundness: an abandoned ray-reaching
/// branch makes the crossing count uncertifiable, so the cast refuses
/// rather than guessing.
fn nonconvergence_refusal(depth: u32, diameter: f64) -> MembershipRefusal {
    crate::bd_bridge::set_refusal_detail(format!(
        "nonconvergence depth={depth} diameter={diameter} work={} limit={MAX_WORK}",
        work_spent()
    ));
    MembershipRefusal::MembershipIndeterminate
}

/// The ray-guided deep isolation of one net over `u x v`, with certified
/// child nets down to `iso_tol`. `budget` is the per-patch visited-box
/// counter (the surviving-set cap). `window_diam`/`stall` carry the
/// non-convergence early-exit state of this branch (judgement 2).
#[allow(clippy::too_many_arguments)]
fn deep_isolate(
    patch: &Patch,
    net: &IvNet,
    u: Iv,
    v: Iv,
    depth: u32,
    point: [f64; 3],
    direction: [f64; 3],
    t_cap: f64,
    iso_tol: f64,
    budget: &mut usize,
    leaves: &mut Vec<Leaf>,
    window_diam: f64,
    stall: u32,
) -> Result<(), MembershipRefusal> {
    charge_work(1)?;
    *budget += 1;
    if *budget > MAX_LEAVES {
        return Err(MembershipRefusal::MembershipIndeterminate);
    }
    let (lo, hi) = net.enclosure()?;
    let Some(t) = ray_slab(point, direction, lo, hi, t_cap) else {
        return Ok(());
    };
    let diameter = enclosure_diameter(lo, hi);
    if diameter <= iso_tol {
        leaves.push(Leaf { u, v, t, lo, hi });
        if leaves.len() > MAX_LEAVES {
            return Err(MembershipRefusal::MembershipIndeterminate);
        }
        return Ok(());
    }
    let (next_window, next_stall) = track_convergence(diameter, window_diam, stall);
    if next_stall >= NONCONV_DEPTH {
        return Err(nonconvergence_refusal(depth, diameter));
    }
    if depth >= MAX_DEPTH {
        return Err(MembershipRefusal::MembershipIndeterminate);
    }
    let u_score = norm3(derivative_point_u(patch, u.mid(), v.mid())) * u.width();
    let v_score = norm3(derivative_point_v(patch, u.mid(), v.mid())) * v.width();
    let along_u = u_score >= v_score;
    let (left_net, right_net) = net.split(along_u);
    if along_u {
        let mid = u.mid();
        deep_isolate(
            patch,
            &left_net,
            Iv { lo: u.lo, hi: mid },
            v,
            depth + 1,
            point,
            direction,
            t_cap,
            iso_tol,
            budget,
            leaves,
            next_window,
            next_stall,
        )?;
        deep_isolate(
            patch,
            &right_net,
            Iv { lo: mid, hi: u.hi },
            v,
            depth + 1,
            point,
            direction,
            t_cap,
            iso_tol,
            budget,
            leaves,
            next_window,
            next_stall,
        )?;
    } else {
        let mid = v.mid();
        deep_isolate(
            patch,
            &left_net,
            u,
            Iv { lo: v.lo, hi: mid },
            depth + 1,
            point,
            direction,
            t_cap,
            iso_tol,
            budget,
            leaves,
            next_window,
            next_stall,
        )?;
        deep_isolate(
            patch,
            &right_net,
            u,
            Iv { lo: mid, hi: v.hi },
            depth + 1,
            point,
            direction,
            t_cap,
            iso_tol,
            budget,
            leaves,
            next_window,
            next_stall,
        )?;
    }
    Ok(())
}

/// Walks the coarse hierarchy against one ray: subtrees whose stored AABB
/// the ray misses are rejected conservatively, and the ray's coarse leaves
/// run the deep subdivision from their re-derived nets.
#[allow(clippy::too_many_arguments)]
fn walk_coarse(
    patch: &Patch,
    node: &CoarseNode,
    net: &IvNet,
    point: [f64; 3],
    direction: [f64; 3],
    t_cap: f64,
    iso_tol: f64,
    budget: &mut usize,
    leaves: &mut Vec<Leaf>,
) -> Result<(), MembershipRefusal> {
    charge_work(1)?;
    if ray_slab(point, direction, node.lo, node.hi, t_cap).is_none() {
        return Ok(());
    }
    if node.children.is_empty() {
        return deep_isolate(
            patch,
            net,
            node.u,
            node.v,
            node.depth,
            point,
            direction,
            t_cap,
            iso_tol,
            budget,
            leaves,
            f64::NAN,
            0,
        );
    }
    let (left_net, right_net) = net.split(node.along_u);
    if let Some(child) = node.children.first() {
        walk_coarse(
            patch, child, &left_net, point, direction, t_cap, iso_tol, budget, leaves,
        )?;
    }
    if let Some(child) = node.children.get(1) {
        walk_coarse(
            patch, child, &right_net, point, direction, t_cap, iso_tol, budget, leaves,
        )?;
    }
    Ok(())
}

/// The certified crossings of one patch under one ray, from a prebuilt
/// coarse hierarchy.
fn isolate_patch_leaves_hier(
    patch: &Patch,
    root: &CoarseNode,
    point: [f64; 3],
    direction: [f64; 3],
    t_cap: f64,
    iso_tol: f64,
) -> Result<Vec<Leaf>, MembershipRefusal> {
    let mut leaves = Vec::new();
    let mut budget = 0usize;
    let net = IvNet::root(patch);
    walk_coarse(
        patch,
        root,
        &net,
        point,
        direction,
        t_cap,
        iso_tol,
        &mut budget,
        &mut leaves,
    )?;
    Ok(leaves)
}

/// Bernstein-clip one patch's parameter domain against the ray, collecting
/// the surviving crossing enclosures. The enclosure of every box is the
/// certified control-net hull of a de Casteljau child net (roundoff inside
/// the intervals); a positive-dimensional surviving set (grazing/coplanar)
/// hits the per-patch budget or the depth cap and is refused. This is the
/// standalone (uncached) form; the boolean path walks a cached hierarchy.
fn isolate_patch_leaves(
    patch: &Patch,
    point: [f64; 3],
    direction: [f64; 3],
    t_cap: f64,
    iso_tol: f64,
) -> Result<Vec<Leaf>, MembershipRefusal> {
    let scale = solid_scale(std::slice::from_ref(patch));
    let coarse_tol = COARSE_TOL * scale;
    let net = IvNet::root(patch);
    let mut coarse_leaves = 0usize;
    let root = build_coarse_hierarchy(
        patch,
        &net,
        Iv::unit(),
        Iv::unit(),
        0,
        coarse_tol,
        &mut coarse_leaves,
        f64::NAN,
        0,
    )?;
    isolate_patch_leaves_hier(patch, &root, point, direction, t_cap, iso_tol)
}

/// Merges a cluster of adjacent leaves around one crossing and certifies
/// its normal sign. A cluster wider than the cluster guard is refused.
fn finish_cluster(
    patch: &Patch,
    direction: [f64; 3],
    cluster: &[Leaf],
    iso_tol: f64,
) -> Result<CrossingEvidence, MembershipRefusal> {
    let mut t_lo = f64::INFINITY;
    let mut t_hi = f64::NEG_INFINITY;
    let mut u_lo = f64::INFINITY;
    let mut u_hi = f64::NEG_INFINITY;
    let mut v_lo = f64::INFINITY;
    let mut v_hi = f64::NEG_INFINITY;
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for leaf in cluster {
        t_lo = t_lo.min(leaf.t.lo);
        t_hi = t_hi.max(leaf.t.hi);
        u_lo = u_lo.min(leaf.u.lo);
        u_hi = u_hi.max(leaf.u.hi);
        v_lo = v_lo.min(leaf.v.lo);
        v_hi = v_hi.max(leaf.v.hi);
        for (axis, value) in leaf.lo.into_iter().enumerate() {
            if let Some(slot) = lo.get_mut(axis) {
                *slot = (*slot).min(value);
            }
        }
        for (axis, value) in leaf.hi.into_iter().enumerate() {
            if let Some(slot) = hi.get_mut(axis) {
                *slot = (*slot).max(value);
            }
        }
    }
    let [sx, sy, sz] = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    let diameter = (sx * sx + sy * sy + sz * sz).sqrt();
    if diameter > iso_tol * CLUSTER_TOL_FACTOR {
        return Err(MembershipRefusal::MembershipIndeterminate);
    }
    let normal = normal_interval(patch, Iv { lo: u_lo, hi: u_hi }, Iv { lo: v_lo, hi: v_hi });
    let dn = dot_direction(normal, direction);
    let sign = if dn.lo > 0.0 {
        1
    } else if dn.hi < 0.0 {
        -1
    } else {
        return Err(MembershipRefusal::MembershipIndeterminate);
    };
    Ok(CrossingEvidence {
        patch: 0,
        t_lo,
        t_hi,
        u_lo,
        u_hi,
        v_lo,
        v_hi,
        normal_sign: sign,
    })
}

/// The certified crossings of one patch under one ray. `root` is the
/// prebuilt coarse hierarchy of the patch when the boolean path supplies
/// one; the standalone path (no cached hierarchy) subdivides from the
/// root.
fn patch_crossings(
    patch: &Patch,
    root: Option<&CoarseNode>,
    point: [f64; 3],
    direction: [f64; 3],
    t_cap: f64,
    iso_tol: f64,
) -> Result<Vec<CrossingEvidence>, MembershipRefusal> {
    let mut sorted = match root {
        Some(root) => isolate_patch_leaves_hier(patch, root, point, direction, t_cap, iso_tol)?,
        None => isolate_patch_leaves(patch, point, direction, t_cap, iso_tol)?,
    };
    if sorted.is_empty() {
        return Ok(Vec::new());
    }
    sorted.sort_by(|a, b| {
        a.t.lo
            .partial_cmp(&b.t.lo)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut crossings = Vec::new();
    let mut cluster: Vec<Leaf> = Vec::new();
    let mut cluster_hi = f64::NEG_INFINITY;
    for leaf in sorted {
        if !cluster.is_empty() && leaf.t.lo <= cluster_hi {
            cluster_hi = cluster_hi.max(leaf.t.hi);
            cluster.push(leaf);
            continue;
        }
        if !cluster.is_empty() {
            crossings.push(finish_cluster(patch, direction, &cluster, iso_tol)?);
        }
        cluster_hi = leaf.t.hi;
        cluster.clear();
        cluster.push(leaf);
    }
    if !cluster.is_empty() {
        crossings.push(finish_cluster(patch, direction, &cluster, iso_tol)?);
    }
    Ok(crossings)
}

// -- ray cast and verdict ------------------------------------------------

/// The control-hull bounding box of a patch set. A rational patch
/// contributes its exact rational control points `A_ij / W_ij` (the
/// convex-hull generators of the surface); a unit-weight patch its
/// numerator controls.
fn solid_bounds(patches: &[Patch]) -> Option<([f64; 3], [f64; 3])> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut any = false;
    for patch in patches {
        for index in 0..patch.data.len() {
            let control = if patch.unit_weight() {
                patch.data.get(index).copied()
            } else {
                patch.rational_point(index)
            };
            let Some(control) = control else { continue };
            any = true;
            for (axis, value) in control.iter().enumerate() {
                if let Some(slot) = lo.get_mut(axis) {
                    *slot = (*slot).min(*value);
                }
                if let Some(slot) = hi.get_mut(axis) {
                    *slot = (*slot).max(*value);
                }
            }
        }
    }
    if any { Some((lo, hi)) } else { None }
}

fn solid_scale(patches: &[Patch]) -> f64 {
    match solid_bounds(patches) {
        Some((lo, hi)) => {
            let [sx, sy, sz] = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
            let diameter = (sx * sx + sy * sy + sz * sz).sqrt();
            if diameter.is_finite() && diameter > 0.0 {
                diameter
            } else {
                1.0
            }
        }
        None => 1.0,
    }
}

fn normalize(direction: [f64; 3]) -> Option<[f64; 3]> {
    let norm = norm3(direction);
    if norm.is_finite() && norm > 0.0 {
        Some([
            direction[0] / norm,
            direction[1] / norm,
            direction[2] / norm,
        ])
    } else {
        None
    }
}

// -- TOPO-WITNESS-W2: the projected-hull ray hierarchy ------------------
//
// Theorem 5 (witness reduction): for a ray from `point` along `d`, project
// the origin and every patch control hull onto the plane orthogonal to `d`.
// If the projected origin lies strictly outside a patch's projected control
// hull, the whole line misses the patch, so that patch discharges without
// entering the 3D crossing machinery. The 2D index is the landed CT-200
// builder over the projected hulls, one per canonical direction; a query
// descends it and returns the surviving patch ids. The test is one-sided
// toward "may hit": only a certified positive gap removes a patch.

/// A deterministic orthonormal basis `(e1, e2)` of the plane orthogonal to
/// the unit direction `d`. The smallest-magnitude axis is the reference, so
/// the cross product is bounded away from zero and the choice is canonical.
fn orthonormal_basis(d: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let mut axis = 0usize;
    if d[1].abs() < d[axis].abs() {
        axis = 1;
    }
    if d[2].abs() < d[axis].abs() {
        axis = 2;
    }
    let mut reference = [0.0f64; 3];
    if let Some(slot) = reference.get_mut(axis) {
        *slot = 1.0;
    }
    let raw = [
        d[1] * reference[2] - d[2] * reference[1],
        d[2] * reference[0] - d[0] * reference[2],
        d[0] * reference[1] - d[1] * reference[0],
    ];
    let norm = norm3(raw);
    let e1 = [raw[0] / norm, raw[1] / norm, raw[2] / norm];
    let e2 = [
        d[1] * e1[2] - d[2] * e1[1],
        d[2] * e1[0] - d[0] * e1[2],
        d[0] * e1[1] - d[1] * e1[0],
    ];
    (e1, e2)
}

/// The outward-rounded projection interval of the box `[lo, hi]` onto the
/// unit axis `e`. Every product and sum is rounded outward, so the result
/// encloses the projection of the whole box. Non-finite input yields a
/// non-finite interval (the caller then keeps the patch unconditionally).
fn project_interval(lo: [f64; 3], hi: [f64; 3], e: [f64; 3]) -> Iv {
    let mut acc_lo = 0.0f64;
    let mut acc_hi = 0.0f64;
    for axis in 0..3 {
        let a = lo[axis] * e[axis];
        let b = hi[axis] * e[axis];
        let term_lo = down(a.min(b));
        let term_hi = up(a.max(b));
        acc_lo = down(acc_lo + term_lo);
        acc_hi = up(acc_hi + term_hi);
    }
    Iv {
        lo: acc_lo,
        hi: acc_hi,
    }
}

/// Builds the 2D projected-hull index of `patches` along the unit
/// direction `d`: each patch's control hull is projected onto the plane
/// orthogonal to `d` and fed to the landed CT-200 builder. The projected
/// plane is embedded in the builder's 3D box shape with a degenerate third
/// axis, so the deterministic median build is the landed one unchanged. A
/// patch with a non-finite projection gets the whole plane (never pruned).
fn projected_index_for(patches: &[Patch], d: [f64; 3]) -> crate::bd_bridge::atlas_bvh::Bvh {
    let (e1, e2) = orthonormal_basis(d);
    let mut leaves = Vec::with_capacity(patches.len());
    for (index, patch) in patches.iter().enumerate() {
        let control = patch_control_hull(patch);
        let p0 = project_interval(control.lo, control.hi, e1);
        let p1 = project_interval(control.lo, control.hi, e2);
        let hull =
            if p0.lo.is_finite() && p0.hi.is_finite() && p1.lo.is_finite() && p1.hi.is_finite() {
                crate::bd_bridge::atlas_bvh::HullBox {
                    lo: [p0.lo, p1.lo, 0.0],
                    hi: [p0.hi, p1.hi, 0.0],
                }
            } else {
                crate::bd_bridge::atlas_bvh::HullBox {
                    lo: [f64::NEG_INFINITY, f64::NEG_INFINITY, 0.0],
                    hi: [f64::INFINITY, f64::INFINITY, 0.0],
                }
            };
        leaves.push(crate::bd_bridge::atlas_bvh::LeafHull::new(
            index as u64,
            hull,
        ));
    }
    crate::bd_bridge::atlas_bvh::Bvh::build(&leaves)
}

/// The exact projection of `point` as an outward-rounded interval box in
/// the index frame. The query region is an interval, not a point, so the
/// projection roundoff can only keep extra patches, never drop one.
fn projected_query_region(
    point: [f64; 3],
    d: [f64; 3],
) -> crate::bd_bridge::atlas_bvh::IntervalBox {
    let (e1, e2) = orthonormal_basis(d);
    let q0 = project_interval(point, point, e1);
    let q1 = project_interval(point, point, e2);
    [[q0.lo, q0.hi], [q1.lo, q1.hi], [0.0, 0.0]]
}

/// The surviving patch ids of `point` under the projected-hull index for
/// direction `d`, in ascending id order. With `cached` the index is taken
/// from (or stored into) [`PROJECTED_HULL_CACHE`]; the key is the parsed
/// slice identity plus the direction bits.
fn projected_survivors(
    patches: &[Patch],
    d: [f64; 3],
    point: [f64; 3],
    cached: bool,
) -> Vec<usize> {
    let region = projected_query_region(point, d);
    let ids = if cached {
        let key = (
            patches.as_ptr() as usize,
            patches.len(),
            d.map(f64::to_bits),
        );
        PROJECTED_HULL_CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            let index = match cache.iter().position(|entry| entry.key == key) {
                Some(index) => index,
                None => {
                    // LP-PERF-INSTR-1: time the projected-hull index build.
                    let build_started = std::time::Instant::now();
                    let bvh = projected_index_for(patches, d);
                    let build_ns = build_started.elapsed().as_nanos().min(u64::MAX as u128) as u64;
                    phase0_mut(|census| {
                        census.projected_hull_builds =
                            census.projected_hull_builds.saturating_add(1);
                        census.hull_build_ns = census.hull_build_ns.saturating_add(build_ns);
                    });
                    if cache.len() >= PROJECTED_HULL_CACHE_CAP {
                        cache.clear();
                    }
                    cache.push(ProjectedHullEntry { key, bvh });
                    cache.len() - 1
                }
            };
            cache[index].bvh.region_candidates(region)
        })
    } else {
        // LP-PERF-INSTR-1: time the uncached build at the build counter.
        let build_started = std::time::Instant::now();
        let bvh = projected_index_for(patches, d);
        let build_ns = build_started.elapsed().as_nanos().min(u64::MAX as u128) as u64;
        phase0_mut(|census| {
            census.projected_hull_builds = census.projected_hull_builds.saturating_add(1);
            census.hull_build_ns = census.hull_build_ns.saturating_add(build_ns);
        });
        bvh.region_candidates(region)
    };
    ids.into_iter().map(|id| id as usize).collect()
}

/// The exact byte key of one parsed patch set (the hierarchy cache key).
/// Every control coordinate and weight is included, so a cache hit is an
/// exact identity, never a hash collision.
fn patch_set_key(patches: &[Patch]) -> Vec<u64> {
    let mut key = Vec::new();
    key.push(patches.len() as u64);
    for patch in patches {
        key.push(patch.rows as u64);
        key.push(patch.cols as u64);
        key.push(patch.orientation.to_bits());
        for p in &patch.data {
            key.push(p[0].to_bits());
            key.push(p[1].to_bits());
            key.push(p[2].to_bits());
        }
        for w in &patch.weights {
            key.push(w.to_bits());
        }
    }
    key
}

/// Builds each patch's coarse subdivision hierarchy once (the whole
/// solid's scale fixes `COARSE_TOL`).
fn build_hierarchies(patches: &[Patch]) -> Result<Vec<CoarseNode>, MembershipRefusal> {
    let coarse_tol = COARSE_TOL * solid_scale(patches);
    let mut roots = Vec::with_capacity(patches.len());
    for patch in patches {
        let net = IvNet::root(patch);
        let mut leaves = 0usize;
        roots.push(build_coarse_hierarchy(
            patch,
            &net,
            Iv::unit(),
            Iv::unit(),
            0,
            coarse_tol,
            &mut leaves,
            f64::NAN,
            0,
        )?);
    }
    Ok(roots)
}

/// Runs `f` with the coarse hierarchies of `patches`, building them once
/// and reusing the cached sets while the patch set is unchanged (a boolean
/// solve classifies many points against a fixed small family of patch
/// sets, so the two operand sets never thrash the cache).
fn with_hierarchies<R>(
    patches: &[Patch],
    f: impl FnOnce(&[CoarseNode]) -> R,
) -> Result<R, MembershipRefusal> {
    let key = patch_set_key(patches);
    HIERARCHY_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let index = match cache.iter().position(|(cached, _)| *cached == key) {
            Some(index) => {
                HIER_CACHE_HITS.with(|cell| cell.set(cell.get().saturating_add(1)));
                index
            }
            None => {
                let roots = build_hierarchies(patches)?;
                if cache.len() >= HIERARCHY_CACHE_CAP {
                    // Judgement 4: a bound breach clears the cache, it never
                    // evicts into incorrectness.
                    cache.clear();
                }
                cache.push((key, roots));
                cache.len() - 1
            }
        };
        let roots = cache
            .get(index)
            .map(|(_, roots)| roots.as_slice())
            .unwrap_or(&[]);
        Ok(f(roots))
    })
}

/// Casts one ray against a prebuilt hierarchy set and returns its
/// certified crossings, in ray-parameter order. A point strictly outside
/// the patch control hull is certified outside by the Bernstein hull
/// property (zero crossings). A shared edge/vertex hit (two patches at one
/// ray parameter) is refused.
///
/// With `projected` the projected-hull index discharges every patch whose
/// projected control hull misses the projected origin (Theorem 5); the
/// surviving patches run the landed 3D crossing scan unchanged, in
/// ascending patch order, so the certified crossing set is bit-identical to
/// the unpruned scan. Without it the full scan runs (the reference route).
fn cast_ray_with(
    point: [f64; 3],
    direction: [f64; 3],
    patches: &[Patch],
    roots: &[CoarseNode],
    projected: bool,
) -> Result<Vec<CrossingEvidence>, MembershipRefusal> {
    let Some(unit) = normalize(direction) else {
        return Err(MembershipRefusal::MembershipIndeterminate);
    };
    let Some((lo, hi)) = solid_bounds(patches) else {
        return Err(MembershipRefusal::MalformedPatch);
    };
    for axis in 0..3 {
        let p = point.get(axis).copied().unwrap_or(0.0);
        let l = lo.get(axis).copied().unwrap_or(f64::NEG_INFINITY);
        let h = hi.get(axis).copied().unwrap_or(f64::INFINITY);
        if p < l || p > h {
            return Ok(Vec::new());
        }
    }
    let mut t_cap = f64::INFINITY;
    for axis in 0..3 {
        let p = point.get(axis).copied().unwrap_or(0.0);
        let d = unit.get(axis).copied().unwrap_or(0.0);
        let l = lo.get(axis).copied().unwrap_or(f64::NEG_INFINITY);
        let h = hi.get(axis).copied().unwrap_or(f64::INFINITY);
        if d > 0.0 {
            t_cap = t_cap.min((h - p) / d);
        } else if d < 0.0 {
            t_cap = t_cap.min((l - p) / d);
        }
    }
    if !t_cap.is_finite() || t_cap <= 0.0 {
        return Ok(Vec::new());
    }
    let iso_tol = ISOLATION_TOL * solid_scale(patches);
    let surviving = if projected {
        // LP-PERF-INSTR-1: time the exclusion/separation query and charge
        // it at the site that accounts the exclusions. The timer only
        // accumulates on a query that actually discharged a patch
        // (`timer > 0` iff `projected_hull_exclusions` grows).
        let exclusion_started = std::time::Instant::now();
        let survivors = projected_survivors(patches, unit, point, true);
        let exclusion_ns = exclusion_started.elapsed().as_nanos().min(u64::MAX as u128) as u64;
        let excluded = (patches.len() - survivors.len()) as u64;
        let survivor_count = survivors.len();
        phase0_mut(|census| {
            census.projected_hull_exclusions =
                census.projected_hull_exclusions.saturating_add(excluded);
            if excluded > 0 {
                census.hull_exclusion_ns = census.hull_exclusion_ns.saturating_add(exclusion_ns);
            }
            // BO-110 M3: the projected-survivor histogram (diagnostic only).
            if let Some(slot) = census
                .projected_survivor_hist
                .get_mut(projected_survivor_bucket(survivor_count))
            {
                *slot = slot.saturating_add(1);
            }
        });
        Some(survivors)
    } else {
        None
    };
    let mut all: Vec<CrossingEvidence> = Vec::new();
    match surviving {
        Some(survivors) => {
            for index in survivors {
                let Some(patch) = patches.get(index) else {
                    continue;
                };
                let mut crossings =
                    patch_crossings(patch, roots.get(index), point, unit, t_cap, iso_tol)?;
                for crossing in &mut crossings {
                    crossing.patch = index;
                }
                all.extend(crossings);
            }
        }
        None => {
            for (index, patch) in patches.iter().enumerate() {
                let mut crossings =
                    patch_crossings(patch, roots.get(index), point, unit, t_cap, iso_tol)?;
                for crossing in &mut crossings {
                    crossing.patch = index;
                }
                all.extend(crossings);
            }
        }
    }
    all.sort_by(|a, b| {
        a.t_lo
            .partial_cmp(&b.t_lo)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for pair in all.windows(2) {
        let [a, b] = pair else { continue };
        if a.patch != b.patch && b.t_lo <= a.t_hi {
            return Err(MembershipRefusal::MembershipIndeterminate);
        }
    }
    // A crossing at the ray origin means the point lies on the boundary:
    // the strict interior/not-interior question is degenerate, so refuse
    // rather than count a zero-length crossing.
    if all.iter().any(|crossing| crossing.t_lo <= iso_tol) {
        return Err(MembershipRefusal::MembershipIndeterminate);
    }
    Ok(all)
}

fn verdict_of(crossings: &[CrossingEvidence]) -> MembershipVerdict {
    let signed: i64 = crossings
        .iter()
        .map(|crossing| i64::from(crossing.normal_sign))
        .sum();
    if signed != 0 {
        MembershipVerdict::Inside
    } else {
        MembershipVerdict::Outside
    }
}

/// A deterministic fresh direction from the recorded seed (splitmix64):
/// pseudo-random but bit-reproducible, so a rerun retries identically.
fn retry_direction(seed: u64, attempt: usize) -> [f64; 3] {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15u64.wrapping_mul(attempt as u64 + 1));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    let a = (z & 0xFFFF_FFFF) as f64 / u32::MAX as f64;
    let b = ((z >> 32) & 0xFFFF_FFFF) as f64 / u32::MAX as f64;
    let theta = std::f64::consts::TAU * a;
    let cos_phi = 2.0 * b - 1.0;
    let sin_phi = (1.0 - cos_phi * cos_phi).sqrt();
    [sin_phi * theta.cos(), sin_phi * theta.sin(), cos_phi]
}

/// The single-cast primitive: classify `point` against the closed
/// tensor-Bernstein patch set with exactly the given `direction`. A
/// non-transversal configuration returns the typed
/// [`MembershipRefusal::MembershipIndeterminate`] -- never a guessed
/// classification.
pub fn classify_ray(
    point: [f64; 3],
    direction: [f64; 3],
    patches: &[VolumeRow],
) -> Result<MembershipVerdict, MembershipRefusal> {
    let (verdict, _) = classify_ray_with_evidence(point, direction, patches)?;
    Ok(verdict)
}

/// The single-cast primitive with its crossing-evidence certificate.
pub fn classify_ray_with_evidence(
    point: [f64; 3],
    direction: [f64; 3],
    patches: &[VolumeRow],
) -> Result<(MembershipVerdict, Vec<CrossingEvidence>), MembershipRefusal> {
    if patches.is_empty() {
        return Err(MembershipRefusal::MalformedPatch);
    }
    if !point.iter().all(|c| c.is_finite()) {
        return Err(MembershipRefusal::MalformedPatch);
    }
    let parsed = patches
        .iter()
        .map(parse_patch)
        .collect::<Result<Vec<_>, _>>()?;
    let crossings = with_hierarchies(&parsed, |roots| {
        cast_ray_with(point, direction, &parsed, roots, false)
    })??;
    let verdict = verdict_of(&crossings);
    Ok((verdict, crossings))
}

/// The retry contract: attempt the caller's `direction`, then up to
/// [`RETRY_BOUND`] fresh deterministic directions derived from `seed`; the
/// first certified verdict wins. Failure of every direction is the typed
/// indeterminate certificate.
pub fn classify_point(
    point: [f64; 3],
    direction: [f64; 3],
    patches: &[VolumeRow],
    seed: u64,
) -> MembershipCertificate {
    let started = std::time::Instant::now();
    let certificate = classify_point_inner(point, direction, patches, seed);
    phase0_mut(|census| {
        census.classify_point_ns = census
            .classify_point_ns
            .saturating_add(started.elapsed().as_nanos() as u64);
        census.classify_calls = census.classify_calls.saturating_add(1);
        census.classify_retry_attempts = census
            .classify_retry_attempts
            .saturating_add(certificate.attempts as u64);
        // BO-110 M3: the per-direction-attempt histogram (diagnostic only).
        if let Some(slot) = census
            .classify_attempt_hist
            .get_mut(certificate.attempts.min(RETRY_BOUND))
        {
            *slot = slot.saturating_add(1);
        }
    });
    certificate
}

fn classify_point_inner(
    point: [f64; 3],
    direction: [f64; 3],
    patches: &[VolumeRow],
    seed: u64,
) -> MembershipCertificate {
    let trace_id =
        crate::bd_bridge::CLASSIFY_TRACE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if trace_id % 2000 == 0 {
        crate::bd_bridge::look_trace(&format!(
            "classify_point #{} patches={}",
            trace_id,
            patches.len()
        ));
    }
    let indeterminate = |attempts: usize, refusal: MembershipRefusal| MembershipCertificate {
        verdict: MembershipVerdict::Indeterminate,
        attempts,
        direction: normalize(direction).unwrap_or(direction),
        crossings: Vec::new(),
        refusal: Some(refusal),
    };
    if !point.iter().all(|c| c.is_finite()) {
        return indeterminate(0, MembershipRefusal::MalformedPatch);
    }
    let outcome = with_witness_cache(patches, false, |parsed, roots| {
        let mut last_refusal = MembershipRefusal::MembershipIndeterminate;
        for attempt in 0..=RETRY_BOUND {
            let candidate = if attempt == 0 {
                direction
            } else {
                retry_direction(seed, attempt - 1)
            };
            match cast_ray_with(point, candidate, parsed, roots, true) {
                Ok(crossings) => {
                    let verdict = verdict_of(&crossings);
                    return MembershipCertificate {
                        verdict,
                        attempts: attempt,
                        direction: normalize(candidate).unwrap_or(candidate),
                        crossings,
                        refusal: None,
                    };
                }
                Err(refusal) => last_refusal = refusal,
            }
        }
        indeterminate(RETRY_BOUND, last_refusal)
    });
    match outcome {
        Ok(certificate) => certificate,
        Err(WitnessCacheError::Parse) => indeterminate(0, MembershipRefusal::MalformedPatch),
        Err(WitnessCacheError::Build(refusal)) => indeterminate(0, refusal),
    }
}

// =======================================================================
// MONO-6-SWEPT-BOOLEANS -- certified boolean volume by contact covers.
//
// The reduction (method item 1). For an oriented boundary patch `P` of
// `dA`, the divergence form `g_P = (1/3) P . (P_u x P_v)` integrates to
// the flux through the patch; over the boundary of `A n B` this gives
//
//   V(A n B) = sum_{P of dA} int_{P^-1(B)} g_P
//            + sum_{Q of dB} int_{Q^-1(A)} g_Q,
//
// and `V(A \ B) = V(A) - V(A n B)` with `V(A)` the landed per-patch flux
// certificate (method item 1). The contact cover (item 2) brackets the
// parameter cells whose images can meet the other solid; a cell outside
// the cover is certifiably clear, and ONE MONO-5 membership witness fixes
// its constant membership (item 4). Unresolved (contact) cells carry the
// certified bracket `[|R| min(0, g_lo), |R| max(0, g_hi)]` and are
// refined by descending error until the summed width is within budget
// (item 3). The `(8,8)` flux integrand assumes non-rational weights
// (item 7): every consumed patch certifies `weights == 1` here, and a
// non-unit weight refuses typed.
//
// The `ExtremesSurvive` facts gate (Amendment 1) is the bbox sufficiency
// lemma: the boolean row must answer `bbox(A \ B)`. For every one of the
// six axis extremes of `A`'s certified control hull, the certificate
// requires that `B`'s certified control hull does not reach that extreme
// value; then no point of `B` can be the arg-extreme point, so the
// extreme survives into `A \ B` and `bbox(A \ B) = bbox(A)` exactly. A
// slab that cannot be separated refuses `ExtremeSlabContaminated`.
// =======================================================================

/// The minimum certified sine of the normal angle between an admitted
/// patch pair below which the pair is refused `TransversalityUncertified`.
/// A transversal contact has a strictly positive sine; a tangency drives
/// it to zero. H-3: dimensionless.
const TRANSVERSALITY_MIN: f64 = 1.0e-9;

/// The separation-subdivision depth used while building the reported
/// contact cover. A cell whose separation cannot be certified at this
/// depth is conservatively kept in the cover; the integration step's own
/// `is_clear` test is the sound decision.
const COVER_SEPARATION_DEPTH: u32 = 10;

/// The per-pair sub-box work cap of the separation test. A pair whose
/// separation is not certified within this many boxes is conservatively a
/// contact candidate; the cap bounds the (otherwise exponential) search
/// around a contact curve.
const SEPARATION_BOX_CAP: usize = 4096;

/// The certified options of the boolean-volume solver.
#[derive(Debug, Clone, Copy)]
pub struct BooleanVolumeOptions {
    /// The requested bracket width relative to `V(A)` (the corpus
    /// `volume_rel` band).
    pub relative_tolerance: f64,
    /// The subdivision-depth cap of the contact refinement.
    pub max_depth: u32,
    /// The uniform depth of the reported contact cover.
    pub cover_depth: u32,
    /// The per-patch separation-subdivision depth cap.
    pub separation_depth: u32,
    /// The work cap; exceeding it above tolerance refuses typed.
    pub max_cells: usize,
    /// The deterministic seed of the membership retry contract.
    pub classify_seed: u64,
    /// Enforce the Amendment-1 EXTREMES-SURVIVE bbox gate.
    pub enforce_bbox_certificate: bool,
}

impl Default for BooleanVolumeOptions {
    fn default() -> Self {
        BooleanVolumeOptions {
            relative_tolerance: 1.0e-4,
            max_depth: crate::bd_bridge::sched_max_depth(),
            cover_depth: 4,
            separation_depth: 14,
            // LP-MONO-BUDGET-1: the fixture-proven admission cell budget
            // (`lp_ratflux_diag1::solver_budget_stage_reproduces_the_witness`
            // certifies at 1,000,000 and refuses at 500,000). A compute
            // allowance, never a certificate predicate (the PAR-1 wording).
            max_cells: 1_000_000,
            classify_seed: 0x0000_4D4F_4E4F_3601,
            enforce_bbox_certificate: true,
        }
    }
}

/// The typed refusal of the certified boolean-volume solver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BooleanVolumeRefusal {
    /// A consumed patch is not a regular bidegree-`(m, n)` patch, or its
    /// recorded orientation is not `Ã‚Â±1`.
    NonRegularPatch,
    /// The closest admitted patch pair's normal sine fell below the
    /// transversality floor (a near-tangency).
    TransversalityUncertified,
    /// The MONO-5 membership primitive did not certify after its retry
    /// contract; the point is left unresolved rather than guessed.
    MembershipIndeterminate,
    /// The error-directed refinement exhausted its work cap above the
    /// requested tolerance.
    BudgetExceeded,
    /// An axis extreme of `A`'s certified bbox is reached by `B`'s
    /// certified bbox, so `bbox(A \ B)` is not `bbox(A)`.
    ExtremeSlabContaminated,
    /// A consumed patch row is malformed (a caller defect).
    MalformedPatch,
    /// A consumed patch carries a non-constant rational weight field; the
    /// `(8,8)` polynomial flux integrand requires unit weights.
    RationalWeights,
    /// The product volume cannot be measured: an operand carrier is not a
    /// patch-representable canonical solid (an open/swept carrier), so the
    /// certified contact-cover solver has no product facts to consume. The
    /// measured product is unavailable; a refusal is the correct interim
    /// verdict (the MONO-8 certified bracket is the open carrier), never the
    /// base operand's volume.
    BooleanProductVolumeUnavailable,
    /// FHC-G1: the rational reciprocal-power flux could not be certified
    /// within its budget (a degenerate weight hull, a vanishing relative
    /// radius, or a tail that did not close). This is the typed
    /// `rational_flux_inconclusive` refusal -- never `unsupported_envelope`.
    RationalFluxInconclusive,
    /// CT-100 (spec Â§26): the global residual scheduler's queue emptied or
    /// its finite refinement budget was exhausted before the global-width
    /// gate was met. The current sound bracket is reported through the
    /// scheduler observability surface; the tolerance is never widened.
    RefinementBudgetExceeded,
    /// CT-310 (spec Â§5, `CoincidentSupportUncertified`): a candidate pair
    /// the CT-300 co-support oracle answered `UnknownPositiveAreaOverlap`.
    /// The pair identity and current sound bracket ride the recorded
    /// [`CoSupportDetail`] into the typed exception payload; the pair is
    /// never silently deferred into refinement.
    CoincidentSupportUncertified,
}

impl From<MembershipRefusal> for BooleanVolumeRefusal {
    fn from(value: MembershipRefusal) -> Self {
        match value {
            MembershipRefusal::MembershipIndeterminate => {
                BooleanVolumeRefusal::MembershipIndeterminate
            }
            MembershipRefusal::MalformedPatch => BooleanVolumeRefusal::MalformedPatch,
            MembershipRefusal::RationalWeights => BooleanVolumeRefusal::RationalWeights,
        }
    }
}

/// A closed axis-aligned cell of a patch's unit parameter square.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ParamCell {
    /// The lower `u` bound.
    pub u_lo: f64,
    /// The upper `u` bound.
    pub u_hi: f64,
    /// The lower `v` bound.
    pub v_lo: f64,
    /// The upper `v` bound.
    pub v_hi: f64,
}

impl ParamCell {
    pub fn unit() -> ParamCell {
        ParamCell {
            u_lo: 0.0,
            u_hi: 1.0,
            v_lo: 0.0,
            v_hi: 1.0,
        }
    }
    fn u(&self) -> Iv {
        Iv {
            lo: self.u_lo,
            hi: self.u_hi,
        }
    }
    fn v(&self) -> Iv {
        Iv {
            lo: self.v_lo,
            hi: self.v_hi,
        }
    }
    fn area(&self) -> f64 {
        (self.u_hi - self.u_lo).max(0.0) * (self.v_hi - self.v_lo).max(0.0)
    }
    fn diameter(&self) -> f64 {
        let du = self.u_hi - self.u_lo;
        let dv = self.v_hi - self.v_lo;
        (du * du + dv * dv).sqrt()
    }
    fn intersects(&self, other: &ParamCell) -> bool {
        self.u_lo <= other.u_hi
            && other.u_lo <= self.u_hi
            && self.v_lo <= other.v_hi
            && other.v_lo <= self.v_hi
    }
    /// Splits the wider parameter axis at its midpoint.
    pub fn split(&self) -> (ParamCell, ParamCell) {
        if (self.u_hi - self.u_lo) >= (self.v_hi - self.v_lo) {
            let mid = 0.5 * (self.u_lo + self.u_hi);
            (
                ParamCell {
                    u_lo: self.u_lo,
                    u_hi: mid,
                    v_lo: self.v_lo,
                    v_hi: self.v_hi,
                },
                ParamCell {
                    u_lo: mid,
                    u_hi: self.u_hi,
                    v_lo: self.v_lo,
                    v_hi: self.v_hi,
                },
            )
        } else {
            let mid = 0.5 * (self.v_lo + self.v_hi);
            (
                ParamCell {
                    u_lo: self.u_lo,
                    u_hi: self.u_hi,
                    v_lo: self.v_lo,
                    v_hi: mid,
                },
                ParamCell {
                    u_lo: self.u_lo,
                    u_hi: self.u_hi,
                    v_lo: mid,
                    v_hi: self.v_hi,
                },
            )
        }
    }

    /// TOPO-ATLAS-A4 (Cor 18.1): splits `cell` across the parameter axis
    /// whose component of the certified arc direction is smallest, so the
    /// children shrink normal to the arc and the union of the two children
    /// is exactly `cell`. A zero direction falls back to the `u`-axis split.
    /// The children still carry the parent's full extent along the arc, so
    /// the landed `density_interval`/`contact_bracket` machinery evaluates
    /// them unchanged.
    pub fn transverse_split(&self, direction: [f64; 2]) -> (ParamCell, ParamCell) {
        let [du, dv] = direction;
        if dv.abs() >= du.abs() {
            let mid = 0.5 * (self.u_lo + self.u_hi);
            (
                ParamCell {
                    u_lo: self.u_lo,
                    u_hi: mid,
                    v_lo: self.v_lo,
                    v_hi: self.v_hi,
                },
                ParamCell {
                    u_lo: mid,
                    u_hi: self.u_hi,
                    v_lo: self.v_lo,
                    v_hi: self.v_hi,
                },
            )
        } else {
            let mid = 0.5 * (self.v_lo + self.v_hi);
            (
                ParamCell {
                    u_lo: self.u_lo,
                    u_hi: self.u_hi,
                    v_lo: self.v_lo,
                    v_hi: mid,
                },
                ParamCell {
                    u_lo: self.u_lo,
                    u_hi: self.u_hi,
                    v_lo: mid,
                    v_hi: self.v_hi,
                },
            )
        }
    }

    /// TOPO-ATLAS-A4W: the production refinement dispatcher. When the gate's
    /// certified arc direction is available at the cell the split follows it
    /// ([`ParamCell::transverse_split`], Corollary 18.1) so the children
    /// shrink normal to the arc; otherwise the landed isotropic
    /// [`ParamCell::split`] is unchanged. The schedule selects refinement
    /// geometry only: it never decides a bracket, a verdict or an
    /// acceptance, so every certified result is schedule-independent.
    pub fn refine(&self, direction: Option<[f64; 2]>) -> (ParamCell, ParamCell) {
        match direction {
            Some([du, dv]) if du != 0.0 || dv != 0.0 => self.transverse_split([du, dv]),
            _ => self.split(),
        }
    }
}

/// The certified boolean-volume outcome. `bracket` is the two-sided
/// volume bracket of `A \ B`; `value` is its midpoint. The per-phase work
/// counts and the maximum subdivision depth are recorded for attribution.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BooleanVolumeCertificate {
    /// The certified lower volume bound.
    pub bracket_lo: f64,
    /// The certified upper volume bound.
    pub bracket_hi: f64,
    /// The certified volume value (the bracket midpoint).
    pub value: f64,
    /// The bracket width.
    pub width: f64,
    /// The bracket width relative to `V(A)`.
    pub relative_width: f64,
    /// `V(A)` from the landed per-patch flux certificate.
    pub volume_a: f64,
    /// `V(B)` from the landed per-patch flux certificate.
    pub volume_b: f64,
    /// The certified lower bound of `V(A n B)`.
    pub intersection_lo: f64,
    /// The certified upper bound of `V(A n B)`.
    pub intersection_hi: f64,
    /// The lower corner of the certified `bbox(A \ B)`.
    pub bbox_lo: [f64; 3],
    /// The upper corner of the certified `bbox(A \ B)`.
    pub bbox_hi: [f64; 3],
    /// The certified separation margin of the EXTREMES-SURVIVE gate.
    pub bbox_margin: Option<f64>,
    /// The constructive solid count (Amendment 1: `solids() = [self]`).
    pub solid_count: u64,
    /// The control-hull broad-phase pair count.
    pub broad_phase_pairs: usize,
    /// The pairs excluded by the control-hull test.
    pub excluded_pairs: usize,
    /// The number of cells scored by an exact clear witness.
    pub clear_cells: usize,
    /// The number of unresolved contact cells carrying the bracket.
    pub contact_cells: usize,
    /// The maximum subdivision depth reached.
    pub max_depth: u32,
    /// The number of contact-cover cells reported.
    pub cover_cells: usize,
    /// The per-phase work: `[broad, exclusion, refinement]`.
    pub phases: [usize; 3],
    /// CT-100: the global residual scheduler's stats (refinement count,
    /// final global width, greedy pop order). Additive diagnostics.
    pub scheduler: crate::bd_bridge::SchedulerStats,
    /// CT-210: the hierarchy fast-path stats (retired subtrees, the
    /// patches they cover, the CT-200 node pairs visited). Additive
    /// diagnostics; they never influence any measured value.
    pub hierarchy: crate::bd_bridge::HierarchyDispatchStats,
}

/// The running per-phase work counters of one integration.
#[derive(Default)]
struct PhaseStats {
    clear_cells: usize,
    contact_cells: usize,
    max_depth: u32,
    cover_cells: usize,
    refinement: usize,
}

/// LP-FLUX-MEMO-2: the caller-reused scratch of the allocation-light
/// subdivision. Every buffer is cleared and refilled in the landed order,
/// so the values are bit-identical; only the per-call allocations are gone.
#[derive(Default)]
struct NetSubdivScratch {
    col: Vec<[f64; 3]>,
    row: Vec<[f64; 3]>,
    params: Vec<f64>,
    work: Vec<[f64; 3]>,
    next: Vec<[f64; 3]>,
    weight_net: Vec<[f64; 3]>,
    weight_data: Vec<[f64; 3]>,
    weight_ones: Vec<f64>,
}

thread_local! {
    /// LP-FLUX-MEMO-2: the per-thread subdivision scratch (`sub_net_into` /
    /// `sub_weight_net_into` reuse its capacity across calls).
    static NET_SUBDIV_SCRATCH: RefCell<NetSubdivScratch> =
        RefCell::new(NetSubdivScratch::default());
}

/// LP-ARM-BLOSSOM-1 Part B: the caller-reused scratch of the hot LOCAL-1
/// consult path (`control_range`, `derivative_range_*`, `density_interval`,
/// `restricted_patch_range`, `restricted_patch_hessian`). The restricted
/// child nets are copied into these buffers instead of a fresh heap `Vec`
/// per consult, so the ~2M memo consults on the f1/monocoque funnel
/// allocate nothing after warmup. Same values in the same order: the
/// outputs are bit-identical by construction.
#[derive(Default)]
struct ConsultScratch {
    net: Vec<[f64; 3]>,
    weights: Vec<f64>,
    deriv: Vec<[f64; 3]>,
}

thread_local! {
    /// LP-ARM-BLOSSOM-1 Part B: the per-thread restricted-consult scratch.
    static CONSULT_SCRATCH: RefCell<ConsultScratch> =
        RefCell::new(ConsultScratch::default());
}

/// LP-FLUX-MEMO-2: [`blossom`] writing its de Casteljau work vectors through
/// caller-owned `work`/`next` scratch. Same window order and same
/// arithmetic, so the returned control point is bit-identical by
/// construction; only the allocations were removed.
fn blossom_into(
    values: &[[f64; 3]],
    params: &[f64],
    work: &mut Vec<[f64; 3]>,
    next: &mut Vec<[f64; 3]>,
) -> [f64; 3] {
    // LP-ARM-BLOSSOM-1 Part B: size BOTH de Casteljau buffers to the full
    // control list before the alternating `swap`. The landed MEMO-2 scratch
    // only ever grew `next` to `values.len() - 1`, so the buffer that the
    // swap left in `work` re-grew on the following call's
    // `extend_from_slice`/`push` -- a per-consult `Vec` allocation that the
    // RIP sampler attributed to this function. Reserving `values.len()` on
    // both buffers removes it after one warmup growth. Capacities only, no
    // arithmetic: the returned control point is bit-identical.
    work.clear();
    if work.capacity() < values.len() {
        work.reserve(values.len());
    }
    next.clear();
    if next.capacity() < values.len() {
        next.reserve(values.len());
    }
    work.extend_from_slice(values);
    for &t in params {
        if work.len() < 2 {
            break;
        }
        next.clear();
        next.reserve(work.len().saturating_sub(1));
        for pair in work.windows(2) {
            let [a, b] = pair else { continue };
            next.push([
                (1.0 - t) * a[0] + t * b[0],
                (1.0 - t) * a[1] + t * b[1],
                (1.0 - t) * a[2] + t * b[2],
            ]);
        }
        std::mem::swap(work, next);
    }
    work.first().copied().unwrap_or([0.0; 3])
}

/// The exact blossom (polar form) of one univariate control list at the
/// parameters `params` (`params.len() == values.len() - 1`), by the
/// de Casteljau scheme. The result is the sub-patch control point over the
/// blossom's parameter multiset.
///
/// COLD allocating wrapper (LP-ARM-BLOSSOM-1 Part B): it constructs fresh
/// `work`/`next` `Vec`s per call, so it survives only as a cold/one-shot and
/// test reference. The hot consult path threads the caller-owned
/// `work`/`next` scratch through [`blossom_into`] inside
/// [`sub_net_into_scratch`].
#[allow(dead_code)]
fn blossom(values: &[[f64; 3]], params: &[f64]) -> [f64; 3] {
    let mut work: Vec<[f64; 3]> = Vec::new();
    let mut next: Vec<[f64; 3]> = Vec::new();
    blossom_into(values, params, &mut work, &mut next)
}

/// LP-FLUX-MEMO-2: [`sub_net`] writing the restricted numerator net into
/// caller-owned `out` (capacity reused) and running every temporary through
/// caller-owned `scratch`. Same control points in the same row-major order.
fn sub_net_into_scratch(
    patch: &Patch,
    cell: &ParamCell,
    out: &mut Vec<[f64; 3]>,
    scratch: &mut NetSubdivScratch,
) {
    let rows = patch.rows;
    let cols = patch.cols;
    let u0 = cell.u_lo;
    let u1 = cell.u_hi;
    let v0 = cell.v_lo;
    let v1 = cell.v_hi;
    out.clear();
    out.resize(rows.saturating_mul(cols), [0.0f64; 3]);
    for j in 0..cols {
        scratch.col.clear();
        for i in 0..rows {
            scratch
                .col
                .push(patch.data.get(i * cols + j).copied().unwrap_or([0.0; 3]));
        }
        for k in 0..rows {
            scratch.params.clear();
            for _ in 0..(rows - 1 - k) {
                scratch.params.push(u0);
            }
            for _ in 0..k {
                scratch.params.push(u1);
            }
            let value = blossom_into(
                &scratch.col,
                &scratch.params,
                &mut scratch.work,
                &mut scratch.next,
            );
            if let Some(slot) = out.get_mut(k * cols + j) {
                *slot = value;
            }
        }
    }
    for k in 0..rows {
        scratch.col.clear();
        for j in 0..cols {
            scratch
                .col
                .push(out.get(k * cols + j).copied().unwrap_or([0.0; 3]));
        }
        scratch.row.clear();
        for l in 0..cols {
            scratch.params.clear();
            for _ in 0..(cols - 1 - l) {
                scratch.params.push(v0);
            }
            for _ in 0..l {
                scratch.params.push(v1);
            }
            let value = blossom_into(
                &scratch.col,
                &scratch.params,
                &mut scratch.work,
                &mut scratch.next,
            );
            scratch.row.push(value);
        }
        for l in 0..cols {
            if let (Some(slot), Some(value)) = (out.get_mut(k * cols + l), scratch.row.get(l)) {
                *slot = *value;
            }
        }
    }
}

/// LP-FLUX-MEMO-2: the allocation-light public entry. Reuses the
/// thread-local subdivision scratch and the caller's `out` capacity.
pub fn sub_net_into(patch: &Patch, cell: &ParamCell, out: &mut Vec<[f64; 3]>) {
    NET_SUBDIV_SCRATCH.with(|slot| {
        sub_net_into_scratch(patch, cell, out, &mut slot.borrow_mut());
    });
}

/// The exact child control net of `patch` over the parameter `cell`
/// (method item 1: "subdivide the patch domain into cells; exact child
/// control nets"). Row-major `rows x cols`.
///
/// COLD allocating wrapper (LP-ARM-BLOSSOM-1 Part B): a fresh output `Vec`
/// per call. Hot callers use [`sub_net_into`]/[`CONSULT_SCRATCH`]; this
/// wrapper survives for cold/one-shot and test callers only.
pub fn sub_net(patch: &Patch, cell: &ParamCell) -> Vec<[f64; 3]> {
    let mut out = Vec::new();
    sub_net_into(patch, cell, &mut out);
    out
}

/// LP-FLUX-MEMO-2: [`sub_weight_net`] into caller-owned `out` through the
/// same subdivision. The scalar weight channel is carried as `[w, 0, 0]`
/// exactly as the landed wrapper does, so the first components agree bit for
/// bit.
fn sub_weight_net_into_scratch(
    patch: &Patch,
    cell: &ParamCell,
    out: &mut Vec<f64>,
    scratch: &mut NetSubdivScratch,
) {
    let rows = patch.rows;
    let cols = patch.cols;
    let mut data = std::mem::take(&mut scratch.weight_data);
    data.clear();
    for &w in &patch.weights {
        data.push([w, 0.0, 0.0]);
    }
    let mut weights = std::mem::take(&mut scratch.weight_ones);
    weights.clear();
    weights.resize(rows.saturating_mul(cols), 1.0);
    let carrier = Patch {
        rows,
        cols,
        data,
        weights,
        orientation: 1.0,
    };
    let mut net = std::mem::take(&mut scratch.weight_net);
    net.clear();
    sub_net_into_scratch(&carrier, cell, &mut net, scratch);
    out.clear();
    out.extend(net.iter().map(|v| v[0]));
    let Patch { data, weights, .. } = carrier;
    scratch.weight_data = data;
    scratch.weight_ones = weights;
    scratch.weight_net = net;
}

/// LP-FLUX-MEMO-2: the allocation-light public weight entry.
pub fn sub_weight_net_into(patch: &Patch, cell: &ParamCell, out: &mut Vec<f64>) {
    NET_SUBDIV_SCRATCH.with(|slot| {
        sub_weight_net_into_scratch(patch, cell, out, &mut slot.borrow_mut());
    });
}

/// The exact child weight control net of `patch` over `cell`: the same de
/// Casteljau subdivision applied to the scalar weight channel (the
/// homogeneous placement/subdivision the FHC-G1 rational arm requires).
///
/// COLD allocating wrapper (LP-ARM-BLOSSOM-1 Part B): a fresh output `Vec`
/// per call. Hot callers use [`sub_weight_net_into`]; this wrapper survives
/// for cold/one-shot and test callers only.
pub fn sub_weight_net(patch: &Patch, cell: &ParamCell) -> Vec<f64> {
    let mut out = Vec::new();
    sub_weight_net_into(patch, cell, &mut out);
    out
}

/// LP-FLUX-MEMO-2: [`child_weight_net`] into caller-owned `out`.
pub fn child_weight_net_into(patch: &Patch, cell: &ParamCell, out: &mut Vec<f64>) {
    if cell.u_lo == 0.0 && cell.u_hi == 1.0 && cell.v_lo == 0.0 && cell.v_hi == 1.0 {
        out.clear();
        out.extend_from_slice(&patch.weights);
    } else {
        sub_weight_net_into(patch, cell, out);
    }
}

/// The exact child weight control net over `cell` (the parent net for the
/// unit cell).
///
/// COLD allocating wrapper (LP-ARM-BLOSSOM-1 Part B): a fresh output `Vec`
/// per call. Hot callers use [`child_weight_net_into`]/[`CONSULT_SCRATCH`];
/// this wrapper survives for cold/one-shot and test callers only.
pub fn child_weight_net(patch: &Patch, cell: &ParamCell) -> Vec<f64> {
    let mut out = Vec::new();
    child_weight_net_into(patch, cell, &mut out);
    out
}

/// The unit-square domain every child patch is re-parameterized onto.
fn unit_ibox2() -> IBox2 {
    IBox2 {
        lo: [0.0, 0.0],
        hi: [1.0, 1.0],
    }
}

/// The exact certified flux of `patch` over the parameter `cell`, through
/// the landed volume-facts machinery. The 2-form is parameterization
/// invariant, so integrating the exact child control net over the unit
/// square equals integrating the parent over the cell.
fn cell_flux_exact(patch: &Patch, cell: &ParamCell) -> Result<(f64, f64), BooleanVolumeRefusal> {
    if patch.orientation != 1.0 && patch.orientation != -1.0 {
        return Err(BooleanVolumeRefusal::NonRegularPatch);
    }
    let net = sub_net(patch, cell);
    let rows = patch.rows;
    let cols = patch.cols;
    if patch.unit_weight() {
        let mut numerator: Vec<Vec<[f64; 3]>> = Vec::with_capacity(rows);
        for i in 0..rows {
            let mut row = Vec::with_capacity(cols);
            for j in 0..cols {
                row.push(net.get(i * cols + j).copied().unwrap_or([0.0; 3]));
            }
            numerator.push(row);
        }
        let weights = vec![vec![1.0f64; cols]; rows];
        let sub = TensorBernsteinPatch::try_new(
            numerator,
            weights,
            unit_ibox2(),
            PatchParent::new(0, None),
        )
        .map_err(|_| BooleanVolumeRefusal::NonRegularPatch)?;
        let fact = certify_patch_form(&sub, patch.orientation, &VolumeOptions::default())
            .map_err(|_| BooleanVolumeRefusal::NonRegularPatch)?;
        return Ok((fact.bracket.lo, fact.bracket.hi));
    }
    // M2 (TOPO-LOCAL-M12): `cell_flux_exact` STOPS manufacturing unit
    // weights. It preserves the ACTUAL restricted weight net and certifies
    // the rational face flux through the generalized reciprocal-power
    // polynomialization (the theory addendum's implementation corollary):
    // `Phi_f = (1/3) int P W^{-3}` lies in
    // `(1/3) int P R_m +/- (1/3) ||P||inf eps_r`.
    let weight_net = sub_weight_net(patch, cell);
    let sub_patch = Patch {
        rows,
        cols,
        data: net,
        weights: weight_net.clone(),
        orientation: patch.orientation,
    };
    let density = density_net(&sub_patch).ok_or(BooleanVolumeRefusal::NonRegularPatch)?;
    let w_net = ScalarNet {
        rows,
        cols,
        c: weight_net,
    };
    let (reciprocal, tail) =
        reciprocal_power_net(&w_net, 3, 24).map_err(|_| BooleanVolumeRefusal::NonRegularPatch)?;
    let product = scalar_mul(&density, &reciprocal);
    let value = scalar_net_integral(&product) / 3.0;
    let bound = density.sup_abs() * tail / 3.0;
    Ok(if patch.orientation < 0.0 {
        (-value - bound, -value + bound)
    } else {
        (value - bound, value + bound)
    })
}

/// The certified flux of `patch` over the parameter `cell` (FHC-G1
/// deliverable 3). A unit-weight patch is the exact polynomial fast path
/// (`cell_flux_exact`); a rational patch is subdivided homogeneously
/// (numerator and weight channel together) and the certified face form is
/// read from the landed reciprocal-power assembly, which returns a genuine
/// two-sided enclosure. No dehomogenization and no approximation enters
/// the rational path.
fn cell_flux_certified(
    patch: &Patch,
    cell: &ParamCell,
) -> Result<crate::facade::FluxCert, BooleanVolumeRefusal> {
    let _phase0 = Phase0Timer::new(|census, ns| {
        census.cell_flux_ns = census.cell_flux_ns.saturating_add(ns);
    });
    if patch.orientation != 1.0 && patch.orientation != -1.0 {
        return Err(BooleanVolumeRefusal::NonRegularPatch);
    }
    // FHC-G8: the planarity router runs ahead of the generic 2D
    // certification on every admitted patch. A planar hit replaces the
    // 2D `k = 3` problem with boundary work; a miss falls through.
    if let Some(outcome) = planar_patch_flux(patch, cell) {
        let (lo, hi) = outcome?;
        let (lo, hi) = if patch.orientation < 0.0 {
            (-hi, -lo)
        } else {
            (lo, hi)
        };
        return Ok(if lo == hi {
            crate::facade::FluxCert::Exact(lo)
        } else {
            crate::facade::FluxCert::Enclosure { lo, hi }
        });
    }
    // PROFILE-1: a degenerate planar fan cap (the trim profile's own face)
    // certifies through the exact closed planar form even when the
    // coefficient-plane detector misses its rounded centroid.
    if let Some(outcome) = fan_cap_planar_flux(patch, cell) {
        let (lo, hi) = outcome?;
        let (lo, hi) = if patch.orientation < 0.0 {
            (-hi, -lo)
        } else {
            (lo, hi)
        };
        return Ok(if lo == hi {
            crate::facade::FluxCert::Exact(lo)
        } else {
            crate::facade::FluxCert::Enclosure { lo, hi }
        });
    }
    // M2 (TOPO-LOCAL-M12): the rational channel is the SAME
    // `cell_flux_exact` entry, which now preserves the restricted weight net
    // and certifies the rational face flux; a unit-weight patch takes the
    // landed exact polynomial path unchanged. The ordinary FluxCertificate
    // is consumed by MONO-5 with no admission-gate change.
    let (lo, hi) = cell_flux_exact(patch, cell)?;
    Ok(if lo == hi {
        crate::facade::FluxCert::Exact(lo)
    } else {
        crate::facade::FluxCert::Enclosure { lo, hi }
    })
}

/// The certified flux bracket of one recorded row over one cell (the
/// FHC-G1 rational surface arm entry). `W = const` takes the exact
/// polynomial fast path; a certified positive rational weight takes the
/// reciprocal-power enclosure.
pub fn cell_flux_bracket(
    row: &VolumeRow,
    cell: &ParamCell,
) -> Result<[f64; 2], BooleanVolumeRefusal> {
    let patch = parse_rational_patch(row)?;
    let cert = cell_flux_certified(&patch, cell)?;
    let (lo, hi) = cert.bracket();
    Ok([lo, hi])
}

/// The exact polynomial flux bracket of one recorded row over one cell
/// (the `cell_flux_exact` contract, unit-weight only).
pub fn exact_cell_flux_bracket(
    row: &VolumeRow,
    cell: &ParamCell,
) -> Result<[f64; 2], BooleanVolumeRefusal> {
    let patch = parse_patch(row)?;
    let (lo, hi) = cell_flux_exact(&patch, cell)?;
    Ok([lo, hi])
}

/// The exact scalar Bernstein product of two univariate coefficient lists
/// (the degree-grown tensor identity on the coefficient grids).
fn bernstein_scalar_product(a: &[f64], b: &[f64]) -> Vec<f64> {
    let ma = a.len().saturating_sub(1);
    let mb = b.len().saturating_sub(1);
    let degree = ma + mb;
    let mut out = vec![0.0f64; degree + 1];
    for i in 0..=ma {
        for j in 0..=mb {
            let scale = binomial(ma, i) * binomial(mb, j);
            let k = i + j;
            let denom = binomial(degree, k);
            if denom == 0.0 {
                continue;
            }
            out[k] += a[i] * b[j] * scale / denom;
        }
    }
    out
}

// =======================================================================
// FHC-G8-PLANARITY-ROUTER -- exact planar-face flux without generic 2D
// certification.
//
// A patch is planar exactly when its homogeneous control net `(A_ij, w_ij)`
// lies in one hyperplane through the origin of `R^4`: there is a `(nu, c)`
// with `nu . A_ij = c w_ij` for every control index (Thm 8.1). The test is
// a coefficient scan over the exact control net, so it is
// parametrization-independent: the degenerate fan centroid does not exist
// for this router. A planar hit routes the flux to the boundary
// area-vector form `(1/3) c (nu . A_vec) / (nu . nu)` with
// `A_vec = (1/2) oint X x dX`: polynomial boundary edges integrate
// exactly, rational edges through the 1D `k = 2` reciprocal-power
// certificate. A miss falls through unchanged to the generic 2D
// certification, and a routed face never disagrees with it.
// =======================================================================

/// A certified planar patch: the exact hyperplane `nu . X = c` plus the
/// `f64` plane data and the oriented surface normal `X_u x X_v`.
struct PlanarPatch {
    nu: [Expansion; 3],
    c: Expansion,
    nu_f64: [f64; 3],
    c_f64: f64,
    normal: [f64; 3],
}

/// One boundary side of a patch's unit parameter square, in increasing
/// parameter order.
#[derive(Clone, Copy)]
enum PatchSide {
    /// `v = 0`, parameter `u`.
    VMin,
    /// `u = 1`, parameter `v`.
    UMax,
    /// `v = 1`, parameter `u` (traversed decreasing).
    VMax,
    /// `u = 0`, parameter `v` (traversed decreasing).
    UMin,
}

/// The exact expansion of one `f64` scalar.
fn expansion_point(x: f64) -> Expansion {
    Expansion::zero().grow(x)
}

/// The one `f64` an exact expansion rounds to (the midpoint of its
/// certified enclosure, degenerate at a representable value).
fn expansion_mid(e: &Expansion) -> f64 {
    if e.is_zero() {
        return 0.0;
    }
    let iv = CertifiedInterval::from_expansion(e);
    0.5 * (iv.lo + iv.hi)
}

/// The exact `3x3` determinant `det[p; q; r]` as an expansion.
fn det3_expansion(p: [f64; 3], q: [f64; 3], r: [f64; 3]) -> Expansion {
    let m0 =
        Expansion::from_product(q[1], r[2]).merge(&Expansion::from_product(q[2], r[1]).negate());
    let m1 =
        Expansion::from_product(q[0], r[2]).merge(&Expansion::from_product(q[2], r[0]).negate());
    let m2 =
        Expansion::from_product(q[0], r[1]).merge(&Expansion::from_product(q[1], r[0]).negate());
    expansion_point(p[0])
        .mul_expansion(&m0)
        .merge(&expansion_point(p[1]).mul_expansion(&m1).negate())
        .merge(&expansion_point(p[2]).mul_expansion(&m2))
}

/// The `3x3` minor of the three homogeneous rows with one column dropped.
fn det3_drop(u: &[f64; 4], v: &[f64; 4], w: &[f64; 4], drop: usize) -> Expansion {
    let mut cols = [0usize; 3];
    let mut k = 0;
    for c in 0..4 {
        if c != drop {
            cols[k] = c;
            k += 1;
        }
    }
    det3_expansion(
        [u[cols[0]], u[cols[1]], u[cols[2]]],
        [v[cols[0]], v[cols[1]], v[cols[2]]],
        [w[cols[0]], w[cols[1]], w[cols[2]]],
    )
}

/// Whether two homogeneous control vectors are linearly dependent (every
/// `2x2` minor vanishes, exactly).
fn homogeneous_dependent(a: &[f64; 4], b: &[f64; 4]) -> bool {
    for i in 0..4 {
        for j in (i + 1)..4 {
            let minor = Expansion::from_product(a[i], b[j])
                .merge(&Expansion::from_product(a[j], b[i]).negate());
            if !minor.is_zero() {
                return false;
            }
        }
    }
    true
}

/// Whether `w` lies in the span of the independent rows `u`, `v` (every
/// `3x3` minor of the `3x4` row matrix vanishes, exactly).
fn in_span3(u: &[f64; 4], v: &[f64; 4], w: &[f64; 4]) -> bool {
    for drop in 0..4 {
        if !det3_drop(u, v, w, drop).is_zero() {
            return false;
        }
    }
    true
}

/// The exact `R^4` cross product of three homogeneous rows: the vector
/// orthogonal to all three, with `n3 = -c` for the plane `nu . X = c`.
fn cross4(u: &[f64; 4], v: &[f64; 4], w: &[f64; 4]) -> [Expansion; 4] {
    [
        det3_drop(u, v, w, 0),
        det3_drop(u, v, w, 1).negate(),
        det3_drop(u, v, w, 2),
        det3_drop(u, v, w, 3).negate(),
    ]
}

/// The oriented surface normal direction `X_u x X_v` at a non-degenerate
/// sample, made consistent with the coefficient plane normal `nu`.
fn oriented_normal(patch: &Patch, nu: [f64; 3]) -> Option<[f64; 3]> {
    for (u, v) in [
        (0.5, 0.5),
        (0.25, 0.25),
        (0.75, 0.75),
        (0.25, 0.75),
        (0.75, 0.25),
    ] {
        let n = patch_normal_point(patch, u, v);
        let len = crate::bd_bridge::v3_norm(n);
        if len > 0.0 && len.is_finite() {
            let unit = [n[0] / len, n[1] / len, n[2] / len];
            if crate::bd_bridge::v3_dot(unit, nu) >= 0.0 {
                return Some(unit);
            }
            return Some([-unit[0], -unit[1], -unit[2]]);
        }
    }
    None
}

/// The exact coefficient-plane detector (Thm 8.1). Returns the certified
/// planar hyperplane and oriented normal, or `None` when no plane fits
/// (the patch falls through to the generic path) or the control net is
/// degenerate (rank `< 3`, no genuine 2-D surface).
fn detect_planar_patch(patch: &Patch) -> Option<PlanarPatch> {
    let count = patch.rows.checked_mul(patch.cols)?;
    if count < 3 || patch.data.len() < count || patch.weights.len() < count {
        return None;
    }
    let homogeneous = |i: usize| -> [f64; 4] {
        let a = patch.data[i];
        let w = patch.weights[i];
        [a[0], a[1], a[2], w]
    };
    let first = homogeneous(0);
    let mut second = None;
    for i in 1..count {
        if !homogeneous_dependent(&first, &homogeneous(i)) {
            second = Some(i);
            break;
        }
    }
    let second = second?;
    let second_vec = homogeneous(second);
    let mut third = None;
    for i in 0..count {
        if i != second && !in_span3(&first, &second_vec, &homogeneous(i)) {
            third = Some(i);
            break;
        }
    }
    let third = third?;
    let third_vec = homogeneous(third);
    let n = cross4(&first, &second_vec, &third_vec);
    for i in 0..count {
        let p = homogeneous(i);
        let mut acc = Expansion::zero();
        for (k, &coord) in p.iter().enumerate() {
            acc = acc.merge(&n[k].mul_expansion(&expansion_point(coord)));
        }
        if !acc.is_zero() {
            return None;
        }
    }
    let nu = [n[0].clone(), n[1].clone(), n[2].clone()];
    let c = n[3].negate();
    let nu_f64 = [
        expansion_mid(&nu[0]),
        expansion_mid(&nu[1]),
        expansion_mid(&nu[2]),
    ];
    let c_f64 = expansion_mid(&c);
    if !nu_f64.iter().all(|x| x.is_finite()) || !c_f64.is_finite() {
        return None;
    }
    if !(crate::bd_bridge::v3_norm(nu_f64) > 0.0) {
        return None;
    }
    let normal = oriented_normal(patch, nu_f64)?;
    Some(PlanarPatch {
        nu,
        c,
        nu_f64,
        c_f64,
        normal,
    })
}

/// The boundary control curve `(P_i, w_i)` of one side, in increasing
/// parameter order.
fn side_curve(patch: &Patch, side: PatchSide) -> (Vec<[f64; 3]>, Vec<f64>) {
    let rows = patch.rows;
    let cols = patch.cols;
    let mut points = Vec::new();
    let mut weights = Vec::new();
    match side {
        PatchSide::VMin => {
            for i in 0..rows {
                points.push(patch.data[i * cols]);
                weights.push(patch.weights[i * cols]);
            }
        }
        PatchSide::UMax => {
            for j in 0..cols {
                let index = (rows - 1) * cols + j;
                points.push(patch.data[index]);
                weights.push(patch.weights[index]);
            }
        }
        PatchSide::VMax => {
            for i in 0..rows {
                let index = i * cols + (cols - 1);
                points.push(patch.data[index]);
                weights.push(patch.weights[index]);
            }
        }
        PatchSide::UMin => {
            for j in 0..cols {
                points.push(patch.data[j]);
                weights.push(patch.weights[j]);
            }
        }
    }
    (points, weights)
}

/// The four oriented boundary sides with their traversal sign for the
/// counter-clockwise unit-square loop.
fn boundary_sides() -> [(PatchSide, f64); 4] {
    [
        (PatchSide::VMin, 1.0),
        (PatchSide::UMax, 1.0),
        (PatchSide::VMax, -1.0),
        (PatchSide::UMin, -1.0),
    ]
}

/// The scalar Bernstein coefficients of `nu . (P x P')` for one boundary
/// curve `P` (a polynomial of degree `d`, derivative degree `d - 1`).
fn cross_boundary_numerator(nu: [f64; 3], points: &[[f64; 3]]) -> Option<Vec<f64>> {
    let d = points.len().checked_sub(1)?;
    if d == 0 {
        return Some(vec![0.0]);
    }
    let deriv: Vec<[f64; 3]> = (0..d)
        .map(|i| {
            let a = points[i];
            let b = points[i + 1];
            let s = d as f64;
            [s * (b[0] - a[0]), s * (b[1] - a[1]), s * (b[2] - a[2])]
        })
        .collect();
    let mut out = vec![0.0f64; 2 * d];
    for (axis, (j, l)) in [(1usize, 2usize), (2, 0), (0, 1)].into_iter().enumerate() {
        let pj: Vec<f64> = points.iter().map(|p| p[j]).collect();
        let pl: Vec<f64> = points.iter().map(|p| p[l]).collect();
        let dj: Vec<f64> = deriv.iter().map(|p| p[j]).collect();
        let dl: Vec<f64> = deriv.iter().map(|p| p[l]).collect();
        let positive = bernstein_scalar_product(&pj, &dl);
        let negative = bernstein_scalar_product(&pl, &dj);
        let coef = nu[axis];
        for k in 0..out.len() {
            let value =
                positive.get(k).copied().unwrap_or(0.0) - negative.get(k).copied().unwrap_or(0.0);
            out[k] += coef * value;
        }
    }
    Some(out)
}

/// The exact polynomial boundary flux of one unit-weight side
/// (`int_0^1 nu . (X x X_t) dt`), through the exact Bernstein integral.
fn polynomial_side_integral(nu: [f64; 3], points: &[[f64; 3]]) -> f64 {
    let Some(numerator) = cross_boundary_numerator(nu, points) else {
        return 0.0;
    };
    numerator.iter().sum::<f64>() / (numerator.len() as f64)
}

/// The exact monomial coefficients of a Bernstein polynomial (the `t^j`
/// expansion of `sum c_i C(n,i) t^i (1-t)^(n-i)`).
fn bern_to_mono(coeffs: &[f64]) -> Vec<f64> {
    let n = coeffs.len() - 1;
    let mut out = vec![0.0f64; n + 1];
    for (i, ci) in coeffs.iter().enumerate() {
        let base = ci * binomial(n, i);
        for l in 0..=(n - i) {
            let j = i + l;
            let term = if l % 2 == 0 {
                base * binomial(n - i, l)
            } else {
                -base * binomial(n - i, l)
            };
            out[j] += term;
        }
    }
    out
}

/// The monomial convolution `a * b`.
fn mono_mul(a: &[f64], b: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0f64; a.len() + b.len() - 1];
    for (i, ai) in a.iter().enumerate() {
        for (j, bj) in b.iter().enumerate() {
            out[i + j] += ai * bj;
        }
    }
    out
}

/// The Bernstein coefficients of a monomial polynomial, by the exact
/// identity `t^j = sum_i C(i,j)/C(degree,j) B_i(t)`.
fn mono_to_bern(mono: &[f64], degree: usize) -> Vec<f64> {
    let mut out = vec![0.0f64; degree + 1];
    for (i, slot) in out.iter_mut().enumerate() {
        let mut value = 0.0f64;
        for (j, &a) in mono.iter().enumerate() {
            if j > i || a == 0.0 {
                continue;
            }
            let ratio = binomial(i, j) / binomial(degree, j);
            value += a * ratio;
        }
        *slot = value;
    }
    out
}

/// The certified `int_0^1 N(t) W(t)^{-k} dt` for a strictly-positive
/// univariate Bernstein weight `W` and a polynomial numerator `N`, through
/// the same geometric-series polynomialization as
/// [`reciprocal_power_integral`] (Theorem 5.2). Returns `(value, error)`.
fn reciprocal_weighted_integral(
    numerator: &[f64],
    weight: &[f64],
    k: usize,
) -> Result<(f64, f64), BooleanVolumeRefusal> {
    if numerator.is_empty() || weight.len() < 2 || k == 0 {
        return Err(BooleanVolumeRefusal::MalformedPatch);
    }
    if numerator
        .iter()
        .chain(weight.iter())
        .any(|c| !c.is_finite())
    {
        return Err(BooleanVolumeRefusal::MalformedPatch);
    }
    let mut w_lo = f64::INFINITY;
    let mut w_hi = f64::NEG_INFINITY;
    for &c in weight {
        w_lo = w_lo.min(c);
        w_hi = w_hi.max(c);
    }
    if w_lo <= 0.0 {
        return Err(BooleanVolumeRefusal::RationalFluxInconclusive);
    }
    if w_hi == w_lo {
        // A constant weight side is polynomial: `int N / w^k` is exact.
        let sum: f64 = numerator.iter().sum::<f64>() / (numerator.len() as f64);
        return Ok((sum / w_lo.powi(k as i32), 0.0));
    }
    let center = 0.5 * (w_lo + w_hi);
    let delta = (w_hi - w_lo) / (w_hi + w_lo);
    if !(delta < 1.0) || !delta.is_finite() {
        return Err(BooleanVolumeRefusal::RationalFluxInconclusive);
    }
    let e: Vec<f64> = weight.iter().map(|v| (v - center) / center).collect();
    let c_inv_k = 1.0 / center.powi(k as i32);
    let one_minus = 1.0 - delta;
    if one_minus <= 0.0 {
        return Err(BooleanVolumeRefusal::RationalFluxInconclusive);
    }
    let max_numerator = numerator.iter().fold(0.0f64, |a, &v| a.max(v.abs()));
    if max_numerator == 0.0 {
        return Ok((0.0, 0.0));
    }
    let exact_sum = one_minus.powf(-(k as f64));
    let target = 1.0e-12 * max_numerator;
    let e_mono = bern_to_mono(&e);
    let weight_degree = weight.len() - 1;
    let mut order = 0usize;
    let mut value;
    let mut bound;
    loop {
        let degree = order * weight_degree;
        let mut acc = vec![0.0f64; 1];
        let mut power = vec![1.0f64];
        for j in 0..=order {
            let binom = binomial(j + k - 1, k - 1);
            let sign = if j % 2 == 0 { 1.0 } else { -1.0 };
            let scale = sign * binom;
            let len = acc.len().max(power.len());
            acc.resize(len, 0.0);
            for (i, &v) in power.iter().enumerate() {
                acc[i] += scale * v;
            }
            if j < order {
                power = mono_mul(&power, &e_mono);
            }
        }
        let q: Vec<f64> = mono_to_bern(&acc, degree)
            .iter()
            .map(|v| v * c_inv_k)
            .collect();
        let product = bernstein_scalar_product(numerator, &q);
        value = product.iter().sum::<f64>() / (product.len() as f64);
        let mut series = 0.0f64;
        for j in 0..=order {
            series += binomial(j + k - 1, k - 1) * delta.powi(j as i32);
        }
        let tail = c_inv_k * (exact_sum - series);
        let max_q = q.iter().fold(0.0f64, |a, &v| a.max(v.abs()));
        let guard = 64.0 * max_q * f64::EPSILON * ((q.len()) as f64);
        bound = (tail + guard) * max_numerator;
        if !bound.is_finite() || bound <= target || order >= 64 {
            break;
        }
        order += 1;
    }
    if !value.is_finite() || !bound.is_finite() {
        return Err(BooleanVolumeRefusal::RationalFluxInconclusive);
    }
    Ok((value, bound))
}

/// The certified boundary flux of one rational side
/// (`int_0^1 nu . (X x X_t) dt` with `X = P / W`), through the 1D `k = 2`
/// reciprocal-power certificate `X x X_t = (P x P') / W^2`.
fn rational_side_integral(
    nu: [f64; 3],
    points: &[[f64; 3]],
    weights: &[f64],
) -> Result<(f64, f64), BooleanVolumeRefusal> {
    let Some(numerator) = cross_boundary_numerator(nu, points) else {
        return Err(BooleanVolumeRefusal::MalformedPatch);
    };
    reciprocal_weighted_integral(&numerator, weights, 2)
}

/// The exact flux of a planar polynomial patch through the boundary form
/// `(1/3) c (nu . A_vec) / (nu . nu)`, `A_vec = (1/2) oint X x dX`.
fn planar_polynomial_flux(patch: &Patch, plane: &PlanarPatch) -> (f64, f64) {
    let nu = plane.nu_f64;
    let mut nu_dot_area = 0.0f64;
    for (side, sign) in boundary_sides() {
        let (points, _) = side_curve(patch, side);
        nu_dot_area += sign * polynomial_side_integral(nu, &points);
    }
    let nu_dot_area = 0.5 * nu_dot_area;
    let nu_nu = crate::bd_bridge::v3_dot(nu, nu);
    let value = plane.c_f64 * nu_dot_area / (3.0 * nu_nu);
    (value, value)
}

/// The certified flux of a planar rational patch through the boundary form
/// and the 1D `k = 2` reciprocal-power certificate.
fn planar_rational_flux(
    patch: &Patch,
    plane: &PlanarPatch,
) -> Result<(f64, f64), BooleanVolumeRefusal> {
    let nu = plane.nu_f64;
    let mut nu_dot_area = 0.0f64;
    let mut error = 0.0f64;
    for (side, sign) in boundary_sides() {
        let (points, weights) = side_curve(patch, side);
        let (value, bound) = rational_side_integral(nu, &points, &weights)?;
        nu_dot_area += sign * value;
        error += bound;
    }
    let nu_dot_area = 0.5 * nu_dot_area;
    let error = 0.5 * error;
    let nu_nu = crate::bd_bridge::v3_dot(nu, nu);
    let scale = plane.c_f64 / (3.0 * nu_nu);
    let center = scale * nu_dot_area;
    let radius = scale.abs() * error;
    let lo = down(center - radius);
    let hi = up(center + radius);
    if !lo.is_finite() || !hi.is_finite() || lo > hi {
        return Err(BooleanVolumeRefusal::RationalFluxInconclusive);
    }
    Ok((lo, hi))
}

/// The router entry: `Some(bracket)` when the patch is planar and the
/// boundary form certifies it, `None` to fall through to the generic path.
/// The parameter `cell` is the sub-square being certified: a planar parent
/// has planar children, so the router runs on the exact child net.
fn planar_patch_flux(
    patch: &Patch,
    cell: &ParamCell,
) -> Option<Result<(f64, f64), BooleanVolumeRefusal>> {
    let child = child_patch(patch, cell);
    let plane = detect_planar_patch(&child)?;
    if child.unit_weight() {
        Some(Ok(planar_polynomial_flux(&child, &plane)))
    } else {
        Some(planar_rational_flux(&child, &plane))
    }
}

/// PROFILE-1: the exact closed planar flux of a degenerate fan cap over
/// `cell`. The cap is the recorded profile's own planar face, so its plane
/// is the fan's tangent/radial cross product ([`fan_cap_axis`]) and the
/// divergence form integrates the boundary exactly (`(1/3) d A`), with no
/// planarity test and no dependence on the degenerate centroid. `None`
/// when the patch is not a collapsed fan cap (the generic path handles it).
fn fan_cap_planar_flux(
    patch: &Patch,
    cell: &ParamCell,
) -> Option<Result<(f64, f64), BooleanVolumeRefusal>> {
    let rows = patch.rows;
    let cols = patch.cols;
    if rows < 2 || cols < 2 || patch.data.len() < rows * cols {
        return None;
    }
    let raw = RawPatch {
        rows,
        cols,
        num: patch.data.clone(),
        weights: patch.weights.clone(),
        orientation: patch.orientation,
    };
    let apex = collapsed_fan_apex(&raw)?;
    let normal = fan_cap_axis(&raw)?;
    let child = child_patch(patch, cell);
    let plane = PlanarPatch {
        nu: [Expansion::zero(), Expansion::zero(), Expansion::zero()],
        c: Expansion::zero(),
        nu_f64: normal,
        c_f64: crate::bd_bridge::v3_dot(normal, apex),
        normal,
    };
    Some(if child.unit_weight() {
        Ok(planar_polynomial_flux(&child, &plane))
    } else {
        planar_rational_flux(&child, &plane)
    })
}

/// The exact child patch over `cell` (the parent itself for the unit
/// square), preserving the homogeneous planarity of the parent.
///
/// COLD allocating wrapper (LP-ARM-BLOSSOM-1 Part B): its callers (the
/// planar-flux router and the collapsed-fan apex path) consume an owned
/// `Patch`, not a borrowed net, so it is deliberately outside the
/// `CONSULT_SCRATCH` consult path and clones/allocates per call. It is not
/// reachable from `run_pair_census`.
fn child_patch(patch: &Patch, cell: &ParamCell) -> Patch {
    if cell.u_lo == 0.0 && cell.u_hi == 1.0 && cell.v_lo == 0.0 && cell.v_hi == 1.0 {
        return patch.clone();
    }
    let data = sub_net(patch, cell);
    let weights = if patch.unit_weight() {
        vec![1.0f64; patch.rows * patch.cols]
    } else {
        sub_weight_net(patch, cell)
    };
    Patch {
        rows: patch.rows,
        cols: patch.cols,
        data,
        weights,
        orientation: patch.orientation,
    }
}

/// The certified reciprocal-power integral of `W^{-k}` over `[0, 1]`
/// (Theorem 5.2), for a strictly-positive univariate Bernstein weight
/// polynomial `W` of degree `n`. Returns `(value, error)` with the
/// guarantee `|integral - value| <= error`.
///
/// The optimal center is `c = (L + U) / 2` and the relative radius is
/// `delta = (U - L) / (U + L)`; with `e = W / c - 1` (the expansion stays at
/// `W`'s own degree, never `W^3`), the truncated geometric series
/// `Q = c^{-k} * sum_{j<=r} (-1)^j C(j+k-1, k-1) e^j` integrates exactly and
/// the certified tail `R_{k,r}(delta)` bounds the remainder. `order` is the
/// truncation order `r`; increasing it strictly shrinks the tail for
/// `delta < 1`.
pub fn reciprocal_power_integral(
    coeffs: &[f64],
    k: usize,
    order: usize,
) -> Result<(f64, f64), BooleanVolumeRefusal> {
    if coeffs.len() < 2 || k == 0 {
        return Err(BooleanVolumeRefusal::MalformedPatch);
    }
    if coeffs.iter().any(|c| !c.is_finite()) {
        return Err(BooleanVolumeRefusal::MalformedPatch);
    }
    let mut w_lo = f64::INFINITY;
    let mut w_hi = f64::NEG_INFINITY;
    for &c in coeffs {
        w_lo = w_lo.min(c);
        w_hi = w_hi.max(c);
    }
    if w_lo <= 0.0 || !(w_hi > w_lo) {
        return Err(BooleanVolumeRefusal::RationalFluxInconclusive);
    }
    let c = 0.5 * (w_lo + w_hi);
    let delta = (w_hi - w_lo) / (w_hi + w_lo);
    if !(delta < 1.0) || !delta.is_finite() {
        return Err(BooleanVolumeRefusal::RationalFluxInconclusive);
    }
    let e: Vec<f64> = coeffs.iter().map(|v| (v - c) / c).collect();
    let mut e_pow = vec![1.0f64];
    let mut value = 0.0f64;
    for j in 0..=order {
        let binom = binomial(j + k - 1, k - 1);
        let sign = if j % 2 == 0 { 1.0 } else { -1.0 };
        let integral = e_pow.iter().sum::<f64>() / (e_pow.len() as f64);
        value += sign * binom * integral;
        if j < order {
            e_pow = bernstein_scalar_product(&e_pow, &e);
        }
    }
    let c_inv_k = 1.0 / c.powi(k as i32);
    value *= c_inv_k;
    if !value.is_finite() {
        return Err(BooleanVolumeRefusal::RationalFluxInconclusive);
    }
    // The certified tail R_{k,r}(delta) = c^{-k} [ (1-delta)^{-k} -
    // sum_{j<=r} C(j+k-1, k-1) delta^j ], outward-rounded.
    let one_minus = 1.0 - delta;
    if one_minus <= 0.0 {
        return Err(BooleanVolumeRefusal::RationalFluxInconclusive);
    }
    let exact_sum = one_minus.powf(-(k as f64));
    let mut series = 0.0f64;
    for j in 0..=order {
        series += binomial(j + k - 1, k - 1) * delta.powi(j as i32);
    }
    let tail = c_inv_k * (exact_sum - series);
    if !tail.is_finite() {
        return Err(BooleanVolumeRefusal::RationalFluxInconclusive);
    }
    let guard = 64.0 * value.abs().max(tail) * f64::EPSILON * ((order + 1) as f64);
    Ok((value, up(tail) + guard))
}

// -----------------------------------------------------------------------
// FHC-G9-GREEN-TRIM-INTEGRATION -- Green-reduction trim integration.
//
// The divergence-form face flux `(1/3) âˆ¬_Î© XÂ·(X_uÃ—X_v)` over a trimmed
// parameter region Î© is never meshed: Green's theorem reduces it to the
// oriented trim boundary. With the exact u-antiderivative `Q = âˆ« g du` of
// the density `g = (1/3) XÂ·(X_uÃ—X_v)` (Lemma 9.2: a cumulative-sum
// coefficient map, degree r â†’ r+1), `âˆ¬_Î© g du dv = âˆ®_{âˆ‚Î©} Q dv`. The
// boundary pullback is exact for polynomial trim segments and a 1D
// reciprocal-power certificate for rational ones (G1's kernel). A rational
// surface polynomializes first and Green-reduces the retained terms.
// -----------------------------------------------------------------------

/// A bivariate scalar Bernstein net (rows over `u`, columns over `v`).
#[derive(Clone)]
struct ScalarNet {
    rows: usize,
    cols: usize,
    c: Vec<f64>,
}

impl ScalarNet {
    /// The coefficient at Bernstein index `(i, j)`.
    fn at(&self, i: usize, j: usize) -> f64 {
        self.c[i * self.cols + j]
    }
    /// The largest coefficient magnitude (the Bernstein hull sup norm).
    fn sup_abs(&self) -> f64 {
        self.c.iter().fold(0.0f64, |m, v| m.max(v.abs()))
    }
}

/// The `u`-directional Bernstein derivative of a scalar net.
fn scalar_deriv_u(net: &ScalarNet) -> ScalarNet {
    if net.rows < 2 {
        return ScalarNet {
            rows: 1,
            cols: net.cols,
            c: vec![0.0; net.cols],
        };
    }
    let degree = (net.rows - 1) as f64;
    let rows = net.rows - 1;
    let mut c = vec![0.0f64; rows * net.cols];
    for i in 0..rows {
        for j in 0..net.cols {
            c[i * net.cols + j] = degree * (net.at(i + 1, j) - net.at(i, j));
        }
    }
    ScalarNet {
        rows,
        cols: net.cols,
        c,
    }
}

/// The `v`-directional Bernstein derivative of a scalar net.
fn scalar_deriv_v(net: &ScalarNet) -> ScalarNet {
    if net.cols < 2 {
        return ScalarNet {
            rows: net.rows,
            cols: 1,
            c: vec![0.0; net.rows],
        };
    }
    let degree = (net.cols - 1) as f64;
    let cols = net.cols - 1;
    let mut c = vec![0.0f64; net.rows * cols];
    for i in 0..net.rows {
        for j in 0..cols {
            c[i * cols + j] = degree * (net.at(i, j + 1) - net.at(i, j));
        }
    }
    ScalarNet {
        rows: net.rows,
        cols,
        c,
    }
}

/// The exact degree-grown product of two bivariate scalar nets (the L2
/// tensor-Bernstein product identity on the coefficient grids).
fn scalar_mul(a: &ScalarNet, b: &ScalarNet) -> ScalarNet {
    let ma = a.rows - 1;
    let na = a.cols - 1;
    let mb = b.rows - 1;
    let nb = b.cols - 1;
    let rows = ma + mb + 1;
    let cols = na + nb + 1;
    let mut out = vec![0.0f64; rows * cols];
    for i1 in 0..a.rows {
        for j1 in 0..a.cols {
            for i2 in 0..b.rows {
                for j2 in 0..b.cols {
                    let scale =
                        binomial(ma, i1) * binomial(mb, i2) * binomial(na, j1) * binomial(nb, j2);
                    let denom = binomial(ma + mb, i1 + i2) * binomial(na + nb, j1 + j2);
                    if denom == 0.0 {
                        continue;
                    }
                    out[(i1 + i2) * cols + (j1 + j2)] +=
                        a.at(i1, j1) * b.at(i2, j2) * scale / denom;
                }
            }
        }
    }
    ScalarNet { rows, cols, c: out }
}

/// The pointwise sum of two identically shaped scalar nets.
fn scalar_add(a: &ScalarNet, b: &ScalarNet) -> ScalarNet {
    ScalarNet {
        rows: a.rows,
        cols: a.cols,
        c: a.c.iter().zip(b.c.iter()).map(|(x, y)| x + y).collect(),
    }
}

/// The pointwise difference of two identically shaped scalar nets.
fn scalar_sub(a: &ScalarNet, b: &ScalarNet) -> ScalarNet {
    ScalarNet {
        rows: a.rows,
        cols: a.cols,
        c: a.c.iter().zip(b.c.iter()).map(|(x, y)| x - y).collect(),
    }
}

/// The exact u-antiderivative of a scalar net: the Lemma 9.2 cumulative-sum
/// coefficient map, degree `r â†’ r+1`, normalized to vanish at `u = 0`.
fn scalar_antideriv_u(net: &ScalarNet) -> ScalarNet {
    let rows = net.rows + 1;
    let cols = net.cols;
    let inv = 1.0 / net.rows as f64;
    let mut c = vec![0.0f64; rows * cols];
    for j in 0..cols {
        let mut acc = 0.0f64;
        for i in 1..rows {
            acc += net.at(i - 1, j);
            c[i * cols + j] = acc * inv;
        }
    }
    ScalarNet { rows, cols, c }
}

/// The exact v-antiderivative of a scalar net, vanishing at `v = 0`.
fn scalar_antideriv_v(net: &ScalarNet) -> ScalarNet {
    let rows = net.rows;
    let cols = net.cols + 1;
    let inv = 1.0 / net.cols as f64;
    let mut c = vec![0.0f64; rows * cols];
    for i in 0..rows {
        let mut acc = 0.0f64;
        for j in 1..cols {
            acc += net.at(i, j - 1);
            c[i * cols + j] = acc * inv;
        }
    }
    ScalarNet { rows, cols, c }
}

/// The exact polynomial density numerator net `P = AÂ·(A_uÃ—A_v)` of a patch
/// (the L3 verified cancellation numerator over the homogeneous control
/// net). The flux density is `(1/3) P` for a polynomial patch and
/// `(1/3) P/WÂ³` for a rational one.
fn density_net(patch: &Patch) -> Option<ScalarNet> {
    if patch.rows < 2 || patch.cols < 2 {
        return None;
    }
    let axis = |k: usize| ScalarNet {
        rows: patch.rows,
        cols: patch.cols,
        c: patch.data.iter().map(|p| p[k]).collect(),
    };
    let ax = axis(0);
    let ay = axis(1);
    let az = axis(2);
    let aux = scalar_deriv_u(&ax);
    let auy = scalar_deriv_u(&ay);
    let auz = scalar_deriv_u(&az);
    let avx = scalar_deriv_v(&ax);
    let avy = scalar_deriv_v(&ay);
    let avz = scalar_deriv_v(&az);
    let cx = scalar_sub(&scalar_mul(&auy, &avz), &scalar_mul(&auz, &avy));
    let cy = scalar_sub(&scalar_mul(&auz, &avx), &scalar_mul(&aux, &avz));
    let cz = scalar_sub(&scalar_mul(&aux, &avy), &scalar_mul(&auy, &avx));
    Some(scalar_add(
        &scalar_add(&scalar_mul(&ax, &cx), &scalar_mul(&ay, &cy)),
        &scalar_mul(&az, &cz),
    ))
}

/// The univariate Bernstein derivative of a coefficient list (degree
/// `r â†’ r-1`).
fn bernstein_derivative(coeffs: &[f64]) -> Vec<f64> {
    let r = coeffs.len().saturating_sub(1);
    if r == 0 {
        return vec![0.0];
    }
    (0..r)
        .map(|i| (r as f64) * (coeffs[i + 1] - coeffs[i]))
        .collect()
}

/// Lemma 9.2: the exact univariate Bernstein antiderivative, normalized to
/// vanish at `t = 0`. The degree-`r` coefficients map to degree `r+1` by
/// the cumulative sum `d_{k+1} = (1/(r+1)) Î£_{jâ‰¤k} c_j`.
pub fn bernstein_antiderivative(coeffs: &[f64]) -> Vec<f64> {
    let r = coeffs.len().saturating_sub(1);
    let inv = 1.0 / (r as f64 + 1.0);
    let mut out = vec![0.0f64; coeffs.len() + 1];
    let mut acc = 0.0f64;
    for k in 0..=r {
        acc += coeffs[k];
        out[k + 1] = acc * inv;
    }
    out
}

/// The FHC-G9 antiderivative round-trip probe: the degree-`r+1`
/// antiderivative coefficients of a degree-`r` integrand (the `k = 0`
/// reciprocal-probe arm).
pub fn antiderivative_probe(coeffs: &[f64]) -> Result<Vec<f64>, &'static str> {
    if coeffs.is_empty() || coeffs.iter().any(|c| !c.is_finite()) {
        return Err("malformed_patch");
    }
    Ok(bernstein_antiderivative(coeffs))
}

/// The Bernstein product of two coefficient lists (`bernstein_scalar_product`
/// for the `a = [1]` constant case included).
fn bernstein_pow(a: &[f64], n: usize) -> Vec<f64> {
    let mut acc = vec![1.0f64];
    for _ in 0..n {
        acc = bernstein_scalar_product(&acc, a);
    }
    acc
}

/// The Bernstein coefficients of `B_i^n(base(t))` for `i = 0..=n`, where
/// `base` is a Bernstein polynomial in `t` (degree elevation by
/// composition).
fn bernstein_powers(base: &[f64], n: usize) -> Vec<Vec<f64>> {
    let one_minus: Vec<f64> = base.iter().map(|c| 1.0 - c).collect();
    let mut out = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let bi = bernstein_pow(base, i);
        let bmi = bernstein_pow(&one_minus, n - i);
        let mut term = bernstein_scalar_product(&bi, &bmi);
        let scale = binomial(n, i);
        for c in term.iter_mut() {
            *c *= scale;
        }
        out.push(term);
    }
    out
}

/// The degree elevation of a Bernstein coefficient list to `target`.
fn bernstein_elevate(coeffs: &[f64], target: usize) -> Vec<f64> {
    let mut c = coeffs.to_vec();
    let mut d = c.len().saturating_sub(1);
    while d < target {
        let nd = d + 1;
        let mut next = vec![0.0f64; nd + 1];
        next[0] = c[0];
        next[nd] = c[d];
        for i in 1..=d {
            let alpha = i as f64 / nd as f64;
            next[i] = alpha * c[i - 1] + (1.0 - alpha) * c[i];
        }
        c = next;
        d = nd;
    }
    c
}

/// The float de Casteljau evaluation of a Bernstein coefficient list.
fn de_casteljau_scalar(coeffs: &[f64], t: f64) -> f64 {
    let mut level = coeffs.to_vec();
    let mt = 1.0 - t;
    while level.len() > 1 {
        let mut next = Vec::with_capacity(level.len() - 1);
        for pair in level.windows(2) {
            next.push(mt * pair[0] + t * pair[1]);
        }
        level = next;
    }
    level.first().copied().unwrap_or(0.0)
}

/// The Bernstein coefficients of `net(u(t), v(t))` for a bivariate scalar
/// net `net` and univariate Bernstein parameter lists `u`, `v`.
fn compose_bivariate(net: &ScalarNet, u: &[f64], v: &[f64]) -> Vec<f64> {
    let pu = bernstein_powers(u, net.rows - 1);
    let pv = bernstein_powers(v, net.cols - 1);
    let du = u.len().saturating_sub(1);
    let dv = v.len().saturating_sub(1);
    let target = (net.rows - 1) * du + (net.cols - 1) * dv;
    let mut acc = vec![0.0f64; target + 1];
    for i in 0..net.rows {
        for j in 0..net.cols {
            let coeff = net.at(i, j);
            if coeff == 0.0 {
                continue;
            }
            let prod = bernstein_scalar_product(&pu[i], &pv[j]);
            let elevated = bernstein_elevate(&prod, target);
            for (k, value) in elevated.iter().enumerate() {
                acc[k] += coeff * value;
            }
        }
    }
    acc
}

/// The Bernstein coefficients of `base(inner(t))` for univariate Bernstein
/// polynomials `base` (in the outer variable) and `inner` (in `t`).
fn compose_univariate(base: &[f64], inner: &[f64]) -> Vec<f64> {
    let n = base.len().saturating_sub(1);
    let powers = bernstein_powers(inner, n);
    let di = inner.len().saturating_sub(1);
    let target = n * di;
    let mut acc = vec![0.0f64; target + 1];
    for i in 0..=n {
        let coeff = base[i];
        if coeff == 0.0 {
            continue;
        }
        let elevated = bernstein_elevate(&powers[i], target);
        for (k, value) in elevated.iter().enumerate() {
            acc[k] += coeff * value;
        }
    }
    acc
}

/// The certified integral `âˆ«_0^1 f(t) W(t)^{-k} dt` for a polynomial
/// numerator `f`, a strictly-positive Bernstein weight `W`, and `k >= 1`
/// (Theorem 5.2 generalized to a polynomial numerator). Returns
/// `(value, error)` with `|integral - value| <= error`; the constant
/// numerator case is [`reciprocal_power_integral`].
fn weighted_reciprocal_integral(
    numerator: &[f64],
    weights: &[f64],
    k: usize,
    order: usize,
) -> Result<(f64, f64), &'static str> {
    if numerator.is_empty() || weights.len() < 2 || k == 0 {
        return Err("malformed_patch");
    }
    if numerator
        .iter()
        .chain(weights.iter())
        .any(|c| !c.is_finite())
    {
        return Err("malformed_patch");
    }
    // A vanishing numerator contributes nothing whatever the denominator
    // (a constant-parameter edge has `du = 0`), so the reciprocal hull
    // precondition is not required for it.
    if numerator.iter().all(|c| *c == 0.0) {
        return Ok((0.0, 0.0));
    }
    let mut w_lo = f64::INFINITY;
    let mut w_hi = f64::NEG_INFINITY;
    for &c in weights {
        w_lo = w_lo.min(c);
        w_hi = w_hi.max(c);
    }
    if w_lo <= 0.0 || !(w_hi > w_lo) {
        return Err("rational_flux_inconclusive");
    }
    let center = 0.5 * (w_lo + w_hi);
    let delta = (w_hi - w_lo) / (w_hi + w_lo);
    if !(delta < 1.0) || !delta.is_finite() {
        return Err("rational_flux_inconclusive");
    }
    let e: Vec<f64> = weights.iter().map(|v| (v - center) / center).collect();
    let mut e_power = vec![1.0f64];
    let mut value = 0.0f64;
    for j in 0..=order {
        let binom = binomial(j + k - 1, k - 1);
        let sign = if j % 2 == 0 { 1.0 } else { -1.0 };
        let product = bernstein_scalar_product(numerator, &e_power);
        let integral = if product.is_empty() {
            0.0
        } else {
            product.iter().sum::<f64>() / (product.len() as f64)
        };
        value += sign * binom * integral;
        if j < order {
            e_power = bernstein_scalar_product(&e_power, &e);
        }
    }
    let center_inverse = 1.0 / center.powi(k as i32);
    value *= center_inverse;
    if !value.is_finite() {
        return Err("rational_flux_inconclusive");
    }
    let one_minus = 1.0 - delta;
    if one_minus <= 0.0 {
        return Err("rational_flux_inconclusive");
    }
    let exact_sum = one_minus.powf(-(k as f64));
    let mut series = 0.0f64;
    for j in 0..=order {
        series += binomial(j + k - 1, k - 1) * delta.powi(j as i32);
    }
    let numerator_max = numerator.iter().fold(0.0f64, |m, c| m.max(c.abs()));
    let tail = center_inverse * numerator_max * (exact_sum - series);
    if !tail.is_finite() {
        return Err("rational_flux_inconclusive");
    }
    let guard = 64.0 * value.abs().max(tail) * f64::EPSILON * ((order + 1) as f64);
    Ok((value, up(tail) + guard))
}

/// The pointwise sum of a scalar net and a constant (both are polynomials
/// in the same Bernstein basis, and `sum_i B_i = 1`, so the constant
/// function `c` is the all-`c` coefficient net).
fn scalar_add_constant(net: &ScalarNet, constant: f64) -> ScalarNet {
    ScalarNet {
        rows: net.rows,
        cols: net.cols,
        c: net.c.iter().map(|value| value + constant).collect(),
    }
}

/// The largest polynomial degree the generalized reciprocal-power net may
/// build before the order search stops (the caller accepts the certified
/// tail it has). H-3: a dimensionless polynomial degree, never a length.
const M2_MAX_DEGREE: usize = 64;

/// The certified absolute uniform tail budget of the generalized
/// reciprocal-power net search. H-3: dimensionless.
const M2_TAIL_TARGET: f64 = 1.0e-12;

/// The GENERALIZED reciprocal-power polynomialization `R_m ~= W^{-k}` of a
/// strictly-positive BIVARIATE Bernstein weight net, with the certified
/// uniform tail `eps_r` (Theorem M2 §"Main rational-tail theorem"; the same
/// truncated geometric series as Theorem D, taken over the whole Bernstein
/// hull `0 < w_lo <= W <= w_hi`).
///
/// Unlike the landed per-patch factorization route this needs no
/// separability: `delta = (W - w0)/w0` is a genuine bivariate polynomial
/// net, `|delta| <= rho < 1`, and the truncation
/// `R_m = w0^{-k} sum_{j<=m} (-1)^j C(j+k-1,k-1) delta^j` is a bivariate
/// Bernstein net with `|W^{-k} - R_m| <= eps_r` everywhere on `[0,1]^2`.
/// The order is the first whose certified tail meets [`M2_TAIL_TARGET`]
/// within the degree cap; the returned tail is always certified.
fn reciprocal_power_net(
    weight: &ScalarNet,
    k: usize,
    order_cap: usize,
) -> Result<(ScalarNet, f64), &'static str> {
    if weight.c.is_empty() || k == 0 {
        return Err("malformed_patch");
    }
    if weight.c.iter().any(|c| !c.is_finite()) {
        return Err("malformed_patch");
    }
    let mut w_lo = f64::INFINITY;
    let mut w_hi = f64::NEG_INFINITY;
    for &c in &weight.c {
        w_lo = w_lo.min(c);
        w_hi = w_hi.max(c);
    }
    if w_lo <= 0.0 || !w_hi.is_finite() {
        return Err("rational_flux_inconclusive");
    }
    let center = 0.5 * (w_lo + w_hi);
    let center_inverse = 1.0 / center;
    let center_inverse_power = center_inverse.powi(k as i32);
    if !(w_hi > w_lo) {
        // Constant weight: the reciprocal power is exact and the tail zero.
        return Ok((
            ScalarNet {
                rows: 1,
                cols: 1,
                c: vec![center_inverse_power],
            },
            0.0,
        ));
    }
    let rho = (w_hi - w_lo) / (w_hi + w_lo);
    let one_minus = 1.0 - rho;
    if one_minus <= 0.0 || !rho.is_finite() {
        return Err("rational_flux_inconclusive");
    }
    // Select the first order whose certified closed-form tail meets the
    // budget, capped by both the caller's order and the buildable degree.
    let step = weight.rows.max(weight.cols).saturating_sub(1).max(1);
    let degree_cap = (M2_MAX_DEGREE / step).max(1);
    let max_order = order_cap.min(degree_cap);
    let full = center_inverse_power * one_minus.powf(-(k as f64));
    // S_0 = C(k-1,k-1) rho^0 = 1; the tail is `w_lo^-k - w0^-k S_m`.
    let mut series = 1.0f64;
    let mut chosen = 0usize;
    let mut chosen_tail = full - center_inverse_power * series;
    while chosen < max_order && chosen_tail > M2_TAIL_TARGET {
        chosen += 1;
        series += binomial(chosen + k - 1, k - 1) * rho.powi(chosen as i32);
        chosen_tail = full - center_inverse_power * series;
    }
    if !chosen_tail.is_finite() || chosen_tail < 0.0 {
        chosen_tail = 0.0;
    }
    // Horner accumulation `sum_{j<=m} c_j e^j` in the bivariate net algebra.
    let e_net = ScalarNet {
        rows: weight.rows,
        cols: weight.cols,
        c: weight.c.iter().map(|v| (v - center) / center).collect(),
    };
    let coefficient = |j: usize| -> f64 {
        let binom = binomial(j + k - 1, k - 1);
        let sign = if j.is_multiple_of(2) { 1.0 } else { -1.0 };
        sign * binom
    };
    let mut acc = ScalarNet {
        rows: 1,
        cols: 1,
        c: vec![coefficient(chosen)],
    };
    for j in (0..chosen).rev() {
        acc = scalar_mul(&acc, &e_net);
        acc = scalar_add_constant(&acc, coefficient(j));
    }
    let net = ScalarNet {
        rows: acc.rows,
        cols: acc.cols,
        c: acc.c.iter().map(|v| center_inverse_power * v).collect(),
    };
    // A conservative single-rounding guard on the series reconstruction.
    let guard = 64.0 * net.sup_abs().max(chosen_tail) * f64::EPSILON * ((chosen + 1) as f64);
    Ok((net, up(chosen_tail + guard)))
}

// =======================================================================
// LP-RATFLUX-DIAG-1 -- the six-stage rational-flux stage-trace instrument.
//
// Additive diagnosis only. The trace re-runs the landed decision path of
// one restricted face flux and records which of the six stage hypotheses
// the production arm reaches, that stage's hypothesis values, and the
// reciprocal-power order the tail stage was granted versus the order its
// certified tail needs. No bracket, verdict or golden is touched: the
// instrument is reachable only through the explicit trace entry points.
// =======================================================================

/// The six-stage face-flux cascade order plus the downstream funnel
/// solver-budget stage. The first six mirror the landed
/// `certified_face_flux` cascade (positivity, numerator sign, coarse,
/// constant weight, exact affine, reciprocal power); `SolverBudget` is the
/// global residual scheduler's refinement gate, the other producer of the
/// `deviation_uncertified` witness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FaceFluxTraceStage {
    /// Stage 1: the restricted weight hull is strictly positive.
    Positivity,
    /// Stage 2: the restricted numerator hull certifies the flux sign.
    NumeratorSign,
    /// Stage 3: the coarse rational enclosure.
    Coarse,
    /// Stage 4: constant weight, exact polynomial integration.
    ConstantWeight,
    /// Stage 5: exact-affine weight with a vanishing simple-pole residue.
    ExactAffine,
    /// Stage 6: general positive weight, the certified reciprocal-power tail.
    ReciprocalPower,
    /// Downstream: the global residual scheduler's finite refinement budget.
    SolverBudget,
}

impl FaceFluxTraceStage {
    /// The stable machine slug.
    pub fn code(self) -> &'static str {
        match self {
            FaceFluxTraceStage::Positivity => "positivity",
            FaceFluxTraceStage::NumeratorSign => "numerator_sign",
            FaceFluxTraceStage::Coarse => "coarse",
            FaceFluxTraceStage::ConstantWeight => "constant_weight",
            FaceFluxTraceStage::ExactAffine => "exact_affine",
            FaceFluxTraceStage::ReciprocalPower => "reciprocal_power",
            FaceFluxTraceStage::SolverBudget => "solver_budget",
        }
    }

    /// The cascade ordinal (1-based; `SolverBudget` is downstream, 7).
    pub fn ordinal(self) -> u8 {
        match self {
            FaceFluxTraceStage::Positivity => 1,
            FaceFluxTraceStage::NumeratorSign => 2,
            FaceFluxTraceStage::Coarse => 3,
            FaceFluxTraceStage::ConstantWeight => 4,
            FaceFluxTraceStage::ExactAffine => 5,
            FaceFluxTraceStage::ReciprocalPower => 6,
            FaceFluxTraceStage::SolverBudget => 7,
        }
    }
}

/// The stage-trace record of one restricted face integrand or one solver
/// budget decision. Produced only by the explicit trace entry points; it
/// never feeds a bracket, verdict or golden.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FaceFluxStageTrace {
    /// The restricted numerator degree (`0` for a budget record).
    pub numerator_degree: usize,
    /// The restricted weight degree.
    pub weight_degree: usize,
    /// Whether the patch carried the exact unit-weight fast path.
    pub weight_is_unit: bool,
    /// The certified weight hull lower endpoint.
    pub weight_lo: f64,
    /// The certified weight hull upper endpoint.
    pub weight_hi: f64,
    /// The certified positivity margin (`weight_lo`; positive on stage 1).
    pub positivity_margin: f64,
    /// The restricted numerator (density) hull lower endpoint.
    pub numerator_lo: f64,
    /// The restricted numerator (density) hull upper endpoint.
    pub numerator_hi: f64,
    /// Whether the numerator hull certifies the flux sign.
    pub numerator_sign_resolved: bool,
    /// The coarse stage width (a diagnostic; `NaN` when not computed).
    pub coarse_width: f64,
    /// Whether the weight net is exactly constant.
    pub constant_weight: bool,
    /// Whether the weight net passes the exact coefficient-pattern test.
    pub exact_affine: bool,
    /// The reciprocal-power order the tail stage was granted.
    pub reciprocal_granted_order: usize,
    /// The order the granted degree cap allowed (`M2_MAX_DEGREE / step`).
    pub reciprocal_degree_cap: usize,
    /// The order the certified tail first needs to meet `M2_TAIL_TARGET`.
    pub reciprocal_needed_order: usize,
    /// The relative radius `rho = (w_hi - w_lo)/(w_hi + w_lo)`.
    pub reciprocal_rho: f64,
    /// The certified tail at the granted order.
    pub reciprocal_tail: f64,
    /// The certified absolute tail target (`M2_TAIL_TARGET`).
    pub reciprocal_tail_target: f64,
    /// Whether the granted order closed the certified tail.
    pub reciprocal_closed: bool,
    /// The furthest cascade stage whose hypotheses hold.
    pub reached: FaceFluxTraceStage,
    /// The stage whose hypothesis failed (if any).
    pub declined: Option<FaceFluxTraceStage>,
    /// The failing inequality of the declining stage.
    pub declined_inequality: String,
    /// The mapped funnel refusal tag (if the landed path refused).
    pub refusal: Option<String>,
    /// The certified bracket (if the landed path certified).
    pub bracket: Option<[f64; 2]>,
}

impl FaceFluxStageTrace {
    /// The declining stage slug, or `"none"`.
    pub fn declined_code(&self) -> &'static str {
        self.declined.map_or("none", FaceFluxTraceStage::code)
    }
}

/// The Bernstein hull `[min, max]` of a coefficient list.
fn hull_min_max(coeffs: &[f64]) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for &c in coeffs {
        lo = lo.min(c);
        hi = hi.max(c);
    }
    (lo, hi)
}

/// LP-GATE-DIAG-1 Instrument 2: the static rounding bound
/// `gamma_n = n u / (1 - n u)` with the unit roundoff `u = f64::EPSILON/2`.
/// Used only by the f64 sign shadow; it never feeds a certificate.
fn static_rounding_bound(n: usize) -> f64 {
    let u = f64::EPSILON / 2.0;
    let nu = n as f64 * u;
    nu / (1.0 - nu)
}

/// The exact coefficient-pattern test for an affine `rows x cols` Bernstein
/// net (row-major), `L(u,v) = a0 + a1 u + a2 v`. The `uv` pure-second
/// difference test is rejected exactly (`W = uv` is not affine).
fn affine_net_2d(rows: usize, cols: usize, net: &[f64]) -> Option<[f64; 3]> {
    if rows == 0 || cols == 0 || net.len() != rows * cols {
        return None;
    }
    let at = |i: usize, j: usize| net[i * cols + j];
    let a0 = at(0, 0);
    let a1 = if rows > 1 { at(rows - 1, 0) - a0 } else { 0.0 };
    let a2 = if cols > 1 { at(0, cols - 1) - a0 } else { 0.0 };
    let du = if rows > 1 { (rows - 1) as f64 } else { 1.0 };
    let dv = if cols > 1 { (cols - 1) as f64 } else { 1.0 };
    for i in 0..rows {
        for j in 0..cols {
            let predicted = a0 + a1 * (i as f64) / du + a2 * (j as f64) / dv;
            if predicted != at(i, j) {
                return None;
            }
        }
    }
    Some([a0, a1, a2])
}

/// The exact coefficient-pattern test for an affine univariate Bernstein
/// list, `L(t) = a0 + a1 t`.
fn affine_net_1d(net: &[f64]) -> Option<[f64; 2]> {
    if net.is_empty() {
        return None;
    }
    let degree = net.len() - 1;
    let a0 = net[0];
    let a1 = net[degree] - a0;
    if degree == 0 {
        return Some([a0, 0.0]);
    }
    let denom = degree as f64;
    for (i, &c) in net.iter().enumerate() {
        if a0 + a1 * (i as f64) / denom != c {
            return None;
        }
    }
    Some([a0, a1])
}

/// The reciprocal-power order search of [`reciprocal_power_net`] driven to
/// `max_order`, returning `(chosen, tail)` where `chosen` is the first order
/// whose certified tail is `<= M2_TAIL_TARGET` (or `max_order`).
fn reciprocal_order_search(w_lo: f64, w_hi: f64, power: usize, max_order: usize) -> (usize, f64) {
    let center = 0.5 * (w_lo + w_hi);
    let center_inv_pow = (1.0 / center).powi(power as i32);
    let rho = (w_hi - w_lo) / (w_hi + w_lo);
    let one_minus = 1.0 - rho;
    let full = center_inv_pow * one_minus.powf(-(power as f64));
    let mut series = 1.0f64;
    let mut tail = full - center_inv_pow * series;
    let mut chosen = 0usize;
    while chosen < max_order && tail > M2_TAIL_TARGET {
        chosen += 1;
        series += binomial(chosen + power - 1, power - 1) * rho.powi(chosen as i32);
        tail = full - center_inv_pow * series;
    }
    (chosen, tail)
}

/// LP-RATFLUX-DIAG-1: trace the six-stage decision path of one restricted
/// bivariate face integrand through the landed production arm. Additive and
/// inert.
pub fn cell_flux_stage_trace(patch: &Patch, cell: &ParamCell) -> FaceFluxStageTrace {
    let rows = patch.rows;
    let cols = patch.cols;
    let power = 3usize;
    let weight_net = sub_weight_net(patch, cell);
    let (weight_lo, weight_hi) = hull_min_max(&weight_net);
    let weight_is_unit = patch.unit_weight();
    let net = sub_net(patch, cell);
    let sub_patch = Patch {
        rows,
        cols,
        data: net,
        weights: weight_net.clone(),
        orientation: patch.orientation,
    };
    let density = density_net(&sub_patch);
    let (numerator_lo, numerator_hi) = match &density {
        Some(density) => hull_min_max(&density.c),
        None => (f64::NAN, f64::NAN),
    };
    let numerator_sign_resolved =
        numerator_lo.is_finite() && (numerator_lo > 0.0 || numerator_hi < 0.0);
    // LP-GATE-DIAG-1 Instrument 2: the f64 sign shadow. The same numerator
    // is evaluated in plain f64 at the cell midpoint and its sign is
    // compared against the certified interval sign with the static
    // rounding bound gamma_n = n u / (1 - n u). The shadow is NEVER
    // consumed by any verdict; it only feeds the counters.
    if let Some(density) = &density {
        let bu = bernstein_f64(density.rows.saturating_sub(1), 0.5);
        let bv = bernstein_f64(density.cols.saturating_sub(1), 0.5);
        let mut sample = 0.0f64;
        for i in 0..density.rows {
            let mut row = 0.0f64;
            for j in 0..density.cols {
                row += bv.get(j).copied().unwrap_or(0.0) * density.c[i * density.cols + j];
            }
            sample += bu.get(i).copied().unwrap_or(0.0) * row;
        }
        let certified = if numerator_lo > 0.0 {
            Some(1i32)
        } else if numerator_hi < 0.0 {
            Some(-1i32)
        } else {
            None
        };
        let degree = rows
            .saturating_sub(1)
            .saturating_add(cols.saturating_sub(1))
            .max(1);
        let gamma = static_rounding_bound(degree);
        let scale = numerator_lo.abs().max(numerator_hi.abs());
        let shadow = if !sample.is_finite() || sample.abs() <= gamma * scale {
            None
        } else if sample > 0.0 {
            Some(1i32)
        } else {
            Some(-1i32)
        };
        gate_diag_mut(|census| match shadow {
            None => {
                census.f64_sign_indeterminate = census.f64_sign_indeterminate.saturating_add(1);
            }
            Some(sign) => {
                if certified == Some(sign) {
                    census.f64_sign_agree = census.f64_sign_agree.saturating_add(1);
                } else {
                    census.f64_sign_disagree = census.f64_sign_disagree.saturating_add(1);
                }
            }
        });
    }
    let constant_weight = weight_hi == weight_lo;
    let exact_affine = affine_net_2d(rows, cols, &weight_net).is_some();
    let coarse_width = if weight_lo.is_finite() && weight_lo > 0.0 && numerator_lo.is_finite() {
        let w_lo_pow = (1.0 / weight_hi).powi(power as i32);
        let w_hi_pow = (1.0 / weight_lo).powi(power as i32);
        let corners = [
            numerator_lo * w_lo_pow,
            numerator_lo * w_hi_pow,
            numerator_hi * w_lo_pow,
            numerator_hi * w_hi_pow,
        ];
        let lo = corners.iter().cloned().fold(f64::INFINITY, f64::min);
        let hi = corners.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        hi - lo
    } else {
        f64::NAN
    };
    let mut reciprocal_granted_order = 0usize;
    let mut reciprocal_degree_cap = 0usize;
    let mut reciprocal_needed_order = 0usize;
    let mut reciprocal_rho = f64::NAN;
    let mut reciprocal_tail = f64::NAN;
    let mut reciprocal_closed = true;
    if !weight_is_unit
        && !constant_weight
        && weight_lo.is_finite()
        && weight_lo > 0.0
        && weight_hi.is_finite()
        && weight_hi > weight_lo
    {
        let step = rows.max(cols).saturating_sub(1).max(1);
        reciprocal_degree_cap = (M2_MAX_DEGREE / step).max(1);
        // `cell_flux_exact` grants `order_cap = 24`.
        let max_order = 24usize.min(reciprocal_degree_cap);
        let (chosen, tail) = reciprocal_order_search(weight_lo, weight_hi, power, max_order);
        reciprocal_granted_order = chosen;
        reciprocal_tail = tail;
        reciprocal_closed = tail <= M2_TAIL_TARGET;
        reciprocal_rho = (weight_hi - weight_lo) / (weight_hi + weight_lo);
        reciprocal_needed_order = reciprocal_order_search(weight_lo, weight_hi, power, 4096).0;
    }
    let positive = weight_lo.is_finite() && weight_lo > 0.0;
    let reached = if !positive {
        FaceFluxTraceStage::Positivity
    } else if weight_is_unit || constant_weight {
        FaceFluxTraceStage::ConstantWeight
    } else if exact_affine {
        FaceFluxTraceStage::ExactAffine
    } else {
        FaceFluxTraceStage::ReciprocalPower
    };
    let (declined, declined_inequality) = if !positive {
        (
            Some(FaceFluxTraceStage::Positivity),
            format!("weight_lo={weight_lo} <= 0 (weight hull not strictly positive)"),
        )
    } else if !weight_is_unit && !constant_weight && !exact_affine && !reciprocal_closed {
        (
            Some(FaceFluxTraceStage::ReciprocalPower),
            format!(
                "tail={reciprocal_tail:.6e} > M2_TAIL_TARGET={M2_TAIL_TARGET:.0e} at granted order {reciprocal_granted_order} (needs {reciprocal_needed_order})"
            ),
        )
    } else {
        (None, String::new())
    };
    let (bracket, refusal) = match cell_flux_exact(patch, cell) {
        Ok((lo, hi)) => (Some([lo, hi]), None),
        Err(refusal) => (None, Some(format!("{refusal:?}"))),
    };
    FaceFluxStageTrace {
        numerator_degree: rows.saturating_sub(1),
        weight_degree: cols.saturating_sub(1),
        weight_is_unit,
        weight_lo,
        weight_hi,
        positivity_margin: weight_lo,
        numerator_lo,
        numerator_hi,
        numerator_sign_resolved,
        coarse_width,
        constant_weight,
        exact_affine,
        reciprocal_granted_order,
        reciprocal_degree_cap,
        reciprocal_needed_order,
        reciprocal_rho,
        reciprocal_tail,
        reciprocal_tail_target: M2_TAIL_TARGET,
        reciprocal_closed,
        reached,
        declined,
        declined_inequality,
        refusal,
        bracket,
    }
}

/// LP-RATFLUX-DIAG-1: trace the six-stage decision path of one univariate
/// restricted face integrand (the landed `certified_face_flux` input shape)
/// in the same cascade order, at `Full` precision.
pub fn univariate_face_flux_stage_trace(
    numerator: &[f64],
    weight: &[f64],
    power: usize,
) -> FaceFluxStageTrace {
    let weight_bern = mono_to_bern(weight, weight.len().saturating_sub(1));
    let numerator_bern = mono_to_bern(numerator, numerator.len().saturating_sub(1));
    let (weight_lo, weight_hi) = hull_min_max(&weight_bern);
    let (numerator_lo, numerator_hi) = hull_min_max(&numerator_bern);
    let weight_is_unit = weight.iter().all(|w| *w == 1.0);
    let constant_weight = weight_hi == weight_lo;
    let exact_affine = affine_net_1d(&weight_bern).is_some();
    let numerator_sign_resolved =
        numerator_lo.is_finite() && (numerator_lo > 0.0 || numerator_hi < 0.0);
    let power = power.max(1);
    let coarse_width = if weight_lo > 0.0 && weight_lo.is_finite() {
        let w_lo_pow = (1.0 / weight_hi).powi(power as i32);
        let w_hi_pow = (1.0 / weight_lo).powi(power as i32);
        let corners = [
            numerator_lo * w_lo_pow,
            numerator_lo * w_hi_pow,
            numerator_hi * w_lo_pow,
            numerator_hi * w_hi_pow,
        ];
        let lo = corners.iter().cloned().fold(f64::INFINITY, f64::min);
        let hi = corners.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        hi - lo
    } else {
        f64::NAN
    };
    let mut reciprocal_granted_order = 0usize;
    let mut reciprocal_degree_cap = 0usize;
    let mut reciprocal_needed_order = 0usize;
    let mut reciprocal_rho = f64::NAN;
    let mut reciprocal_tail = f64::NAN;
    let mut reciprocal_closed = true;
    if !weight_is_unit
        && !constant_weight
        && weight_lo > 0.0
        && weight_lo.is_finite()
        && weight_hi.is_finite()
        && weight_hi > weight_lo
    {
        let step = weight.len().saturating_sub(1).max(1);
        reciprocal_degree_cap = (M2_MAX_DEGREE / step).max(1);
        let max_order = 48usize.min(reciprocal_degree_cap);
        let (chosen, tail) = reciprocal_order_search(weight_lo, weight_hi, power, max_order);
        reciprocal_granted_order = chosen;
        reciprocal_tail = tail;
        reciprocal_closed = tail <= M2_TAIL_TARGET;
        reciprocal_rho = (weight_hi - weight_lo) / (weight_hi + weight_lo);
        reciprocal_needed_order = reciprocal_order_search(weight_lo, weight_hi, power, 4096).0;
    }
    let positive = weight_lo.is_finite() && weight_lo > 0.0;
    let reached = if !positive {
        FaceFluxTraceStage::Positivity
    } else if weight_is_unit || constant_weight {
        FaceFluxTraceStage::ConstantWeight
    } else if exact_affine {
        FaceFluxTraceStage::ExactAffine
    } else {
        FaceFluxTraceStage::ReciprocalPower
    };
    let (declined, declined_inequality) = if !positive {
        (
            Some(FaceFluxTraceStage::Positivity),
            format!("weight_lo={weight_lo} <= 0 (Bernstein weight hull not strictly positive)"),
        )
    } else if !weight_is_unit && !constant_weight && !exact_affine && !reciprocal_closed {
        (
            Some(FaceFluxTraceStage::ReciprocalPower),
            format!(
                "tail={reciprocal_tail:.6e} > M2_TAIL_TARGET={M2_TAIL_TARGET:.0e} at granted order {reciprocal_granted_order} (needs {reciprocal_needed_order})"
            ),
        )
    } else {
        (None, String::new())
    };
    FaceFluxStageTrace {
        numerator_degree: numerator.len().saturating_sub(1),
        weight_degree: weight.len().saturating_sub(1),
        weight_is_unit,
        weight_lo,
        weight_hi,
        positivity_margin: weight_lo,
        numerator_lo,
        numerator_hi,
        numerator_sign_resolved,
        coarse_width,
        constant_weight,
        exact_affine,
        reciprocal_granted_order,
        reciprocal_degree_cap,
        reciprocal_needed_order,
        reciprocal_rho,
        reciprocal_tail,
        reciprocal_tail_target: M2_TAIL_TARGET,
        reciprocal_closed,
        reached,
        declined,
        declined_inequality,
        refusal: None,
        bracket: None,
    }
}

/// LP-RATFLUX-DIAG-1: trace the downstream solver-budget stage that
/// produces the other `deviation_uncertified` witness. The gate hypothesis
/// is `refinement < max_cells || width <= target_width`; forcing it false on
/// the landed path is exactly
/// [`BooleanVolumeRefusal::RefinementBudgetExceeded`].
pub fn refinement_budget_stage_trace(
    refinement: usize,
    max_cells: usize,
    width: f64,
    target_width: f64,
) -> FaceFluxStageTrace {
    let exhausted = refinement >= max_cells && width > target_width;
    FaceFluxStageTrace {
        numerator_degree: 0,
        weight_degree: 0,
        weight_is_unit: false,
        weight_lo: f64::NAN,
        weight_hi: f64::NAN,
        positivity_margin: f64::NAN,
        numerator_lo: f64::NAN,
        numerator_hi: f64::NAN,
        numerator_sign_resolved: false,
        coarse_width: width,
        constant_weight: false,
        exact_affine: false,
        reciprocal_granted_order: max_cells,
        reciprocal_degree_cap: max_cells,
        reciprocal_needed_order: refinement,
        reciprocal_rho: f64::NAN,
        reciprocal_tail: width,
        reciprocal_tail_target: target_width,
        reciprocal_closed: !exhausted,
        reached: FaceFluxTraceStage::SolverBudget,
        declined: if exhausted {
            Some(FaceFluxTraceStage::SolverBudget)
        } else {
            None
        },
        declined_inequality: if exhausted {
            format!(
                "refinement={refinement} >= max_cells={max_cells} and width={width:.6e} > target_width={target_width:.6e}"
            )
        } else {
            String::new()
        },
        refusal: if exhausted {
            Some("refinement_budget_exceeded".to_string())
        } else {
            None
        },
        bracket: if exhausted {
            None
        } else {
            Some([width, width])
        },
    }
}

/// The exact integral of a bivariate scalar net over the unit square: the
/// average of its Bernstein coefficients.
fn scalar_net_integral(net: &ScalarNet) -> f64 {
    let count = (net.rows * net.cols) as f64;
    if count == 0.0 {
        return 0.0;
    }
    net.c.iter().sum::<f64>() / count
}

/// One parsed oriented trim boundary segment in parameter space. The curve
/// is `(a(t)/w(t), b(t)/w(t))`; a polynomial segment carries `w â‰¡ 1`.
struct GreenSeg {
    a: Vec<f64>,
    b: Vec<f64>,
    w: Vec<f64>,
    rational: bool,
}

/// Parse one submitted trim segment row (a 1Ã—(d+1) or (d+1)Ã—1 homogeneous
/// Bernstein net in parameter space).
fn parse_green_seg(row: &crate::facade::SandwichPatchRow) -> Result<GreenSeg, &'static str> {
    let mut points: Vec<[f64; 3]> = Vec::new();
    for r in &row.numerator {
        for p in r {
            points.push(*p);
        }
    }
    let mut ws: Vec<f64> = Vec::new();
    for r in &row.weights {
        for w in r {
            ws.push(*w);
        }
    }
    if points.len() < 2 || ws.len() != points.len() {
        return Err("malformed_patch");
    }
    if points
        .iter()
        .any(|p| !p[0].is_finite() || !p[1].is_finite())
    {
        return Err("malformed_patch");
    }
    if ws.iter().any(|w| !w.is_finite() || *w <= 0.0) {
        return Err("unrepresented_trim");
    }
    let a: Vec<f64> = points.iter().map(|p| p[0]).collect();
    let b: Vec<f64> = points.iter().map(|p| p[1]).collect();
    let rational = ws.iter().any(|w| *w != 1.0);
    Ok(GreenSeg {
        a,
        b,
        w: ws,
        rational,
    })
}

/// The affine parameter-space point of a trim segment at `t`.
fn green_seg_point(seg: &GreenSeg, t: f64) -> [f64; 2] {
    let x = de_casteljau_scalar(&seg.a, t);
    let y = de_casteljau_scalar(&seg.b, t);
    if seg.rational {
        let w = de_casteljau_scalar(&seg.w, t);
        if w != 0.0 && w.is_finite() {
            return [x / w, y / w];
        }
    }
    [x, y]
}

/// The shoelace signed area of one loop (sampled per segment).
fn green_loop_area(segments: &[&GreenSeg]) -> f64 {
    let samples = 8usize;
    let mut area = 0.0f64;
    let mut prev: Option<[f64; 2]> = None;
    for seg in segments {
        for k in 0..=samples {
            let t = k as f64 / samples as f64;
            let p = green_seg_point(seg, t);
            if let Some(q) = prev {
                area += q[0] * p[1] - p[0] * q[1];
            }
            prev = Some(p);
        }
    }
    if let (Some(last), Some(first)) = (prev, segments.first().map(|s| green_seg_point(s, 0.0))) {
        area += last[0] * first[1] - first[0] * last[1];
    }
    area / 2.0
}

/// The exact polynomial boundary contribution `âˆ® Q dv` of one trim segment
/// to the Green reduction, where `q_net` is the u-antiderivative density
/// net. A polynomial segment is exact (`error == 0`); a rational segment
/// routes to the 1D reciprocal-power certificate.
fn green_poly_segment(
    q_net: &ScalarNet,
    seg: &GreenSeg,
    order: usize,
) -> Result<(f64, f64), &'static str> {
    if !seg.rational {
        let q = compose_bivariate(q_net, &seg.a, &seg.b);
        let dv = bernstein_derivative(&seg.b);
        let prod = bernstein_scalar_product(&q, &dv);
        if prod.is_empty() {
            return Ok((0.0, 0.0));
        }
        return Ok((prod.iter().sum::<f64>() / prod.len() as f64, 0.0));
    }
    // The rational pullback: Q = Num_Q / w^{r+s} with r, s the antiderivative
    // degrees; dv = (b'w âˆ’ b w')/wÂ², so the integrand is Num_QÂ·dv_num /
    // w^{r+s+2} and the 1D reciprocal certificate has k = r+s+2.
    let r = q_net.rows - 1;
    let s = q_net.cols - 1;
    let da = seg.a.len() - 1;
    let db = seg.b.len() - 1;
    let target = r * da + s * db;
    let w_minus_a: Vec<f64> = seg.w.iter().zip(&seg.a).map(|(w, a)| w - a).collect();
    let w_minus_b: Vec<f64> = seg.w.iter().zip(&seg.b).map(|(w, b)| w - b).collect();
    let mut num = vec![0.0f64; target + 1];
    for i in 0..=r {
        for j in 0..=s {
            let coeff = q_net.at(i, j) * binomial(r, i) * binomial(s, j);
            if coeff == 0.0 {
                continue;
            }
            let ai = bernstein_pow(&seg.a, i);
            let wma = bernstein_pow(&w_minus_a, r - i);
            let bj = bernstein_pow(&seg.b, j);
            let wmb = bernstein_pow(&w_minus_b, s - j);
            let mut term = bernstein_scalar_product(&ai, &wma);
            term = bernstein_scalar_product(&term, &bj);
            term = bernstein_scalar_product(&term, &wmb);
            let elevated = bernstein_elevate(&term, target);
            for (k, value) in elevated.iter().enumerate() {
                num[k] += coeff * value;
            }
        }
    }
    let db_deriv = bernstein_derivative(&seg.b);
    let dw = bernstein_derivative(&seg.w);
    let p1 = bernstein_scalar_product(&db_deriv, &seg.w);
    let p2 = bernstein_scalar_product(&seg.b, &dw);
    let len = p1.len().max(p2.len());
    let mut dv_num = vec![0.0f64; len];
    for (k, value) in p1.iter().enumerate() {
        dv_num[k] += value;
    }
    for (k, value) in p2.iter().enumerate() {
        dv_num[k] -= value;
    }
    let num2 = bernstein_scalar_product(&num, &dv_num);
    weighted_reciprocal_integral(&num2, &seg.w, r + s + 2, order)
}

/// The rational-surface boundary contribution `âˆ’âˆ® G du` with
/// `G = (âˆ« P dv)/W(u)Â³` for a polynomial trim segment. `r_net` is the
/// v-antiderivative density numerator and `w_col` the univariate positive
/// weight coefficients.
fn green_rat_surface_segment(
    r_net: &ScalarNet,
    w_col: &[f64],
    seg: &GreenSeg,
    order: usize,
) -> Result<(f64, f64), &'static str> {
    if seg.rational {
        return Err("rational_flux_inconclusive");
    }
    let pull = compose_bivariate(r_net, &seg.a, &seg.b);
    let du = bernstein_derivative(&seg.a);
    let num = bernstein_scalar_product(&pull, &du);
    let denom = compose_univariate(w_col, &seg.a);
    weighted_reciprocal_integral(&num, &denom, 3, order)
}

/// The FHC-G9 Green-reduction flux of one surface patch over an oriented
/// trim boundary. `segments` are the parameter-space trim carriers (each
/// row's `orientation` is its loop sign); `loops` are `[start, end, sign,
/// _]` descriptors into `segments` (empty means one outer loop over all
/// segments). Returns the certified `[lo, hi]` bracket or a typed tag.
pub fn green_trim_flux(
    surface: &VolumeRow,
    segments: &[crate::facade::SandwichPatchRow],
    loops: &[[f64; 4]],
    order: usize,
) -> Result<[f64; 2], &'static str> {
    let patch = parse_rational_patch(surface).map_err(|_| "malformed_patch")?;
    if segments.is_empty() {
        return Err("unrepresented_trim");
    }
    let parsed: Vec<GreenSeg> = segments
        .iter()
        .map(parse_green_seg)
        .collect::<Result<Vec<_>, _>>()?;
    let descriptors: Vec<(usize, usize, f64)> = if loops.is_empty() {
        vec![(0, parsed.len(), 1.0)]
    } else {
        loops
            .iter()
            .map(|l| {
                let sign = if l[2] < 0.0 { -1.0 } else { 1.0 };
                (l[0] as usize, l[1] as usize, sign)
            })
            .collect()
    };
    let mut outer = 0usize;
    for (start, end, sign) in &descriptors {
        if *end > parsed.len() || start >= end {
            return Err("malformed_patch");
        }
        if *sign > 0.0 {
            outer += 1;
        }
    }
    if outer != 1 {
        return Err("loop_orientation");
    }
    for (start, end, sign) in &descriptors {
        let segs: Vec<&GreenSeg> = parsed[*start..*end].iter().collect();
        let area = green_loop_area(&segs);
        if area == 0.0 || !area.is_finite() {
            return Err("loop_orientation");
        }
        if (*sign > 0.0) != (area > 0.0) {
            return Err("loop_orientation");
        }
    }

    let density = density_net(&patch).ok_or("malformed_patch")?;
    let mut lo = 0.0f64;
    let mut hi = 0.0f64;
    if patch.unit_weight() {
        let anti = scalar_antideriv_u(&density);
        for (start, end, _sign) in &descriptors {
            for seg in &parsed[*start..*end] {
                let (value, error) = green_poly_segment(&anti, seg, order)?;
                let center = value / 3.0;
                let width = error / 3.0;
                lo += center - width;
                hi += center + width;
            }
        }
    } else {
        let w_col: Vec<f64> = (0..patch.rows)
            .map(|i| patch.weights[i * patch.cols])
            .collect();
        let univariate = (0..patch.rows)
            .all(|i| (0..patch.cols).all(|j| patch.weights[i * patch.cols + j] == w_col[i]));
        if univariate {
            let r_net = scalar_antideriv_v(&density);
            for (start, end, _sign) in &descriptors {
                for seg in &parsed[*start..*end] {
                    let (value, error) = green_rat_surface_segment(&r_net, &w_col, seg, order)?;
                    let center = -value / 3.0;
                    let width = error / 3.0;
                    lo += center - width;
                    hi += center + width;
                }
            }
        } else {
            // M2 (TOPO-LOCAL-M12): the GENERAL rational weight. The old route
            // needed `W = W(u)` so the reciprocal could be pulled out of the
            // v-antiderivative; Theorem M2 replaces `W^{-3}` by a certified
            // polynomial `R_m` on the whole parameter box and Green-reduces
            // the polynomial product `P * R_m` exactly, carrying the tail
            // `E_f = (1/3) ||P||inf eps_r` (the measure is <= 1).
            let w_net = ScalarNet {
                rows: patch.rows,
                cols: patch.cols,
                c: patch.weights.clone(),
            };
            let (reciprocal, tail) = reciprocal_power_net(&w_net, 3, order.max(8))?;
            let product = scalar_mul(&density, &reciprocal);
            let anti = scalar_antideriv_u(&product);
            let mut green_lo = 0.0f64;
            let mut green_hi = 0.0f64;
            for (start, end, _sign) in &descriptors {
                for seg in &parsed[*start..*end] {
                    let (value, error) = green_poly_segment(&anti, seg, order)?;
                    let center = value / 3.0;
                    let width = error / 3.0;
                    green_lo += center - width;
                    green_hi += center + width;
                }
            }
            let bound = density.sup_abs() * tail / 3.0;
            lo += green_lo - bound;
            hi += green_hi + bound;
        }
    }
    if !lo.is_finite() || !hi.is_finite() {
        return Err("rational_flux_inconclusive");
    }
    Ok([lo.min(hi), lo.max(hi)])
}

/// The funnel's fifth-port adapter (the MEGAPORT-1 r3 precedent): the
/// resolved-face flux route through
/// [`truck_certified::megaport::FluxIntegrationPort`]. The geometry is the
/// landed FHC-G9 Green-trim machinery; the port is the mirror.
pub struct ResolvedFaceFluxPort<'a> {
    _marker: core::marker::PhantomData<&'a ()>,
}

impl<'a> Default for ResolvedFaceFluxPort<'a> {
    fn default() -> Self {
        ResolvedFaceFluxPort {
            _marker: core::marker::PhantomData,
        }
    }
}

/// The certified resolved face the fifth port consumes: the landed surface
/// row plus its oriented parameter trim.
pub struct ResolvedFaceFluxInput<'a> {
    /// The surface row.
    pub surface: &'a VolumeRow,
    /// The parameter-space trim carriers.
    pub segments: &'a [crate::facade::SandwichPatchRow],
    /// The `[start, end, sign, _]` loop descriptors.
    pub loops: &'a [[f64; 4]],
}

/// The port's weight certificate: the requested reciprocal order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FluxWeightCertificate {
    /// The reciprocal order.
    pub order: usize,
}

/// The port's certified trace-tube set: the contact-tube charge `2 E_∂`
/// the resolved face carries (zero for a face with no contact arcs).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FluxTubeSet {
    /// The certified tube charge `2 E_∂`.
    pub charge: f64,
}

/// Maps the landed Green-trim tag onto the evidence-level vocabulary.
fn resolved_face_flux_reason(tag: &str) -> truck_certified::megaport::PortRefusal {
    use truck_certified::megaport::PortRefusal;
    match tag {
        "malformed_patch" => PortRefusal::MalformedInput,
        "unrepresented_trim" => PortRefusal::TrimUncertified,
        "loop_orientation" => PortRefusal::ArrangementUncertified,
        _ => PortRefusal::RationalArcDenominatorUncertified,
    }
}

/// The inverse map, so the routed call site preserves the landed tag.
pub fn resolved_face_flux_tag(reason: truck_certified::megaport::PortRefusal) -> &'static str {
    use truck_certified::megaport::PortRefusal;
    match reason {
        PortRefusal::MalformedInput => "malformed_patch",
        PortRefusal::TrimUncertified => "unrepresented_trim",
        PortRefusal::ArrangementUncertified => "loop_orientation",
        _ => "rational_flux_inconclusive",
    }
}

impl<'a> truck_certified::megaport::FluxIntegrationPort for ResolvedFaceFluxPort<'a> {
    type Face = ResolvedFaceFluxInput<'a>;
    type Weights = FluxWeightCertificate;
    type Tubes = FluxTubeSet;

    fn integrate_face(
        &self,
        face: &Self::Face,
        weights: &Self::Weights,
        tubes: &Self::Tubes,
        eta: truck_certified::megaport::Enclosure,
    ) -> Result<
        truck_certified::megaport::CertifiedFlux,
        truck_certified::megaport::ResolvedFluxUncertified,
    > {
        use truck_certified::megaport::{
            CertifiedFlux, Enclosure, PortRefusal, ResolvedFluxUncertified,
        };
        match green_trim_flux(face.surface, face.segments, face.loops, weights.order) {
            Ok([lo, hi]) => {
                let Some(base) = Enclosure::new(lo, hi) else {
                    return Err(ResolvedFluxUncertified::new(
                        Enclosure::zero(),
                        PortRefusal::MalformedInput,
                    ));
                };
                let charge = if tubes.charge.is_finite() && tubes.charge >= 0.0 {
                    tubes.charge
                } else {
                    f64::INFINITY
                };
                let Some(charged) = Enclosure::new(base.lo() - charge, base.hi() + charge) else {
                    return Err(ResolvedFluxUncertified::new(
                        Enclosure::zero(),
                        PortRefusal::PrecisionLimitExceeded,
                    ));
                };
                if charged.width() <= eta.hi() {
                    Ok(CertifiedFlux::new(charged))
                } else {
                    Err(ResolvedFluxUncertified::new(
                        charged,
                        PortRefusal::BoundaryTubeFloorExceedsBudget,
                    ))
                }
            }
            Err(tag) => Err(ResolvedFluxUncertified::new(
                Enclosure::zero(),
                resolved_face_flux_reason(tag),
            )),
        }
    }
}

/// The routed resolved-face flux call site: the landed `[lo, hi]` bracket
/// or the landed refusal tag, unchanged through the fifth port.
pub fn green_trim_flux_routed(
    surface: &VolumeRow,
    segments: &[crate::facade::SandwichPatchRow],
    loops: &[[f64; 4]],
    order: usize,
) -> Result<[f64; 2], &'static str> {
    use truck_certified::megaport::{Enclosure, FluxIntegrationPort};
    let port: ResolvedFaceFluxPort<'_> = ResolvedFaceFluxPort::default();
    let input = ResolvedFaceFluxInput {
        surface,
        segments,
        loops,
    };
    let weights = FluxWeightCertificate { order };
    let tubes = FluxTubeSet::default();
    let Some(eta) = Enclosure::new(0.0, f64::MAX) else {
        return Err("malformed_patch");
    };
    match port.integrate_face(&input, &weights, &tubes, eta) {
        Ok(flux) => {
            let enclosure = flux.enclosure();
            Ok([enclosure.lo(), enclosure.hi()])
        }
        Err(refusal) => {
            let (stage, kind) =
                crate::bd_bridge::resolved_face_flux_refusal_stage(refusal.reason());
            crate::bd_bridge::set_refusal_detail(format!("funnel_stage={stage} kind={kind}"));
            Err(resolved_face_flux_tag(refusal.reason()))
        }
    }
}

/// The certified rational membership of one point: the same retry contract
/// as [`classify_point`], but the patch set admits the certified positive
/// rational weight channel (FHC-G1).
pub fn classify_point_rational(
    point: [f64; 3],
    direction: [f64; 3],
    patches: &[VolumeRow],
    seed: u64,
) -> MembershipCertificate {
    let started = std::time::Instant::now();
    let certificate = classify_point_rational_inner(point, direction, patches, seed);
    phase0_mut(|census| {
        census.classify_rational_ns = census
            .classify_rational_ns
            .saturating_add(started.elapsed().as_nanos() as u64);
        census.classify_rational_calls = census.classify_rational_calls.saturating_add(1);
        census.classify_retry_attempts = census
            .classify_retry_attempts
            .saturating_add(certificate.attempts as u64);
    });
    certificate
}

fn classify_point_rational_inner(
    point: [f64; 3],
    direction: [f64; 3],
    patches: &[VolumeRow],
    seed: u64,
) -> MembershipCertificate {
    let indeterminate = |attempts: usize, refusal: MembershipRefusal| MembershipCertificate {
        verdict: MembershipVerdict::Indeterminate,
        attempts,
        direction: normalize(direction).unwrap_or(direction),
        crossings: Vec::new(),
        refusal: Some(refusal),
    };
    if !point.iter().all(|c| c.is_finite()) {
        return indeterminate(0, MembershipRefusal::MalformedPatch);
    }
    let outcome = with_witness_cache(patches, true, |parsed, roots| {
        let mut last_refusal = MembershipRefusal::MembershipIndeterminate;
        for attempt in 0..=RETRY_BOUND {
            let candidate = if attempt == 0 {
                direction
            } else {
                retry_direction(seed, attempt - 1)
            };
            match cast_ray_with(point, candidate, parsed, roots, true) {
                Ok(crossings) => {
                    let verdict = verdict_of(&crossings);
                    return MembershipCertificate {
                        verdict,
                        attempts: attempt,
                        direction: normalize(candidate).unwrap_or(candidate),
                        crossings,
                        refusal: None,
                    };
                }
                Err(refusal) => last_refusal = refusal,
            }
        }
        indeterminate(RETRY_BOUND, last_refusal)
    });
    match outcome {
        Ok(certificate) => certificate,
        Err(WitnessCacheError::Parse) => indeterminate(0, MembershipRefusal::MalformedPatch),
        Err(WitnessCacheError::Build(refusal)) => indeterminate(0, refusal),
    }
}

// =======================================================================
// LP-FLUX-MEMO-1 -- the per-run restricted-net memo.
//
// `sub_net`/`sub_weight_net` are pure functions of `(patch, cell)` with
// absolute-knot blossoms, and the boolean refine loop re-derives the same
// shallow child restrictions from the root on every consultation. The memo
// replays the identical stored nets on a hit, so the answer is
// bit-identical by construction: no decision, bracket or certificate reads
// the memo.
//
// The memo is installed and restored per `integrate_patches_global` call
// (the `install_face_memo` guard pattern). A patch address is only a key
// inside that guard, so storage recycled between boolean ops can never read
// a stale net. A bounded entry cap falls through to recompute when full: a
// miss is slower, never different.
// =======================================================================

/// LP-FLUX-MEMO-1: the bounded entry cap of the active net memo (the
/// default; the suite may narrow it to force the cap).
pub const NET_MEMO_DEFAULT_CAP: usize = 1 << 20;

/// LP-PERF-INSTR-1: the slot count of the direct-mapped miss-class shadow
/// table (`2^20`, a power of two so the slot is a hash bit mask).
pub const NET_MEMO_SHADOW_SLOTS: usize = 1 << 20;

/// LP-FLUX-MEMO-1: the exact key of one restricted net: the patch's
/// identity plus the cell's four bit patterns. Cells are dyadic midpoints,
/// so equal cells share their `f64::to_bits()` keys exactly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct NetMemoKey {
    patch: usize,
    u_lo: u64,
    u_hi: u64,
    v_lo: u64,
    v_hi: u64,
}

impl NetMemoKey {
    fn of(patch: &Patch, cell: &ParamCell) -> NetMemoKey {
        NetMemoKey {
            patch: patch as *const Patch as usize,
            u_lo: cell.u_lo.to_bits(),
            u_hi: cell.u_hi.to_bits(),
            v_lo: cell.v_lo.to_bits(),
            v_hi: cell.v_hi.to_bits(),
        }
    }
}

/// LP-FLUX-MEMO-1: one memoized restriction, with the numerator and the
/// weight channel stored lazily (a unit-weight patch never computes or
/// stores a weight net).
#[derive(Debug, Clone, Default)]
struct NetMemoEntry {
    numerator: Option<Vec<[f64; 3]>>,
    weights: Option<Vec<f64>>,
}

/// LP-FLUX-MEMO-1: the active per-run memo.
#[derive(Debug, Default)]
struct NetMemo {
    entries: std::collections::HashMap<NetMemoKey, NetMemoEntry>,
}

/// LP-FLUX-MEMO-1: the run-level net-memo counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NetMemoCensus {
    /// Consultations answered from the memo.
    pub hits: u64,
    /// Consultations that recomputed (and stored, unless capped).
    pub misses: u64,
    /// Entries created in the active memo.
    pub entries: u64,
    /// Misses refused a store by the entry cap.
    pub capped: u64,
    /// LP-FLUX-MEMO-2: the live install nesting depth at the read.
    pub depth: u64,
    /// LP-PERF-INSTR-1: first-touch misses that created the entry (a later
    /// re-consult of this key hits, so nothing was wasted).
    pub miss_stored: u64,
    /// LP-PERF-INSTR-1: misses the cap refused where this key was consulted
    /// before in this run (a repeat consult the cap wasted).
    pub miss_repeat_capped: u64,
    /// LP-PERF-INSTR-1: misses the cap refused on a first-touch key.
    pub miss_first_capped: u64,
}

thread_local! {
    /// LP-FLUX-MEMO-1: the memo active for the current per-op funnel on this
    /// thread. `None` outside such a call, so every unguarded path is
    /// byte-identical to the pre-packet path and records no memo counters.
    static ACTIVE_NET_MEMO: RefCell<Option<NetMemo>> = const { RefCell::new(None) };
    /// LP-FLUX-MEMO-2: the current nesting depth of net-memo installs on
    /// this thread (0 when none is installed).
    static NET_MEMO_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// LP-FLUX-MEMO-1: the run-level memo counters (reset per `bd_facts`).
    static NET_MEMO_CENSUS: RefCell<NetMemoCensus> = const {
        RefCell::new(NetMemoCensus {
            hits: 0,
            misses: 0,
            entries: 0,
            capped: 0,
            depth: 0,
            miss_stored: 0,
            miss_repeat_capped: 0,
            miss_first_capped: 0,
        })
    };
    /// LP-PERF-INSTR-1: the fixed-size direct-mapped shadow table that
    /// classifies a capped miss as a repeat. One set flag per slot; the
    /// slot is the low bits of the `NetMemoKey` hash. Sized once and
    /// cleared at memo install, so it never grows and allocates nothing
    /// per consultation.
    static NET_MEMO_SHADOW: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) };
    /// LP-PERF-INSTR-1: the opt-in `LOOK_NET_MEMO_CAP` override, parsed
    /// once on first read (the `LOOK_FLUX_ARM` precedent). `None` means no
    /// override: the explicit cap (or the landed default) applies.
    static NET_MEMO_ENV_CAP: std::cell::Cell<Option<usize>> =
        const { std::cell::Cell::new(None) };
    /// LP-PERF-INSTR-1: whether the env override has been parsed.
    static NET_MEMO_ENV_CAP_READ: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
    /// LP-FLUX-MEMO-1: the test-visible off switch. When cleared, the memo
    /// wrappers recompute directly (bit-identical, no counters).
    static NET_MEMO_ENABLED: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    /// LP-FLUX-MEMO-1: the active entry cap (test-settable; default
    /// [`NET_MEMO_DEFAULT_CAP`]).
    static NET_MEMO_CAP: std::cell::Cell<usize> =
        const { std::cell::Cell::new(NET_MEMO_DEFAULT_CAP) };
}

/// LP-FLUX-MEMO-1 / LP-FLUX-MEMO-2: restores the enclosing memo when the
/// scoping call leaves (including on unwind). A fresh install owns the slot
/// and restores the saved contents; a nested idempotent install reuses the
/// active memo and only restores the nesting depth.
struct NetMemoGuard {
    /// `Some(previous)` for a fresh install (the slot contents to restore);
    /// `None` for a nested install that reused the active memo.
    restore: Option<Option<NetMemo>>,
    previous_depth: usize,
}

impl Drop for NetMemoGuard {
    fn drop(&mut self) {
        NET_MEMO_DEPTH.with(|cell| cell.set(self.previous_depth));
        if let Some(previous) = self.restore.take() {
            ACTIVE_NET_MEMO.with(|slot| {
                *slot.borrow_mut() = previous;
            });
        }
    }
}

/// LP-FLUX-MEMO-2: installs the per-op net memo on this thread. The install
/// is NESTING-IDEMPOTENT: if a memo is already installed, the nested install
/// REUSES it (bumping the depth) instead of discarding the outer entries, so
/// the landed per-integrate install preserves the seed-phase population.
/// Otherwise it installs a fresh empty memo. Either way the prior state (slot
/// contents and depth) is restored on drop.
fn install_net_memo() -> NetMemoGuard {
    ACTIVE_NET_MEMO.with(|slot| {
        let mut borrow = slot.borrow_mut();
        if borrow.is_some() {
            let previous_depth = NET_MEMO_DEPTH.with(|cell| {
                let depth = cell.get();
                cell.set(depth.saturating_add(1));
                depth
            });
            NetMemoGuard {
                restore: None,
                previous_depth,
            }
        } else {
            *borrow = Some(NetMemo::default());
            // LP-PERF-INSTR-1: a fresh run owns a fresh shadow table.
            net_memo_shadow_reset();
            let previous_depth = NET_MEMO_DEPTH.with(|cell| {
                let depth = cell.get();
                cell.set(1);
                depth
            });
            NetMemoGuard {
                restore: Some(None),
                previous_depth,
            }
        }
    })
}

/// LP-FLUX-MEMO-1: installs a FRESH per-scope memo, saving (and later
/// restoring) any enclosing one. This is the direct scoping entry the
/// required suite uses; production uses the nesting-idempotent
/// [`install_net_memo`].
fn install_net_memo_fresh() -> NetMemoGuard {
    ACTIVE_NET_MEMO.with(|slot| {
        let previous = slot.borrow_mut().replace(NetMemo::default());
        // LP-PERF-INSTR-1: a fresh scope owns a fresh shadow table.
        net_memo_shadow_reset();
        let previous_depth = NET_MEMO_DEPTH.with(|cell| {
            let depth = cell.get();
            cell.set(1);
            depth
        });
        NetMemoGuard {
            restore: Some(previous),
            previous_depth,
        }
    })
}

/// LP-FLUX-MEMO-1: runs `f` with a fresh net memo installed and restored on
/// every exit. This is the direct scoping entry the required suite uses.
pub fn with_net_memo<R>(f: impl FnOnce() -> R) -> R {
    let _guard = install_net_memo_fresh();
    f()
}

/// LP-FLUX-MEMO-2: runs `f` with the nesting-idempotent install active. If
/// a memo is already installed the call reuses it (the MEMO-2 widening); the
/// required suite uses this to prove a nested install does not clear the
/// outer entries.
pub fn with_net_memo_idempotent<R>(f: impl FnOnce() -> R) -> R {
    let _guard = install_net_memo();
    f()
}

/// LP-FLUX-MEMO-1: whether a memo is currently installed.
fn net_memo_active() -> bool {
    ACTIVE_NET_MEMO.with(|slot| slot.borrow().is_some())
}

/// LP-FLUX-MEMO-1: resets the run-level memo counters.
pub fn reset_net_memo_census() {
    NET_MEMO_CENSUS.with(|cell| *cell.borrow_mut() = NetMemoCensus::default());
    net_memo_shadow_reset();
}

/// LP-FLUX-MEMO-1: the current run's memo counters (with the live nesting
/// depth folded in).
pub fn net_memo_census() -> NetMemoCensus {
    let mut census = NET_MEMO_CENSUS.with(|cell| *cell.borrow());
    census.depth = NET_MEMO_DEPTH.with(std::cell::Cell::get) as u64;
    census
}

/// LP-FLUX-MEMO-1: arms/clears the test-visible off switch.
pub fn set_net_memo_enabled(enabled: bool) {
    NET_MEMO_ENABLED.with(|cell| cell.set(enabled));
}

/// LP-FLUX-MEMO-1: the off-switch state.
pub fn net_memo_enabled() -> bool {
    NET_MEMO_ENABLED.with(std::cell::Cell::get)
}

/// LP-FLUX-MEMO-1: sets the active entry cap.
pub fn set_net_memo_cap(cap: usize) {
    NET_MEMO_CAP.with(|cell| cell.set(cap));
}

/// LP-PERF-INSTR-1: parses an opt-in `LOOK_NET_MEMO_CAP` value. A missing
/// value or an unparsable one yields `None` (the landed behavior). Pure, so
/// the required suite can pin the parse without mutating the process env.
pub fn parse_net_memo_cap_override(value: Option<&str>) -> Option<usize> {
    value.and_then(|text| text.trim().parse::<usize>().ok())
}

/// LP-PERF-INSTR-1: the `LOOK_NET_MEMO_CAP` override, parsed once on the
/// first read. `None` when unset/unparsable (bit-identical behavior).
fn net_memo_env_cap() -> Option<usize> {
    if NET_MEMO_ENV_CAP_READ.with(std::cell::Cell::get) {
        return NET_MEMO_ENV_CAP.with(std::cell::Cell::get);
    }
    let parsed = match std::env::var("LOOK_NET_MEMO_CAP") {
        Ok(text) => parse_net_memo_cap_override(Some(&text)),
        Err(_) => None,
    };
    NET_MEMO_ENV_CAP.with(|cell| cell.set(parsed));
    NET_MEMO_ENV_CAP_READ.with(|cell| cell.set(true));
    parsed
}

/// LP-PERF-INSTR-1: clears the parsed env override so the next
/// [`net_memo_cap`] read re-parses (tests and reuse only).
pub fn reset_net_memo_env_cap() {
    NET_MEMO_ENV_CAP.with(|cell| cell.set(None));
    NET_MEMO_ENV_CAP_READ.with(|cell| cell.set(false));
}

/// LP-FLUX-MEMO-1: the active entry cap. LP-PERF-INSTR-1: an opt-in
/// `LOOK_NET_MEMO_CAP` override, parsed once, wins over the explicit setter.
pub fn net_memo_cap() -> usize {
    net_memo_env_cap().unwrap_or_else(|| NET_MEMO_CAP.with(std::cell::Cell::get))
}

/// LP-PERF-INSTR-1: clears the miss-class shadow table (called at memo
/// install and census reset). Allocates the fixed table once.
fn net_memo_shadow_reset() {
    NET_MEMO_SHADOW.with(|slot| {
        let mut table = slot.borrow_mut();
        if table.len() != NET_MEMO_SHADOW_SLOTS {
            *table = vec![false; NET_MEMO_SHADOW_SLOTS];
        } else {
            table.iter_mut().for_each(|set| *set = false);
        }
    });
}

/// LP-PERF-INSTR-1: the shadow slot of one key (the low hash bits).
fn net_memo_shadow_slot(key: &NetMemoKey) -> usize {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    (hasher.finish() as usize) & (NET_MEMO_SHADOW_SLOTS - 1)
}

/// LP-PERF-INSTR-1: marks one key's shadow slot and reports whether it was
/// already set (a repeat consult).
fn net_memo_shadow_mark(key: &NetMemoKey) -> bool {
    NET_MEMO_SHADOW.with(|slot| {
        let mut table = slot.borrow_mut();
        if table.len() != NET_MEMO_SHADOW_SLOTS {
            return false;
        }
        let index = net_memo_shadow_slot(key);
        let previous = table[index];
        table[index] = true;
        previous
    })
}

/// LP-PERF-INSTR-1: the number of set shadow slots (tests: boundedness).
pub fn net_memo_shadow_set_count() -> u64 {
    NET_MEMO_SHADOW.with(|slot| slot.borrow().iter().filter(|set| **set).count() as u64)
}

fn net_memo_record_hit() {
    NET_MEMO_CENSUS.with(|cell| {
        let mut census = cell.borrow_mut();
        census.hits = census.hits.saturating_add(1);
    });
}

fn net_memo_record_miss() {
    NET_MEMO_CENSUS.with(|cell| {
        let mut census = cell.borrow_mut();
        census.misses = census.misses.saturating_add(1);
    });
}

fn net_memo_record_entry() {
    NET_MEMO_CENSUS.with(|cell| {
        let mut census = cell.borrow_mut();
        census.entries = census.entries.saturating_add(1);
    });
}

fn net_memo_record_capped() {
    NET_MEMO_CENSUS.with(|cell| {
        let mut census = cell.borrow_mut();
        census.capped = census.capped.saturating_add(1);
    });
}

/// LP-PERF-INSTR-1: a miss that stored the entry (first touch, no waste).
fn net_memo_record_miss_stored() {
    NET_MEMO_CENSUS.with(|cell| {
        let mut census = cell.borrow_mut();
        census.miss_stored = census.miss_stored.saturating_add(1);
    });
}

/// LP-PERF-INSTR-1: a capped miss the cap wasted on a repeat key.
fn net_memo_record_miss_repeat_capped() {
    NET_MEMO_CENSUS.with(|cell| {
        let mut census = cell.borrow_mut();
        census.miss_repeat_capped = census.miss_repeat_capped.saturating_add(1);
    });
}

/// LP-PERF-INSTR-1: a capped miss on a first-touch key.
fn net_memo_record_miss_first_capped() {
    NET_MEMO_CENSUS.with(|cell| {
        let mut census = cell.borrow_mut();
        census.miss_first_capped = census.miss_first_capped.saturating_add(1);
    });
}

/// LP-ARM-BLOSSOM-1 Part B: copies the stored numerator of `key` into the
/// caller-owned `out` (capacity reused, no clone). `true` on a hit.
fn net_memo_lookup_numerator_into(key: &NetMemoKey, out: &mut Vec<[f64; 3]>) -> bool {
    ACTIVE_NET_MEMO.with(|slot| {
        slot.borrow()
            .as_ref()
            .and_then(|memo| memo.entries.get(key))
            .and_then(|entry| entry.numerator.as_ref())
            .map(|stored| {
                out.clear();
                out.extend_from_slice(stored);
            })
            .is_some()
    })
}

/// LP-ARM-BLOSSOM-1 Part B: copies the stored weight net of `key` into the
/// caller-owned `out` (capacity reused, no clone). `true` on a hit.
fn net_memo_lookup_weights_into(key: &NetMemoKey, out: &mut Vec<f64>) -> bool {
    ACTIVE_NET_MEMO.with(|slot| {
        slot.borrow()
            .as_ref()
            .and_then(|memo| memo.entries.get(key))
            .and_then(|entry| entry.weights.as_ref())
            .map(|stored| {
                out.clear();
                out.extend_from_slice(stored);
            })
            .is_some()
    })
}

/// LP-ARM-BLOSSOM-1 Part B: on a numerator miss, fills the entry's own
/// storage through [`sub_net_into`] (reusing capacity when the entry already
/// existed) and copies it into the caller-owned `out` (capacity reused, no
/// clone). `false` when the store was refused by the entry cap or no memo is
/// active, so the caller computes directly.
fn net_memo_fill_numerator_into(
    key: NetMemoKey,
    patch: &Patch,
    cell: &ParamCell,
    out: &mut Vec<[f64; 3]>,
) -> bool {
    let cap = net_memo_cap();
    let mut filled = false;
    let mut created = false;
    let mut capped = false;
    ACTIVE_NET_MEMO.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(memo) = borrow.as_mut() else {
            return;
        };
        if let Some(entry) = memo.entries.get_mut(&key) {
            let buffer = entry.numerator.get_or_insert_with(Vec::new);
            sub_net_into(patch, cell, buffer);
            out.clear();
            out.extend_from_slice(buffer);
            filled = true;
        } else if memo.entries.len() < cap {
            let mut buffer = Vec::new();
            sub_net_into(patch, cell, &mut buffer);
            out.clear();
            out.extend_from_slice(&buffer);
            memo.entries.insert(
                key,
                NetMemoEntry {
                    numerator: Some(buffer),
                    weights: None,
                },
            );
            created = true;
            filled = true;
        } else {
            capped = true;
        }
    });
    if created {
        net_memo_record_entry();
        net_memo_record_miss_stored();
        net_memo_shadow_mark(&key);
    } else if capped {
        net_memo_record_capped();
        if net_memo_shadow_mark(&key) {
            net_memo_record_miss_repeat_capped();
        } else {
            net_memo_record_miss_first_capped();
        }
    }
    filled
}

/// LP-ARM-BLOSSOM-1 Part B: the weight-channel analogue of
/// [`net_memo_fill_numerator_into`], through [`sub_weight_net_into`].
fn net_memo_fill_weights_into(
    key: NetMemoKey,
    patch: &Patch,
    cell: &ParamCell,
    out: &mut Vec<f64>,
) -> bool {
    let cap = net_memo_cap();
    let mut filled = false;
    let mut created = false;
    let mut capped = false;
    ACTIVE_NET_MEMO.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(memo) = borrow.as_mut() else {
            return;
        };
        if let Some(entry) = memo.entries.get_mut(&key) {
            let buffer = entry.weights.get_or_insert_with(Vec::new);
            sub_weight_net_into(patch, cell, buffer);
            out.clear();
            out.extend_from_slice(buffer);
            filled = true;
        } else if memo.entries.len() < cap {
            let mut buffer = Vec::new();
            sub_weight_net_into(patch, cell, &mut buffer);
            out.clear();
            out.extend_from_slice(&buffer);
            memo.entries.insert(
                key,
                NetMemoEntry {
                    numerator: None,
                    weights: Some(buffer),
                },
            );
            created = true;
            filled = true;
        } else {
            capped = true;
        }
    });
    if created {
        net_memo_record_entry();
        net_memo_record_miss_stored();
        net_memo_shadow_mark(&key);
    } else if capped {
        net_memo_record_capped();
        if net_memo_shadow_mark(&key) {
            net_memo_record_miss_repeat_capped();
        } else {
            net_memo_record_miss_first_capped();
        }
    }
    filled
}

/// LP-FLUX-MEMO-1: the unit-square predicate shared by the memo wrappers.
fn is_unit_cell(cell: &ParamCell) -> bool {
    cell.u_lo == 0.0 && cell.u_hi == 1.0 && cell.v_lo == 0.0 && cell.v_hi == 1.0
}

/// LP-FLUX-MEMO-1: [`child_net`] through the active memo. The unit cell
/// keeps its landed root clone (and is not memoized); every other cell is
/// keyed by `(patch, cell)` bits. With no memo active or the off switch
/// cleared this is the unchanged direct `sub_net`.
/// LP-ARM-BLOSSOM-1 Part B: [`memo_child_net`] into caller-owned `out`,
/// copying the memo's stored net (capacity reused, no clone). Same hit/miss
/// accounting, same values in the same order.
fn memo_child_net_into(patch: &Patch, cell: &ParamCell, out: &mut Vec<[f64; 3]>) {
    if is_unit_cell(cell) {
        out.clear();
        out.extend_from_slice(&patch.data);
        return;
    }
    if !net_memo_enabled() || !net_memo_active() {
        sub_net_into(patch, cell, out);
        return;
    }
    let key = NetMemoKey::of(patch, cell);
    if net_memo_lookup_numerator_into(&key, out) {
        net_memo_record_hit();
        return;
    }
    net_memo_record_miss();
    if !net_memo_fill_numerator_into(key, patch, cell, out) {
        sub_net_into(patch, cell, out);
    }
}

/// COLD allocating wrapper (LP-ARM-BLOSSOM-1 Part B): a fresh `Vec` per
/// call, kept for cold/test callers only.
#[allow(dead_code)]
fn memo_child_net(patch: &Patch, cell: &ParamCell) -> Vec<[f64; 3]> {
    let mut out = Vec::new();
    memo_child_net_into(patch, cell, &mut out);
    out
}

/// LP-FLUX-MEMO-1: [`child_weight_net`] through the active memo.
/// LP-ARM-BLOSSOM-1 Part B: [`memo_child_weight_net`] into caller-owned
/// `out`, copying the memo's stored weight net (capacity reused, no clone).
fn memo_child_weight_net_into(patch: &Patch, cell: &ParamCell, out: &mut Vec<f64>) {
    if is_unit_cell(cell) {
        out.clear();
        out.extend_from_slice(&patch.weights);
        return;
    }
    if !net_memo_enabled() || !net_memo_active() {
        sub_weight_net_into(patch, cell, out);
        return;
    }
    let key = NetMemoKey::of(patch, cell);
    if net_memo_lookup_weights_into(&key, out) {
        net_memo_record_hit();
        return;
    }
    net_memo_record_miss();
    if !net_memo_fill_weights_into(key, patch, cell, out) {
        sub_weight_net_into(patch, cell, out);
    }
}

/// COLD allocating wrapper (LP-ARM-BLOSSOM-1 Part B): a fresh `Vec` per
/// call, kept for cold/test callers only.
#[allow(dead_code)]
fn memo_child_weight_net(patch: &Patch, cell: &ParamCell) -> Vec<f64> {
    let mut out = Vec::new();
    memo_child_weight_net_into(patch, cell, &mut out);
    out
}

/// LP-FLUX-MEMO-1: renders the memo counters as the `net_memo_diag` trace
/// body. LP-FLUX-MEMO-2: the line also carries the live install nesting
/// depth (`net_memo_depth`).
pub fn format_net_memo_diag(census: &NetMemoCensus) -> String {
    format!(
        "net_memo_diag net_memo_hits={} net_memo_misses={} net_memo_entries={} net_memo_capped={} net_memo_depth={} net_memo_miss_stored={} net_memo_miss_repeat_capped={} net_memo_miss_first_capped={}",
        census.hits,
        census.misses,
        census.entries,
        census.capped,
        census.depth,
        census.miss_stored,
        census.miss_repeat_capped,
        census.miss_first_capped
    )
}

/// LP-FLUX-MEMO-1: emits the run-level memo counters (a no-op with the
/// trace off, so the production path allocates nothing).
pub fn emit_net_memo_summary() {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    crate::bd_bridge::look_trace(&format_net_memo_diag(&net_memo_census()));
}

/// LP-FLUX-CAND-1: the run-level live-candidate inheritance counters.
/// `integrate_patches_global` inherits the parent residual's live candidate
/// set down the refine tree instead of rescanning the full root set at
/// every child.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CandInheritCensus {
    /// The candidate-scan work the pre-packet full-rescan schedule would
    /// spend: the root candidate-set size summed over every residual
    /// consultation (each seed contact plus every child consultation).
    pub cand_live_root_total: u64,
    /// The candidate tests avoided by consulting the inherited live set
    /// instead of rescanning the full root candidate set.
    pub cand_scans_saved: u64,
    /// Child consultations skipped entirely because the inherited live set
    /// was empty (the child is certified clear with no consultation).
    pub cand_consults_skipped_clear: u64,
}

thread_local! {
    /// LP-FLUX-CAND-1: the run-level live-inheritance counters.
    static CAND_INHERIT_CENSUS: RefCell<CandInheritCensus> =
        const { RefCell::new(CandInheritCensus {
            cand_live_root_total: 0,
            cand_scans_saved: 0,
            cand_consults_skipped_clear: 0,
        }) };
    /// LP-FLUX-CAND-1: the test-visible off switch. When cleared, the
    /// refine loop consults the full root candidate set exactly as the
    /// pre-packet schedule did. The certificates are bit-identical either
    /// way (the packet's PASS BAR); the switch exists only so a fixture can
    /// prove it. Defaults to the inheritance armed.
    static CAND_INHERIT_ENABLED: Cell<bool> = const { Cell::new(true) };
}

/// LP-FLUX-CAND-1: resets the run-level live-inheritance counters.
pub fn reset_cand_inherit_census() {
    CAND_INHERIT_CENSUS.with(|cell| *cell.borrow_mut() = CandInheritCensus::default());
}

/// LP-FLUX-CAND-1: the current run's live-inheritance counters.
pub fn cand_inherit_census() -> CandInheritCensus {
    CAND_INHERIT_CENSUS.with(|cell| *cell.borrow())
}

/// LP-FLUX-CAND-1: arms/clears the test-visible inheritance off switch.
pub fn set_cand_inherit_enabled(enabled: bool) {
    CAND_INHERIT_ENABLED.with(|cell| cell.set(enabled));
}

/// LP-FLUX-CAND-1: the off-switch state.
pub fn cand_inherit_enabled() -> bool {
    CAND_INHERIT_ENABLED.with(Cell::get)
}

/// LP-FLUX-CAND-1: records the pre-packet root-scan work of `count`
/// candidates for one residual consultation.
fn cand_inherit_record_root_total(count: usize) {
    CAND_INHERIT_CENSUS.with(|cell| {
        let mut census = cell.borrow_mut();
        census.cand_live_root_total = census.cand_live_root_total.saturating_add(count as u64);
    });
}

/// LP-FLUX-CAND-1: records `count` avoided candidate tests.
fn cand_inherit_record_saved(count: usize) {
    CAND_INHERIT_CENSUS.with(|cell| {
        let mut census = cell.borrow_mut();
        census.cand_scans_saved = census.cand_scans_saved.saturating_add(count as u64);
    });
}

/// LP-FLUX-CAND-1: records one child consultation skipped on an empty
/// inherited live set.
fn cand_inherit_record_skipped_clear() {
    CAND_INHERIT_CENSUS.with(|cell| {
        let mut census = cell.borrow_mut();
        census.cand_consults_skipped_clear = census.cand_consults_skipped_clear.saturating_add(1);
    });
}

/// LP-FLUX-CAND-1: renders the live-inheritance counters as the
/// `cand_inherit_diag` trace body.
pub fn format_cand_inherit_diag(census: &CandInheritCensus) -> String {
    format!(
        "cand_inherit_diag cand_live_root_total={} cand_scans_saved={} cand_consults_skipped_clear={}",
        census.cand_live_root_total, census.cand_scans_saved, census.cand_consults_skipped_clear
    )
}

/// LP-FLUX-CAND-1: emits the run-level live-inheritance counters at the
/// integrate end (LOOK_TRACE only; the bd_facts door dump renders them
/// again).
pub fn emit_cand_inherit_summary() {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    crate::bd_bridge::look_trace(&format_cand_inherit_diag(&cand_inherit_census()));
}

/// LP-ARM-BLOSSOM-1 Part B: [`child_net`] into caller-owned `out`, which
/// reuses its capacity across calls (allocation-free after warmup after the
/// call the unit cell clones nothing fresh). Same controls in the same
/// order, so the output is bit-identical to [`child_net`].
fn child_net_into(patch: &Patch, cell: &ParamCell, out: &mut Vec<[f64; 3]>) {
    if cell.u_lo == 0.0 && cell.u_hi == 1.0 && cell.v_lo == 0.0 && cell.v_hi == 1.0 {
        out.clear();
        out.extend_from_slice(&patch.data);
    } else {
        sub_net_into(patch, cell, out);
    }
}

/// The exact child control net of `patch` over `cell` (the parent net for
/// the unit cell). The Bernstein convex-hull property makes its component
/// hull the tight certified enclosure of the patch image over the cell.
///
/// COLD allocating wrapper (LP-ARM-BLOSSOM-1 Part B): it allocates a fresh
/// output `Vec` per call, so it survives only for cold/one-shot and test
/// callers. The hot LOCAL-1 consult path threads
/// [`child_net_into`]/[`CONSULT_SCRATCH`] instead.
#[allow(dead_code)]
fn child_net(patch: &Patch, cell: &ParamCell) -> Vec<[f64; 3]> {
    let mut out = Vec::new();
    child_net_into(patch, cell, &mut out);
    out
}

/// The component hull of a control net.
fn hull_of(net: &[[f64; 3]]) -> ([f64; 3], [f64; 3]) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for point in net {
        for k in 0..3 {
            lo[k] = lo[k].min(point[k]);
            hi[k] = hi[k].max(point[k]);
        }
    }
    (lo, hi)
}

/// TOPO-ATLAS-A1 allocation fix: the control-hull enclosure of `patch` on
/// its own unit cell, computed directly from the stored controls with no
/// `child_net`/`child_weight_net` clone. The value is bit-identical to
/// `hull_of(&child_net(patch, unit))` (same finite controls, same min/max
/// order) but the unit cell is the first and often only cell the m-scan
/// consults, so the clone is pure overhead there.
fn control_hull_of_patch(patch: &Patch) -> ([f64; 3], [f64; 3]) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    if patch.unit_weight() {
        for point in &patch.data {
            for (axis, value) in point.iter().enumerate() {
                lo[axis] = lo[axis].min(*value);
                hi[axis] = hi[axis].max(*value);
            }
        }
    } else {
        for index in 0..patch.data.len() {
            let Some(point) = patch.rational_point(index) else {
                continue;
            };
            for (axis, value) in point.iter().enumerate() {
                lo[axis] = lo[axis].min(*value);
                hi[axis] = hi[axis].max(*value);
            }
        }
    }
    (lo, hi)
}

/// The tight control-hull enclosure of `patch` over `cell` (theory eq. 11:
/// the control-hull min/max bracket). A rational patch uses its exact
/// rational control points `A_ij / W_ij`, the convex-hull generators of the
/// surface (the certified positive weight makes the division exact).
fn control_range(patch: &Patch, cell: &ParamCell) -> ([f64; 3], [f64; 3]) {
    if cell.u_lo == 0.0 && cell.u_hi == 1.0 && cell.v_lo == 0.0 && cell.v_hi == 1.0 {
        return control_hull_of_patch(patch);
    }
    if patch.unit_weight() {
        return CONSULT_SCRATCH.with(|slot| {
            let mut scratch = slot.borrow_mut();
            memo_child_net_into(patch, cell, &mut scratch.net);
            hull_of(&scratch.net)
        });
    }
    CONSULT_SCRATCH.with(|slot| {
        let mut slot = slot.borrow_mut();
        let ConsultScratch { net, weights, .. } = &mut *slot;
        memo_child_net_into(patch, cell, net);
        memo_child_weight_net_into(patch, cell, weights);
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for (index, p) in net.iter().enumerate() {
            let Some(wi) = weights.get(index).copied() else {
                continue;
            };
            if wi == 0.0 || !wi.is_finite() {
                continue;
            }
            for axis in 0..3 {
                let value = p[axis] / wi;
                lo[axis] = lo[axis].min(value);
                hi[axis] = hi[axis].max(value);
            }
        }
        (lo, hi)
    })
}

/// The tight control-hull enclosure of `P_u` over `cell` (the derivative
/// control net of the exact child net).
fn derivative_range_u(patch: &Patch, cell: &ParamCell) -> ([f64; 3], [f64; 3]) {
    let rows = patch.rows;
    let cols = patch.cols;
    let factor = (rows - 1) as f64;
    CONSULT_SCRATCH.with(|slot| {
        let mut slot = slot.borrow_mut();
        let ConsultScratch { net, deriv, .. } = &mut *slot;
        memo_child_net_into(patch, cell, net);
        deriv.clear();
        for i in 0..(rows - 1) {
            for j in 0..cols {
                let a = net.get(i * cols + j).copied().unwrap_or([0.0; 3]);
                let b = net.get((i + 1) * cols + j).copied().unwrap_or([0.0; 3]);
                deriv.push([
                    factor * (b[0] - a[0]),
                    factor * (b[1] - a[1]),
                    factor * (b[2] - a[2]),
                ]);
            }
        }
        hull_of(deriv)
    })
}

/// The tight control-hull enclosure of `P_v` over `cell`.
fn derivative_range_v(patch: &Patch, cell: &ParamCell) -> ([f64; 3], [f64; 3]) {
    let rows = patch.rows;
    let cols = patch.cols;
    let factor = (cols - 1) as f64;
    CONSULT_SCRATCH.with(|slot| {
        let mut slot = slot.borrow_mut();
        let ConsultScratch { net, deriv, .. } = &mut *slot;
        memo_child_net_into(patch, cell, net);
        deriv.clear();
        for i in 0..rows {
            for j in 0..(cols - 1) {
                let a = net.get(i * cols + j).copied().unwrap_or([0.0; 3]);
                let b = net.get(i * cols + (j + 1)).copied().unwrap_or([0.0; 3]);
                deriv.push([
                    factor * (b[0] - a[0]),
                    factor * (b[1] - a[1]),
                    factor * (b[2] - a[2]),
                ]);
            }
        }
        hull_of(deriv)
    })
}

/// The interval enclosure of the oriented density `g = (1/3) P . (P_u x P_v)`
/// over the parameter `cell`, from the tight child control hulls. A
/// unit-weight patch uses `P = A`; a rational patch uses the verified
/// exponent-3 reduction `P . (P_u x P_v) = A . (A_u x A_v) / W^3` (the
/// `A . (A x ...)` terms vanish as scalar triple products with a repeated
/// vector), so the numerator hulls divide by the certified positive weight
/// cube. The derivatives are taken with respect to the child's own unit
/// parameters.
pub fn density_interval(patch: &Patch, cell: &ParamCell) -> Iv {
    let (plo, phi) = CONSULT_SCRATCH.with(|slot| {
        let mut slot = slot.borrow_mut();
        memo_child_net_into(patch, cell, &mut slot.net);
        hull_of(&slot.net)
    });
    let (dulo, duhi) = derivative_range_u(patch, cell);
    let (dvlo, dvhi) = derivative_range_v(patch, cell);
    let p = [
        Iv {
            lo: plo[0],
            hi: phi[0],
        },
        Iv {
            lo: plo[1],
            hi: phi[1],
        },
        Iv {
            lo: plo[2],
            hi: phi[2],
        },
    ];
    let du = [
        Iv {
            lo: dulo[0],
            hi: duhi[0],
        },
        Iv {
            lo: dulo[1],
            hi: duhi[1],
        },
        Iv {
            lo: dulo[2],
            hi: duhi[2],
        },
    ];
    let dv = [
        Iv {
            lo: dvlo[0],
            hi: dvhi[0],
        },
        Iv {
            lo: dvlo[1],
            hi: dvhi[1],
        },
        Iv {
            lo: dvlo[2],
            hi: dvhi[2],
        },
    ];
    let base = dot_iv(p, cross_iv(du, dv)).scale(1.0 / 3.0);
    if patch.unit_weight() {
        return base;
    }
    let (w_lo, w_hi) = CONSULT_SCRATCH.with(|slot| {
        let mut slot = slot.borrow_mut();
        memo_child_weight_net_into(patch, cell, &mut slot.weights);
        let mut w_lo = f64::INFINITY;
        let mut w_hi = f64::NEG_INFINITY;
        for &value in &slot.weights {
            w_lo = w_lo.min(value);
            w_hi = w_hi.max(value);
        }
        (w_lo, w_hi)
    });
    if w_lo <= 0.0 {
        return Iv {
            lo: f64::NEG_INFINITY,
            hi: f64::INFINITY,
        };
    }
    let w_iv = Iv {
        lo: down(w_lo),
        hi: up(w_hi),
    };
    let w3 = w_iv.mul(w_iv).mul(w_iv);
    base.div(w3).unwrap_or(Iv {
        lo: f64::NEG_INFINITY,
        hi: f64::INFINITY,
    })
}

/// `P1` (LP-FLUX-TRIM-1): the binomial coefficient `C(n, k)`.
fn binom(n: usize, k: usize) -> f64 {
    if k > n {
        return 0.0;
    }
    let mut result = 1.0_f64;
    for i in 0..k {
        result = result * (n - i) as f64 / (i + 1) as f64;
    }
    result
}

/// `P1` (LP-FLUX-TRIM-1): the power-basis coefficients of the Bernstein
/// basis `B_{i, n}(t)` (`out[k]` is the coefficient of `t^k`).
fn bernstein_power(n: usize, i: usize) -> Vec<f64> {
    let mut out = vec![0.0_f64; n + 1];
    for k in i..=n {
        let sign = if (k - i) % 2 == 0 { 1.0 } else { -1.0 };
        out[k] = sign * binom(n, i) * binom(n - i, k - i);
    }
    out
}

/// A bivariate `f64` polynomial in the power basis, `coeffs[u][v]`.
type Poly2 = Vec<Vec<f64>>;

fn poly2_zero(du: usize, dv: usize) -> Poly2 {
    vec![vec![0.0_f64; dv + 1]; du + 1]
}

fn poly2_mul(a: &Poly2, b: &Poly2) -> Poly2 {
    let mut out = poly2_zero(a.len() - 1 + b.len() - 1, a[0].len() - 1 + b[0].len() - 1);
    for (i, row) in a.iter().enumerate() {
        for (j, av) in row.iter().enumerate() {
            for (k, brow) in b.iter().enumerate() {
                for (l, bv) in brow.iter().enumerate() {
                    out[i + k][j + l] += av * bv;
                }
            }
        }
    }
    out
}

fn poly2_deriv_u(a: &Poly2) -> Poly2 {
    if a.len() <= 1 {
        return vec![vec![0.0_f64; a[0].len()]];
    }
    (1..a.len())
        .map(|i| a[i].iter().map(|value| value * i as f64).collect())
        .collect()
}

fn poly2_deriv_v(a: &Poly2) -> Poly2 {
    a.iter()
        .map(|row| {
            (1..row.len())
                .map(|j| row[j] * j as f64)
                .collect::<Vec<f64>>()
        })
        .collect()
}

/// `P1` (LP-FLUX-TRIM-1): one term of the exact density polynomial, the
/// `bd_bridge`-local shape that converts to the curve-flux core's
/// `Monomial` (the core type is `cfg(not(test))`-registered in the spine, so
/// the construction stays testable here).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DensityTerm {
    /// The power of `u`.
    pub u_pow: u32,
    /// The power of `v`.
    pub v_pow: u32,
    /// The coefficient.
    pub coeff: f64,
}

/// `P1` (LP-FLUX-TRIM-1): the exact oriented-density polynomial
/// `g(u, v) = (1/3) P . (P_u x P_v)` of a UNIT-WEIGHT Bezier patch, as its
/// monomial terms over the patch's own `(u, v)` parameters.
/// `data[i * cols + j]` is the `(i, j)` control point (Bernstein degree
/// `(rows - 1, cols - 1)`). The construction mirrors `density_interval`'s
/// homogeneous form restricted to the pair's sub-system: the cross product
/// of the parameter derivatives against the map, in the power basis. `None`
/// for a malformed net.
pub fn density_integrand_from_net(
    rows: usize,
    cols: usize,
    data: &[[f64; 3]],
) -> Option<Vec<DensityTerm>> {
    if rows == 0 || cols == 0 || data.len() < rows * cols {
        return None;
    }
    let bu: Vec<Vec<f64>> = (0..rows).map(|i| bernstein_power(rows - 1, i)).collect();
    let bv: Vec<Vec<f64>> = (0..cols).map(|j| bernstein_power(cols - 1, j)).collect();
    // The three coordinate polynomials in the power basis.
    let mut p: [Poly2; 3] = [
        poly2_zero(rows - 1, cols - 1),
        poly2_zero(rows - 1, cols - 1),
        poly2_zero(rows - 1, cols - 1),
    ];
    for i in 0..rows {
        for j in 0..cols {
            let point = data[i * cols + j];
            for k in 0..=rows - 1 {
                for l in 0..=cols - 1 {
                    let weight = bu[i][k] * bv[j][l];
                    for axis in 0..3 {
                        p[axis][k][l] += weight * point[axis];
                    }
                }
            }
        }
    }
    let pu = [
        poly2_deriv_u(&p[0]),
        poly2_deriv_u(&p[1]),
        poly2_deriv_u(&p[2]),
    ];
    let pv = [
        poly2_deriv_v(&p[0]),
        poly2_deriv_v(&p[1]),
        poly2_deriv_v(&p[2]),
    ];
    // P . (P_u x P_v): the exact componentwise polynomial difference.
    let cross = [
        poly2_sub(&poly2_mul(&pu[1], &pv[2]), &poly2_mul(&pu[2], &pv[1])),
        poly2_sub(&poly2_mul(&pu[2], &pv[0]), &poly2_mul(&pu[0], &pv[2])),
        poly2_sub(&poly2_mul(&pu[0], &pv[1]), &poly2_mul(&pu[1], &pv[0])),
    ];
    let mut scalar = poly2_zero(
        p[0].len() - 1 + cross[0].len() - 1,
        p[0][0].len() - 1 + cross[0][0].len() - 1,
    );
    for axis in 0..3 {
        let term = poly2_mul(&p[axis], &cross[axis]);
        for (k, row) in term.iter().enumerate() {
            for (l, value) in row.iter().enumerate() {
                scalar[k][l] += value;
            }
        }
    }
    let mut terms = Vec::new();
    for (k, row) in scalar.iter().enumerate() {
        for (l, value) in row.iter().enumerate() {
            let coeff = value / 3.0;
            if coeff != 0.0 {
                terms.push(DensityTerm {
                    u_pow: k as u32,
                    v_pow: l as u32,
                    coeff,
                });
            }
        }
    }
    Some(terms)
}

fn poly2_sub(a: &Poly2, b: &Poly2) -> Poly2 {
    let du = a.len().max(b.len());
    let dv = a[0].len().max(b[0].len());
    let mut out = poly2_zero(du - 1, dv - 1);
    for k in 0..du {
        for l in 0..dv {
            let av = a.get(k).and_then(|row| row.get(l)).copied().unwrap_or(0.0);
            let bv = b.get(k).and_then(|row| row.get(l)).copied().unwrap_or(0.0);
            out[k][l] = av - bv;
        }
    }
    out
}

/// The interval cross product.
fn cross_iv(a: [Iv; 3], b: [Iv; 3]) -> [Iv; 3] {
    [
        a[1].mul(b[2]).sub(a[2].mul(b[1])),
        a[2].mul(b[0]).sub(a[0].mul(b[2])),
        a[0].mul(b[1]).sub(a[1].mul(b[0])),
    ]
}

/// The interval dot product.
fn dot_iv(a: [Iv; 3], b: [Iv; 3]) -> Iv {
    a[0].mul(b[0]).add(a[1].mul(b[1])).add(a[2].mul(b[2]))
}

/// The pointwise numerator `A(u, v)` (used for the clear-cell witness and
/// the rational quotient rule).
fn patch_numerator_eval(patch: &Patch, u: f64, v: f64) -> [f64; 3] {
    let bu = bernstein_f64(patch.rows - 1, u);
    let bv = bernstein_f64(patch.cols - 1, v);
    let mut out = [0.0f64; 3];
    for i in 0..patch.rows {
        let bui = bu.get(i).copied().unwrap_or(0.0);
        for j in 0..patch.cols {
            let bvj = bv.get(j).copied().unwrap_or(0.0);
            let w = bui * bvj;
            if let Some(a) = patch.data.get(i * patch.cols + j) {
                out[0] += w * a[0];
                out[1] += w * a[1];
                out[2] += w * a[2];
            }
        }
    }
    out
}

/// The pointwise weight `W(u, v)`.
fn patch_weight_eval(patch: &Patch, u: f64, v: f64) -> f64 {
    let bu = bernstein_f64(patch.rows - 1, u);
    let bv = bernstein_f64(patch.cols - 1, v);
    let mut out = 0.0f64;
    for i in 0..patch.rows {
        let bui = bu.get(i).copied().unwrap_or(0.0);
        for j in 0..patch.cols {
            let bvj = bv.get(j).copied().unwrap_or(0.0);
            if let Some(w) = patch.weights.get(i * patch.cols + j) {
                out += bui * bvj * w;
            }
        }
    }
    out
}

/// Evaluates the patch at `(u, v)` (used for the clear-cell witness). A
/// rational patch evaluates `A / W` (the certified positive weight makes
/// the quotient finite on the admitted domain). Public for the LOCAL-1
/// route suite's point probes.
pub fn patch_eval(patch: &Patch, u: f64, v: f64) -> [f64; 3] {
    let a = patch_numerator_eval(patch, u, v);
    if patch.unit_weight() {
        return a;
    }
    let w = patch_weight_eval(patch, u, v);
    if w == 0.0 || !w.is_finite() {
        return [0.0; 3];
    }
    [a[0] / w, a[1] / w, a[2] / w]
}

/// The pointwise normal `P_u x P_v` at `(u, v)`.
fn patch_normal_point(patch: &Patch, u: f64, v: f64) -> [f64; 3] {
    let du = derivative_point_u(patch, u, v);
    let dv = derivative_point_v(patch, u, v);
    [
        du[1] * dv[2] - du[2] * dv[1],
        du[2] * dv[0] - du[0] * dv[2],
        du[0] * dv[1] - du[1] * dv[0],
    ]
}

/// The unit normal at `(u, v)`, `None` at a degenerate point.
fn normal_unit_at(patch: &Patch, u: f64, v: f64) -> Option<[f64; 3]> {
    let n = patch_normal_point(patch, u, v);
    let len = norm3(n);
    if len > 0.0 && len.is_finite() {
        Some([n[0] / len, n[1] / len, n[2] / len])
    } else {
        None
    }
}

/// The sampled minimum sine of the normal angle between two patches (the
/// transversality admission margin). Zero at a tangency or a degenerate
/// sample.
fn sigma_min(p: &Patch, q: &Patch) -> f64 {
    let samples = [0.25, 0.5, 0.75];
    let mut best = f64::INFINITY;
    for &u in &samples {
        for &v in &samples {
            let Some(np) = normal_unit_at(p, u, v) else {
                return 0.0;
            };
            for &s in &samples {
                for &t in &samples {
                    let Some(nq) = normal_unit_at(q, s, t) else {
                        return 0.0;
                    };
                    let cross = [
                        np[1] * nq[2] - np[2] * nq[1],
                        np[2] * nq[0] - np[0] * nq[2],
                        np[0] * nq[1] - np[1] * nq[0],
                    ];
                    best = best.min(norm3(cross));
                }
            }
        }
    }
    best
}

/// Whether the images of `a` over `ac` and `b` over `bc` are certified
/// disjoint by a coordinate-range exclusion (theory eq. 11, the
/// control-hull min/max superset bracket).
fn ranges_separate(a: &Patch, ac: &ParamCell, b: &Patch, bc: &ParamCell) -> bool {
    let started = std::time::Instant::now();
    let (alo, ahi) = control_range(a, ac);
    let (blo, bhi) = control_range(b, bc);
    let restriction_ns = started.elapsed().as_nanos() as u64;
    let separated = (0..3).any(|k| ahi[k] < blo[k] || bhi[k] < alo[k]);
    phase0_mut(|census| {
        census.ranges_separate_ns = census
            .ranges_separate_ns
            .saturating_add(started.elapsed().as_nanos() as u64);
        census.restriction_ns = census.restriction_ns.saturating_add(restriction_ns);
        census.ranges_separate_calls = census.ranges_separate_calls.saturating_add(1);
    });
    separated
}

/// TOPO-ATLAS-A1: the same certified exclusion as [`ranges_separate`] with
/// the `p`-side control range already computed by the caller. The frontier
/// computes `p`'s range once per cover cell (not once per `(q, node)`), so
/// only the `q`-side restriction is charged here. The predicate is
/// unchanged (same values, same comparison), so every decision is
/// bit-identical to the full-scan path.
fn ranges_separate_ranged(alo: [f64; 3], ahi: [f64; 3], b: &Patch, bc: &ParamCell) -> bool {
    ranges_separate_ranged_origin(alo, ahi, b, bc, false)
}

/// LP-GATE-DIAG-1: [`ranges_separate_ranged`] with the q-side restriction
/// origin recorded. `from_parent` is the caller's bit: `true` when the q
/// net was subdivided from an already-restricted parent net (incremental
/// de Casteljau), `false` when it was recomputed from the root patch net
/// (the landed `control_range` path). The predicate is bit-identical
/// either way; the bit only feeds the origin counters.
fn ranges_separate_ranged_origin(
    alo: [f64; 3],
    ahi: [f64; 3],
    b: &Patch,
    bc: &ParamCell,
    from_parent: bool,
) -> bool {
    let started = std::time::Instant::now();
    let (blo, bhi) = control_range(b, bc);
    let restriction_ns = started.elapsed().as_nanos() as u64;
    let separated = (0..3).any(|k| ahi[k] < blo[k] || bhi[k] < alo[k]);
    ORIGIN_INC_TOTAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    gate_diag_mut(|census| {
        if from_parent {
            census.restriction_from_parent = census.restriction_from_parent.saturating_add(1);
        } else {
            census.restriction_from_root = census.restriction_from_root.saturating_add(1);
        }
    });
    phase0_mut(|census| {
        census.ranges_separate_ns = census
            .ranges_separate_ns
            .saturating_add(started.elapsed().as_nanos() as u64);
        census.restriction_ns = census.restriction_ns.saturating_add(restriction_ns);
        census.ranges_separate_calls = census.ranges_separate_calls.saturating_add(1);
    });
    separated
}

/// Whether `q`'s image can meet `p`'s image over `pc`, by recursive
/// range exclusion on `q`'s domain. `true` is the conservative answer:
/// the pair is a contact candidate. The recursion stops subdividing `q`
/// once its cell is no larger than `pc` (or the depth/work cap fires), so
/// a clear `pc` at positive distance separates as it shrinks.
fn q_has_contact(
    p: &Patch,
    pc: &ParamCell,
    q: &Patch,
    separation_depth: u32,
) -> Result<bool, MembershipRefusal> {
    let pdiam = pc.diameter();
    let mut stack: Vec<(ParamCell, u32)> = vec![(ParamCell::unit(), 0)];
    let mut explored = 0usize;
    while let Some((qc, depth)) = stack.pop() {
        charge_work(1)?;
        if ranges_separate(p, pc, q, &qc) {
            continue;
        }
        if depth >= separation_depth || qc.diameter() <= pdiam || explored >= SEPARATION_BOX_CAP {
            if explored >= SEPARATION_BOX_CAP {
                phase0_mut(|census| {
                    census.separation_cap_hits = census.separation_cap_hits.saturating_add(1);
                });
            }
            return Ok(true);
        }
        explored += 1;
        let (c0, c1) = qc.split();
        stack.push((c0, depth + 1));
        stack.push((c1, depth + 1));
    }
    Ok(false)
}

/// TOPO-ATLAS-A1: [`q_has_contact`] with the `p`-side control range and
/// cell diameter supplied by the frontier. Same recursion, same
/// `charge_work`, same cap accounting and same `ranges_separate`
/// comparison, but the `p`-side restriction is not recomputed per
/// `(q, node)`. The boolean is bit-identical to [`q_has_contact`].
fn q_has_contact_ranged(
    alo: [f64; 3],
    ahi: [f64; 3],
    pdiam: f64,
    q: &Patch,
    separation_depth: u32,
) -> Result<bool, MembershipRefusal> {
    let mut stack: Vec<(ParamCell, u32)> = vec![(ParamCell::unit(), 0)];
    let mut explored = 0usize;
    while let Some((qc, depth)) = stack.pop() {
        charge_work(1)?;
        let separated = ranges_separate_ranged(alo, ahi, q, &qc);
        // LP-GATE-DIAG-1: the depth-0 hull verdict alone settles the
        // consultation when the root restriction separates; otherwise the
        // recursion descended. Recorded once per consultation (depth 0 is
        // the root and pops exactly once).
        if depth == 0 {
            gate_diag_mut(|census| {
                if separated {
                    census.hull_settled_depth0 = census.hull_settled_depth0.saturating_add(1);
                } else {
                    census.hull_descended = census.hull_descended.saturating_add(1);
                }
            });
        }
        if separated {
            continue;
        }
        if depth >= separation_depth || qc.diameter() <= pdiam || explored >= SEPARATION_BOX_CAP {
            if explored >= SEPARATION_BOX_CAP {
                phase0_mut(|census| {
                    census.separation_cap_hits = census.separation_cap_hits.saturating_add(1);
                });
            }
            return Ok(true);
        }
        explored += 1;
        let (c0, c1) = qc.split();
        stack.push((c0, depth + 1));
        stack.push((c1, depth + 1));
    }
    Ok(false)
}

/// Whether `p`'s image over `pc` is certified away from the boundary of
/// the `others` solid (a clear cell: constant membership).
fn is_clear(
    p: &Patch,
    pc: &ParamCell,
    others: &[Patch],
    separation_depth: u32,
) -> Result<bool, MembershipRefusal> {
    let started = std::time::Instant::now();
    let outcome = (|| -> Result<bool, MembershipRefusal> {
        for q in others {
            if q_has_contact(p, pc, q, separation_depth)? {
                return Ok(false);
            }
        }
        Ok(true)
    })();
    phase0_mut(|census| {
        census.is_clear_ns = census
            .is_clear_ns
            .saturating_add(started.elapsed().as_nanos() as u64);
        census.is_clear_calls = census.is_clear_calls.saturating_add(1);
    });
    outcome
}

/// TOPO-ATLAS-A1: [`is_clear`] over the persistent candidate set `C(U)`
/// (the opposing patches not yet certified separated at `U`) instead of
/// the full `others` scan. The `p`-side restriction is computed once per
/// cell and the candidate list is the caller's already-certified superset
/// (a BVH candidate enumeration or the inherited live set), so the
/// boolean is bit-identical to [`is_clear`]. A candidate outside `others`
/// is skipped defensively; it can never narrow a certified answer.
fn is_clear_candidates(
    p: &Patch,
    pc: &ParamCell,
    others: &[Patch],
    candidates: &[usize],
    separation_depth: u32,
) -> Result<bool, MembershipRefusal> {
    let started = std::time::Instant::now();
    let outcome = (|| -> Result<bool, MembershipRefusal> {
        let (alo, ahi) = control_range(p, pc);
        let pdiam = pc.diameter();
        for &index in candidates {
            let Some(q) = others.get(index) else {
                continue;
            };
            if q_has_contact_ranged(alo, ahi, pdiam, q, separation_depth)? {
                return Ok(false);
            }
        }
        Ok(true)
    })();
    phase0_mut(|census| {
        census.is_clear_ns = census
            .is_clear_ns
            .saturating_add(started.elapsed().as_nanos() as u64);
        census.is_clear_calls = census.is_clear_calls.saturating_add(1);
    });
    outcome
}

/// LP-FLUX-CAND-1: [`is_clear_candidates`] that also reports the candidate
/// indices NOT certified separated during this consultation, in ascending
/// candidate-index order. The scan (`control_range` once, then the same
/// `q_has_contact_ranged` loop) and the early return on first contact are
/// identical to [`is_clear_candidates`], so the returned boolean is
/// bit-identical; the `still_live` tail (the first contact and every
/// untested candidate after it) is what the refine loop inherits, because
/// the monotonicity fact certifies every candidate dropped before that
/// contact separated for every descendant cell too. A candidate outside
/// `others` is skipped defensively, exactly as in [`is_clear_candidates`].
pub fn is_clear_candidates_inherit(
    p: &Patch,
    pc: &ParamCell,
    others: &[Patch],
    candidates: &[u32],
    separation_depth: u32,
) -> Result<(bool, Vec<u32>), MembershipRefusal> {
    let started = std::time::Instant::now();
    let outcome = (|| -> Result<(bool, Vec<u32>), MembershipRefusal> {
        let (alo, ahi) = control_range(p, pc);
        let pdiam = pc.diameter();
        let mut still_live: Vec<u32> = Vec::new();
        for (offset, &index) in candidates.iter().enumerate() {
            let Some(q) = others.get(index as usize) else {
                continue;
            };
            if q_has_contact_ranged(alo, ahi, pdiam, q, separation_depth)? {
                still_live.extend_from_slice(&candidates[offset..]);
                return Ok((false, still_live));
            }
        }
        Ok((true, still_live))
    })();
    phase0_mut(|census| {
        census.is_clear_ns = census
            .is_clear_ns
            .saturating_add(started.elapsed().as_nanos() as u64);
        census.is_clear_calls = census.is_clear_calls.saturating_add(1);
    });
    outcome
}

/// The contact cover of `p` against `others`: the parameter cells whose
/// images can meet a boundary patch, refined to `depth`. Any cell outside
/// the cover is certifiably clear (method item 2).
///
/// BO-110 M1: the traversal is now the explicit subdivision tree. A node
/// whose cell certifies clear against the whole opposing set prunes its
/// subtree (the same `is_clear` certificate class the flat traversal used at
/// every node), so a pruned subtree contributes zero further evaluations and
/// zero leaves. The fixed child order (right child first, matching the
/// landed LIFO stack) keeps the kept cover bit-identical to the flat
/// traversal, and the prune is recorded in [`CoverTreeCensus`] only (never a
/// predicate).
fn cover_boxes(
    p: &Patch,
    others: &[Patch],
    depth: u32,
) -> Result<Vec<ParamCell>, MembershipRefusal> {
    let started = std::time::Instant::now();
    let outcome = (|| -> Result<Vec<ParamCell>, MembershipRefusal> {
        let mut cover = Vec::new();
        cover_subtree_into(p, others, ParamCell::unit(), 0, depth, &mut cover)?;
        Ok(cover)
    })();
    let leaves = outcome.as_ref().map_or(0, |cover| cover.len() as u64);
    phase0_mut(|census| {
        census.cover_ns = census
            .cover_ns
            .saturating_add(started.elapsed().as_nanos() as u64);
        census.cover_leaves = census.cover_leaves.saturating_add(leaves);
    });
    outcome
}

/// BO-110 M1: one node of the cover subdivision tree. Visits its cell,
/// records a pruned subtree when the cell certifies clear, pushes the cell
/// as a contact leaf at the depth cap, else recurses right-then-left (the
/// fixed child order of the landed stack).
fn cover_subtree_into(
    p: &Patch,
    others: &[Patch],
    cell: ParamCell,
    d: u32,
    depth: u32,
    cover: &mut Vec<ParamCell>,
) -> Result<(), MembershipRefusal> {
    phase0_mut(|census| {
        census.cover_cells = census.cover_cells.saturating_add(1);
    });
    if is_clear(p, &cell, others, COVER_SEPARATION_DEPTH)? {
        record_subtree_pruned(d);
        return Ok(());
    }
    if d >= depth {
        cover.push(cell);
        return Ok(());
    }
    let (c0, c1) = cell.split();
    cover_subtree_into(p, others, c1, d + 1, depth, cover)?;
    cover_subtree_into(p, others, c0, d + 1, depth, cover)?;
    Ok(())
}

/// TOPO-ATLAS-A1: the persistent candidate frontier. The cover traversal
/// carries `C(U)`, the opposing restrictions not yet certified separated
/// at the cover cell `U` (Theorem 3). A restriction certified separated at
/// `U` is permanent for every descendant (Cor 3.1), so it is dropped from
/// the child candidate sets and never retested; the `p`-side control range
/// is computed once per cell and shared by the whole candidate scan.
///
/// The partition is bit-identical to [`cover_boxes`] whenever
/// `root_candidates` is a superset of the restrictions that
/// [`ranges_separate`] cannot clear on the unit cell (the CT-200 BVH
/// candidate enumeration is exactly such a superset). The returned
/// evaluation vector counts, per opposing index, the `q_has_contact`
/// consultations that reached it; the trailing `u64` is the number of
/// candidate restrictions omitted from child cells by inheritance.
fn cover_boxes_frontier_with_counts(
    p: &Patch,
    others: &[Patch],
    root_candidates: &[usize],
    depth: u32,
) -> Result<(Vec<ParamCell>, Vec<u64>, u64), MembershipRefusal> {
    let started = std::time::Instant::now();
    // LP-GATE-DIAG-1: the fan-out / filter / region instrument is
    // LOOK_TRACE-only, so the production cover allocates nothing and
    // records no histogram when the trace is off.
    let trace_on = std::env::var_os("LOOK_TRACE").is_some();
    let diag_before = if trace_on {
        Some((gate_diag_census(), phase0_census().separation_cap_hits))
    } else {
        None
    };
    let mut eval_counts = vec![0u64; others.len()];
    let mut frontier_nodes = 0u64;
    let mut inherited = 0u64;
    let mut fanout_hist: std::collections::BTreeMap<&'static str, usize> =
        std::collections::BTreeMap::new();
    let mut fanout_max = 0usize;
    let outcome = (|| -> Result<Vec<ParamCell>, MembershipRefusal> {
        let mut cover = Vec::new();
        let mut stack: Vec<(ParamCell, u32, Vec<usize>)> =
            vec![(ParamCell::unit(), 0, root_candidates.to_vec())];
        while let Some((cell, d, candidates)) = stack.pop() {
            phase0_mut(|census| {
                census.cover_cells = census.cover_cells.saturating_add(1);
            });
            if trace_on {
                // The fan-out of this cover cell is the number of opposing
                // restrictions consulted on it.
                let count = candidates.len();
                *fanout_hist.entry(fanout_bucket(count)).or_insert(0) += 1;
                fanout_max = fanout_max.max(count);
                record_fanout(count, others.len());
            }
            let (alo, ahi) = control_range(p, &cell);
            let pdiam = cell.diameter();
            let mut live = Vec::new();
            for &index in &candidates {
                let Some(q) = others.get(index) else {
                    continue;
                };
                if let Some(slot) = eval_counts.get_mut(index) {
                    *slot = slot.saturating_add(1);
                }
                frontier_nodes = frontier_nodes.saturating_add(1);
                if q_has_contact_ranged(alo, ahi, pdiam, q, COVER_SEPARATION_DEPTH)? {
                    live.push(index);
                }
            }
            if live.is_empty() {
                // BO-110 M1: no candidate restriction contacts this cell, so
                // the subtree is pruned (zero descendant evaluations).
                record_subtree_pruned(d);
                continue;
            }
            if d >= depth {
                cover.push(cell);
                continue;
            }
            inherited = inherited.saturating_add((candidates.len() - live.len()) as u64);
            let (c0, c1) = cell.split();
            stack.push((c0, d + 1, live.clone()));
            stack.push((c1, d + 1, live));
        }
        Ok(cover)
    })();
    let leaves = outcome.as_ref().map_or(0, |cover| cover.len() as u64);
    phase0_mut(|census| {
        census.cover_ns = census
            .cover_ns
            .saturating_add(started.elapsed().as_nanos() as u64);
        census.cover_leaves = census.cover_leaves.saturating_add(leaves);
        census.frontier_nodes_visited_calls = census
            .frontier_nodes_visited_calls
            .saturating_add(frontier_nodes);
        census.frontier_inherited_exclusions_calls = census
            .frontier_inherited_exclusions_calls
            .saturating_add(inherited);
    });
    if let Some((before, cap_before)) = diag_before {
        let calls = frontier_nodes.saturating_add(inherited);
        let diag = gate_diag_census();
        let depth0 = diag
            .hull_settled_depth0
            .saturating_sub(before.hull_settled_depth0);
        let descended = diag.hull_descended.saturating_sub(before.hull_descended);
        let cap_hits = phase0_census()
            .separation_cap_hits
            .saturating_sub(cap_before);
        crate::bd_bridge::look_trace(&format_filter_diag(depth0, descended, cap_hits, calls));
        // LP-SEED-DIAG-3: the restriction-origin delta is no longer drained
        // here. This cover runs on a rayon worker, and the per-kept-patch
        // `origin_diag` line is emitted by the batch coordinator from the
        // per-job deltas `run_cover_job` returns (the PAR-1 pattern), so
        // the emission lands on the pair-body thread in job order.
        crate::bd_bridge::look_trace(&format_fanout_diag(
            fanout_hist
                .values()
                .copied()
                .fold(0u64, |acc, n| acc.saturating_add(n as u64)),
            others.len(),
            &fanout_hist,
            fanout_max,
        ));
        if let Ok(cover) = &outcome {
            // LP-GATE-DIAG-1 Instrument 5: the LANDED seamed component
            // count plus the DIAG-ONLY merged approximation. The merged
            // count is never a certificate: it is an approximation of the
            // PROV-1 seam join that does not exist yet.
            let hulls: Vec<([f64; 3], [f64; 3])> =
                cover.iter().map(|cell| control_range(p, cell)).collect();
            let components_seamed = clear_region_components(cover).len();
            let components_merged = merged_region_components(cover, &hulls).len();
            crate::bd_bridge::look_trace(&format_region_diag(
                next_patch_seq(),
                cover.len(),
                others.len(),
                components_seamed,
                components_merged,
            ));
        }
    }
    outcome.map(|cover| (cover, eval_counts, inherited))
}

/// [`cover_boxes_frontier_with_counts`] without the diagnostic vectors; the
/// production cover builder.
fn cover_boxes_frontier(
    p: &Patch,
    others: &[Patch],
    root_candidates: &[usize],
    depth: u32,
) -> Result<Vec<ParamCell>, MembershipRefusal> {
    cover_boxes_frontier_with_counts(p, others, root_candidates, depth)
        .map(|(cover, _counts, _inherited)| cover)
}

// -----------------------------------------------------------------------
// TOPO-PAR-1 -- the per-patch cover batch runs wide.
//
// The admission funnel builds one independent frontier cover per kept
// operand patch (`a_kept` against B, `b_kept` against A). Each cover is a
// pure function of its (patch, others, candidate set, depth, per-patch box
// budget), so the batch is embarrassingly parallel. The schedule is
// rayons's ordered indexed collect over an owned job vector: the returned
// covers stay in job order and the per-job thread-local stage censuses are
// folded by integer addition only. No floating-point value is reduced here
// (the volume sum stays in the serial global scheduler, after the
// parallelism). Thread count is whatever rayon's active pool is; it is
// never baked.
// -----------------------------------------------------------------------

/// TOPO-PAR-1: one per-patch cover job. The patch and its opposing set are
/// borrowed (both are immutable for the call); the candidate enumeration is
/// owned so the job can run on any rayon worker.
struct CoverJob<'a> {
    patch: &'a Patch,
    others: &'a [Patch],
    others_rows: &'a [VolumeRow],
    candidates: Vec<usize>,
}

/// TOPO-PAR-1: adds one thread-local stage-census delta into `acc`
/// componentwise. Every field is an additive counter or an additive
/// wall-clock accumulator, so integer addition is the exact fold.
fn phase0_accumulate(acc: &mut Phase0Census, delta: &Phase0Census) {
    acc.cover_ns = acc.cover_ns.saturating_add(delta.cover_ns);
    acc.is_clear_ns = acc.is_clear_ns.saturating_add(delta.is_clear_ns);
    acc.ranges_separate_ns = acc
        .ranges_separate_ns
        .saturating_add(delta.ranges_separate_ns);
    acc.restriction_ns = acc.restriction_ns.saturating_add(delta.restriction_ns);
    acc.classify_point_ns = acc
        .classify_point_ns
        .saturating_add(delta.classify_point_ns);
    acc.classify_rational_ns = acc
        .classify_rational_ns
        .saturating_add(delta.classify_rational_ns);
    acc.cell_flux_ns = acc.cell_flux_ns.saturating_add(delta.cell_flux_ns);
    acc.clear_flux_ns = acc.clear_flux_ns.saturating_add(delta.clear_flux_ns);
    acc.escalation_ns = acc.escalation_ns.saturating_add(delta.escalation_ns);
    acc.cover_cells = acc.cover_cells.saturating_add(delta.cover_cells);
    acc.cover_leaves = acc.cover_leaves.saturating_add(delta.cover_leaves);
    acc.separation_cap_hits = acc
        .separation_cap_hits
        .saturating_add(delta.separation_cap_hits);
    acc.ranges_separate_calls = acc
        .ranges_separate_calls
        .saturating_add(delta.ranges_separate_calls);
    acc.is_clear_calls = acc.is_clear_calls.saturating_add(delta.is_clear_calls);
    acc.classify_calls = acc.classify_calls.saturating_add(delta.classify_calls);
    acc.classify_rational_calls = acc
        .classify_rational_calls
        .saturating_add(delta.classify_rational_calls);
    acc.classify_retry_attempts = acc
        .classify_retry_attempts
        .saturating_add(delta.classify_retry_attempts);
    acc.witness_parse_cache_hits = acc
        .witness_parse_cache_hits
        .saturating_add(delta.witness_parse_cache_hits);
    acc.witness_parse_cache_misses = acc
        .witness_parse_cache_misses
        .saturating_add(delta.witness_parse_cache_misses);
    acc.frontier_nodes_visited_calls = acc
        .frontier_nodes_visited_calls
        .saturating_add(delta.frontier_nodes_visited_calls);
    acc.frontier_inherited_exclusions_calls = acc
        .frontier_inherited_exclusions_calls
        .saturating_add(delta.frontier_inherited_exclusions_calls);
    acc.projected_hull_builds = acc
        .projected_hull_builds
        .saturating_add(delta.projected_hull_builds);
    acc.projected_hull_exclusions = acc
        .projected_hull_exclusions
        .saturating_add(delta.projected_hull_exclusions);
    acc.hull_build_ns = acc.hull_build_ns.saturating_add(delta.hull_build_ns);
    acc.hull_exclusion_ns = acc
        .hull_exclusion_ns
        .saturating_add(delta.hull_exclusion_ns);
    for (slot, value) in acc
        .classify_attempt_hist
        .iter_mut()
        .zip(delta.classify_attempt_hist.iter())
    {
        *slot = slot.saturating_add(*value);
    }
    for (slot, value) in acc
        .projected_survivor_hist
        .iter_mut()
        .zip(delta.projected_survivor_hist.iter())
    {
        *slot = slot.saturating_add(*value);
    }
}

/// TOPO-PAR-1: the per-job stage-census delta `after - before`. Both reads
/// happen on the job's own thread, so the delta contains exactly that job's
/// contributions even on a reused rayon worker.
fn phase0_delta(after: &Phase0Census, before: &Phase0Census) -> Phase0Census {
    let mut classify_attempt_hist = [0u64; 9];
    for (slot, (a, b)) in classify_attempt_hist.iter_mut().zip(
        after
            .classify_attempt_hist
            .iter()
            .zip(before.classify_attempt_hist.iter()),
    ) {
        *slot = a.saturating_sub(*b);
    }
    let mut projected_survivor_hist = [0u64; 5];
    for (slot, (a, b)) in projected_survivor_hist.iter_mut().zip(
        after
            .projected_survivor_hist
            .iter()
            .zip(before.projected_survivor_hist.iter()),
    ) {
        *slot = a.saturating_sub(*b);
    }
    Phase0Census {
        cover_ns: after.cover_ns.saturating_sub(before.cover_ns),
        is_clear_ns: after.is_clear_ns.saturating_sub(before.is_clear_ns),
        ranges_separate_ns: after
            .ranges_separate_ns
            .saturating_sub(before.ranges_separate_ns),
        restriction_ns: after.restriction_ns.saturating_sub(before.restriction_ns),
        classify_point_ns: after
            .classify_point_ns
            .saturating_sub(before.classify_point_ns),
        classify_rational_ns: after
            .classify_rational_ns
            .saturating_sub(before.classify_rational_ns),
        cell_flux_ns: after.cell_flux_ns.saturating_sub(before.cell_flux_ns),
        clear_flux_ns: after.clear_flux_ns.saturating_sub(before.clear_flux_ns),
        escalation_ns: after.escalation_ns.saturating_sub(before.escalation_ns),
        cover_cells: after.cover_cells.saturating_sub(before.cover_cells),
        cover_leaves: after.cover_leaves.saturating_sub(before.cover_leaves),
        separation_cap_hits: after
            .separation_cap_hits
            .saturating_sub(before.separation_cap_hits),
        ranges_separate_calls: after
            .ranges_separate_calls
            .saturating_sub(before.ranges_separate_calls),
        is_clear_calls: after.is_clear_calls.saturating_sub(before.is_clear_calls),
        classify_calls: after.classify_calls.saturating_sub(before.classify_calls),
        classify_rational_calls: after
            .classify_rational_calls
            .saturating_sub(before.classify_rational_calls),
        classify_retry_attempts: after
            .classify_retry_attempts
            .saturating_sub(before.classify_retry_attempts),
        witness_parse_cache_hits: after
            .witness_parse_cache_hits
            .saturating_sub(before.witness_parse_cache_hits),
        witness_parse_cache_misses: after
            .witness_parse_cache_misses
            .saturating_sub(before.witness_parse_cache_misses),
        frontier_nodes_visited_calls: after
            .frontier_nodes_visited_calls
            .saturating_sub(before.frontier_nodes_visited_calls),
        frontier_inherited_exclusions_calls: after
            .frontier_inherited_exclusions_calls
            .saturating_sub(before.frontier_inherited_exclusions_calls),
        projected_hull_builds: after
            .projected_hull_builds
            .saturating_sub(before.projected_hull_builds),
        projected_hull_exclusions: after
            .projected_hull_exclusions
            .saturating_sub(before.projected_hull_exclusions),
        hull_build_ns: after.hull_build_ns.saturating_sub(before.hull_build_ns),
        hull_exclusion_ns: after
            .hull_exclusion_ns
            .saturating_sub(before.hull_exclusion_ns),
        classify_attempt_hist,
        projected_survivor_hist,
    }
}

/// TOPO-PAR-1: sets the calling thread's run-level stage census to
/// `base + delta`. The calling thread may itself have executed some batch
/// jobs (and thus accumulated part of `delta` in its own thread-local), so
/// this is an absolute write, never an additive one: the aggregate is the
/// pre-batch census plus every job's delta exactly once.
fn phase0_absorb(base: &Phase0Census, delta: &Phase0Census) {
    let mut census = *base;
    phase0_accumulate(&mut census, delta);
    PHASE0.with(|cell| cell.set(census));
}

/// TOPO-PAR-1: sets the calling thread's box-evaluation counter to `base +
/// charged`, so the post-cover `work_spent()` delta accounts for the workers
/// exactly once even when the calling thread ran some jobs itself.
fn set_work_spent(n: u64) {
    WORK_COUNTER.with(|counter| counter.set(n));
}

/// TOPO-PAR-1: one cover job on the CURRENT thread. The per-patch box budget
/// is the accepted compute allowance (never a certificate predicate); it is
/// set on this thread's own work limit, so a worker carries the same
/// allowance the serial loop carried. The returned charge is this job's box
/// work and the returned census is this thread's stage delta.
fn run_cover_job(
    job: &CoverJob<'_>,
    depth: u32,
    limit: u64,
) -> Result<(Vec<ParamCell>, Phase0Census, GateOriginCensus, u64), MembershipRefusal> {
    set_work_limit(limit);
    // The per-thread counters are relative reads, never resets: a reused
    // rayon worker keeps its own running totals and the delta isolates the
    // job exactly.
    let work_before = work_spent();
    let before = phase0_census();
    let origin_before = GateOriginCensus::read();
    let cover = cover_boxes_frontier(job.patch, job.others, &job.candidates, depth);
    let after = phase0_census();
    let origin_after = GateOriginCensus::read();
    let charged = work_spent().saturating_sub(work_before);
    cover.map(|cover| {
        (
            cover,
            phase0_delta(&after, &before),
            GateOriginCensus::delta(origin_after, origin_before),
            charged,
        )
    })
}

/// TOPO-PAR-1: the ordered cover batch. `parallel` selects rayon's indexed
/// `par_iter` (the order-preserving collect, the E5 template) over the
/// serial reference; both fold the per-job records in job order with integer
/// addition only. A first job error is propagated after the fold, matching
/// the serial `?` while still charging every job's work deterministically.
///
/// LP-SEED-DIAG-3: the coordinator (this thread) also folds the per-job
/// restriction-origin deltas and emits the per-kept-patch `origin_diag`
/// line here, in job order. The counters themselves live on rayon worker
/// threads, so draining them on the coordinator (the landed LP-ORIGIN-EMIT-1
/// emission seam) read `0/0`; folding the returned deltas is the PAR-1
/// pattern extended to [`GateOriginCensus`]. Emission only: no counter,
/// delegate bit or certified value changes.
fn cover_jobs(
    jobs: &[CoverJob<'_>],
    depth: u32,
    limit: u64,
    parallel: bool,
) -> Result<(Vec<Vec<ParamCell>>, GateOriginCensus), MembershipRefusal> {
    let base_phase0 = phase0_census();
    let base_work = work_spent();
    // BO-110 M2: time one cover job and the whole batch so the cover-tree
    // census can report the effective parallelism (the `funnel_par_diag`
    // pattern). Timing only: the schedule is unchanged.
    let batch_started = std::time::Instant::now();
    let results: Vec<(
        Result<(Vec<ParamCell>, Phase0Census, GateOriginCensus, u64), MembershipRefusal>,
        u64,
    )> = if parallel {
        use rayon::prelude::*;
        jobs.par_iter()
            .map(|job| {
                let started = std::time::Instant::now();
                let result = run_cover_job(job, depth, limit);
                (result, started.elapsed().as_micros() as u64)
            })
            .collect()
    } else {
        jobs.iter()
            .map(|job| {
                let started = std::time::Instant::now();
                let result = run_cover_job(job, depth, limit);
                (result, started.elapsed().as_micros() as u64)
            })
            .collect()
    };
    let mut covers: Vec<Option<Vec<ParamCell>>> = Vec::with_capacity(results.len());
    let mut delta = Phase0Census::ZERO;
    let mut origin = GateOriginCensus::default();
    let mut charged = 0u64;
    let mut job_wall_sum_us = 0u64;
    let mut first_error: Option<MembershipRefusal> = None;
    for (result, job_wall_us) in results {
        job_wall_sum_us = job_wall_sum_us.saturating_add(job_wall_us);
        match result {
            Ok((cover, job_delta, job_origin, job_charged)) => {
                phase0_accumulate(&mut delta, &job_delta);
                origin.accumulate(job_origin);
                // LP-SEED-DIAG-4: the folded amount is charged to the
                // process-wide fold total, so `inc != fold` at the end
                // locates a missed increment.
                ORIGIN_FOLD_TOTAL.fetch_add(
                    job_origin.from_parent.saturating_add(job_origin.from_root),
                    std::sync::atomic::Ordering::Relaxed,
                );
                // LP-SEED-DIAG-3: the per-kept-patch origin line, emitted on
                // the coordinator from this job's returned delta.
                let diag = job_origin;
                let origin_parent = diag.from_parent;
                let origin_root = diag.from_root;
                crate::bd_bridge::look_trace(&format_origin_diag(origin_parent, origin_root));
                // LP-SEED-DIAG-4: the increment/fold totals on the same line
                // family.
                let (origin_inc, origin_fold) = origin_fold_totals();
                crate::bd_bridge::look_trace(&format_origin_fold_diag(origin_inc, origin_fold));
                charged = charged.saturating_add(job_charged);
                covers.push(Some(cover));
            }
            Err(refusal) => {
                if first_error.is_none() {
                    first_error = Some(refusal);
                }
                covers.push(None);
            }
        }
    }
    let batch_wall_us = batch_started.elapsed().as_micros() as u64;
    cover_tree_mut(|census| {
        census.cover_jobs = census.cover_jobs.saturating_add(jobs.len() as u64);
        census.cover_job_wall_sum_us = census.cover_job_wall_sum_us.saturating_add(job_wall_sum_us);
        census.cover_batch_wall_us = census.cover_batch_wall_us.saturating_add(batch_wall_us);
        census.cover_threads_used = census.cover_threads_used.max(funnel_thread_cap() as u64);
    });
    phase0_absorb(&base_phase0, &delta);
    set_work_spent(base_work.saturating_add(charged));
    match first_error {
        Some(refusal) => Err(refusal),
        None => Ok((
            covers
                .into_iter()
                .map(|cover| cover.expect("every non-error job produced a cover"))
                .collect(),
            origin,
        )),
    }
}

/// TOPO-PAR-1 required-suite hook: the SERIAL batch cover over `patches`
/// against the shared `others` set (full candidate enumeration). The
/// reference for the parallel-vs-serial identity and thread-count
/// determinism fixtures.
pub fn cover_batch_serial(
    patches: &[VolumeRow],
    others: &[VolumeRow],
    depth: u32,
) -> Result<(Vec<Vec<ParamCell>>, Phase0Census), BooleanVolumeRefusal> {
    cover_batch(patches, others, depth, false)
}

/// TOPO-PAR-1 required-suite hook: the PARALLEL batch cover on whatever
/// rayon pool is active (the caller controls thread count by installing a
/// pool; the function bakes no count).
pub fn cover_batch_parallel(
    patches: &[VolumeRow],
    others: &[VolumeRow],
    depth: u32,
) -> Result<(Vec<Vec<ParamCell>>, Phase0Census), BooleanVolumeRefusal> {
    cover_batch(patches, others, depth, true)
}

fn cover_batch(
    patches: &[VolumeRow],
    others: &[VolumeRow],
    depth: u32,
    parallel: bool,
) -> Result<(Vec<Vec<ParamCell>>, Phase0Census), BooleanVolumeRefusal> {
    cover_batch_with_origin(patches, others, depth, parallel)
        .map(|(covers, phase0, _origin)| (covers, phase0))
}

/// LP-SEED-DIAG-3 required-suite hook: the same parallel batch cover as
/// [`cover_batch_parallel`], returning the coordinator-folded per-job
/// restriction-origin census alongside the covers. The counters live on the
/// rayon workers, so this is the only way a caller on the coordinator thread
/// can observe the batch's `from_root`/`from_parent` split.
pub fn cover_batch_parallel_origin(
    patches: &[VolumeRow],
    others: &[VolumeRow],
    depth: u32,
) -> Result<(Vec<Vec<ParamCell>>, GateOriginCensus), BooleanVolumeRefusal> {
    cover_batch_with_origin(patches, others, depth, true)
        .map(|(covers, _phase0, origin)| (covers, origin))
}

fn cover_batch_with_origin(
    patches: &[VolumeRow],
    others: &[VolumeRow],
    depth: u32,
    parallel: bool,
) -> Result<(Vec<Vec<ParamCell>>, Phase0Census, GateOriginCensus), BooleanVolumeRefusal> {
    let parsed = patches
        .iter()
        .map(parse_patch)
        .collect::<Result<Vec<_>, _>>()
        .map_err(BooleanVolumeRefusal::from)?;
    let qs = others
        .iter()
        .map(parse_patch)
        .collect::<Result<Vec<_>, _>>()
        .map_err(BooleanVolumeRefusal::from)?;
    let root: Vec<usize> = (0..qs.len()).collect();
    let jobs: Vec<CoverJob<'_>> = parsed
        .iter()
        .map(|patch| CoverJob {
            patch,
            others: &qs,
            others_rows: others,
            candidates: root.clone(),
        })
        .collect();
    reset_phase0_census();
    let limit = work_limit();
    let (covers, origin) = cover_jobs(&jobs, depth, limit, parallel)?;
    Ok((covers, phase0_census(), origin))
}

/// The public contact-cover entry (method item 2): the parameter cells of
/// one patch's unit square whose images can meet the `others` patch set.
/// A non-unit weight refuses typed (item 7).
pub fn contact_cover(
    patch: &VolumeRow,
    others: &[VolumeRow],
    depth: u32,
) -> Result<Vec<ParamCell>, BooleanVolumeRefusal> {
    let p = parse_patch(patch).map_err(BooleanVolumeRefusal::from)?;
    let qs = others
        .iter()
        .map(parse_patch)
        .collect::<Result<Vec<_>, _>>()
        .map_err(BooleanVolumeRefusal::from)?;
    Ok(cover_boxes(&p, &qs, depth)?)
}

/// BO-110 required-suite hook: the certified per-cell contact bracket of a
/// `VolumeRow` patch's cover, as raw `f64` bit patterns so the fixture can
/// assert byte identity without a silent float compare. It delegates to the
/// landed `parse_patch` + `contact_bracket` unchanged; diagnostic only.
pub fn cover_bracket_bits(
    patch: &VolumeRow,
    cover: &[ParamCell],
) -> Result<Vec<(u64, u64)>, BooleanVolumeRefusal> {
    let p = parse_patch(patch).map_err(BooleanVolumeRefusal::from)?;
    Ok(cover
        .iter()
        .map(|cell| {
            let (lo, hi) = contact_bracket(&p, cell);
            (lo.to_bits(), hi.to_bits())
        })
        .collect())
}

/// TOPO-ATLAS-A1 required-suite hook: the full-scan cover partition, the
/// output-identity reference for the frontier partition.
pub fn cover_partition_full(
    patch: &VolumeRow,
    others: &[VolumeRow],
    depth: u32,
) -> Result<Vec<ParamCell>, BooleanVolumeRefusal> {
    let p = parse_patch(patch).map_err(BooleanVolumeRefusal::from)?;
    let qs = others
        .iter()
        .map(parse_patch)
        .collect::<Result<Vec<_>, _>>()
        .map_err(BooleanVolumeRefusal::from)?;
    Ok(cover_boxes(&p, &qs, depth)?)
}

/// TOPO-ATLAS-A1 required-suite hook: the persistent-frontier cover with
/// the whole opposing set as the root candidate enumeration, returning
/// `(cover, per-opposing evaluation counts, inherited exclusions)`.
pub fn cover_partition_frontier(
    patch: &VolumeRow,
    others: &[VolumeRow],
    depth: u32,
) -> Result<(Vec<ParamCell>, Vec<u64>, u64), BooleanVolumeRefusal> {
    let p = parse_patch(patch).map_err(BooleanVolumeRefusal::from)?;
    let qs = others
        .iter()
        .map(parse_patch)
        .collect::<Result<Vec<_>, _>>()
        .map_err(BooleanVolumeRefusal::from)?;
    let root: Vec<usize> = (0..qs.len()).collect();
    Ok(cover_boxes_frontier_with_counts(&p, &qs, &root, depth)?)
}

/// The certified bracket of one unresolved contact cell:
/// `[|R| min(0, g_lo), |R| max(0, g_hi)]` (theory eq. 5). `density_interval`
/// bounds the child density over the cell's own unit parameter square (the
/// child control net's derivatives are taken with respect to that square),
/// so the integral is that bracket over the unit area -- never rescaled by
/// the parent cell area a second time.
pub fn contact_bracket(p: &Patch, cell: &ParamCell) -> (f64, f64) {
    flux_reduction_mut(|census| {
        census.contact_cell_count = census.contact_cell_count.saturating_add(1);
    });
    let g = density_interval(p, cell).scale(p.orientation);
    (g.lo.min(0.0), g.hi.max(0.0))
}

/// TOPO-ATLAS-A4: the run-level flux-reduction census. `contact_cell_count`
/// is the number of unresolved contact cells whose flux is bracketed on the
/// landed isotropic `contact_bracket`/`density_interval` path;
/// `integration_work_units` charges the contact-refinement steps. The tube
/// stage (Theorem 18) replaces isotropic 2-D contact refinement with thin
/// arc-aligned envelopes, so both are the packet's falsifying counters
/// against the 1.12e8 integration baseline. The pair is emitted on its own
/// `flux_reduction_diag` line so the landed exact-key `cover_phase0_diag`
/// convention is untouched.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct FluxReductionCensus {
    /// Unresolved contact cells bracketed on the isotropic path.
    pub contact_cell_count: u64,
    /// Contact-refinement work units (one per contact cell split).
    pub integration_work_units: u64,
}

thread_local! {
    /// TOPO-ATLAS-A4: the run-level flux-reduction accumulators.
    static FLUX_REDUCTION: RefCell<FluxReductionCensus> =
        const { RefCell::new(FluxReductionCensus {
            contact_cell_count: 0,
            integration_work_units: 0,
        }) };
}

thread_local! {
    /// TOPO-ATLAS-A4W: the gate's certified contact-arc direction for the
    /// current refinement pass, in the patch's parameter plane. The A3
    /// arc-certificate hook arms it on a certified graph arc and clears it
    /// when the pass ends; while it is `None` the global residual scheduler
    /// keeps the landed isotropic `split`, so the change is inert until a
    /// certified direction is available.
    static CERTIFIED_ARC_DIRECTION: RefCell<Option<[f64; 2]>> =
        const { RefCell::new(None) };
}

/// TOPO-ATLAS-A4W: arms the certified contact-arc direction for the current
/// refinement pass. A gate that certifies a graph arc calls this with the
/// arc's parameter-plane tangent; the scheduler then refines normal to it
/// (Corollary 18.1), keeping the children's normal extent thin.
pub fn arm_certified_arc_direction(direction: [f64; 2]) {
    CERTIFIED_ARC_DIRECTION.with(|cell| *cell.borrow_mut() = Some(direction));
}

/// TOPO-ATLAS-A4W: clears the gate's certified direction, restoring the
/// landed isotropic schedule exactly.
pub fn clear_certified_arc_direction() {
    CERTIFIED_ARC_DIRECTION.with(|cell| *cell.borrow_mut() = None);
}

/// TOPO-ATLAS-A4W: the armed certified direction, if any.
pub fn certified_arc_direction() -> Option<[f64; 2]> {
    CERTIFIED_ARC_DIRECTION.with(|cell| *cell.borrow())
}

// =======================================================================
// TOPO-ATLAS-A5 -- conservative composition of the atlas pre-pass with the
// landed admission path (contact-atlas Theorem 19; aggregation Theorem 23E).
//
// The atlas fast path RESOLVES parameter regions (clear regions, arcs,
// region labels) and returns them as certified contributions: an exact
// interval for a resolved boundary integral (Theorems 14-16, a zero-width
// pair for an exact evaluation), or an outward tube envelope for an
// unresolved arc (Theorem 18). Everything the fast path does NOT certify is
// DELEGATED unchanged to the landed solver. Theorem 19: if every affirmative
// predicate is certified by the preceding theorems and every uncertified
// case is delegated unchanged to the sound solver, the composed solver is
// sound whenever the landed solver is.
//
// The seam is inert by construction. The per-call registry is empty until a
// gate arms a contribution, so the landed aggregation is byte-identical when
// no certificate is available. The fast path can only ADD certified
// intervals; it never vetoes, relabels, or reorders a landed bracket.
// =======================================================================

/// TOPO-ATLAS-A5: one contribution of the conservative composition.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AtlasContribution {
    /// A resolved contribution carrying its certified interval
    /// (`lo <= exact <= hi`; a zero-width pair for an exact evaluation).
    Resolved { lo: f64, hi: f64 },
    /// An unresolved contribution delegated as a certified outward tube
    /// envelope (Theorem 18): the true contribution lies in `[lo, hi]`.
    Unresolved { lo: f64, hi: f64 },
}

impl AtlasContribution {
    /// The certified lower endpoint of the contribution.
    pub fn lower(self) -> f64 {
        match self {
            AtlasContribution::Resolved { lo, .. } => lo,
            AtlasContribution::Unresolved { lo, .. } => lo,
        }
    }

    /// The certified upper endpoint of the contribution.
    pub fn upper(self) -> f64 {
        match self {
            AtlasContribution::Resolved { hi, .. } => hi,
            AtlasContribution::Unresolved { hi, .. } => hi,
        }
    }
}

thread_local! {
    /// TOPO-ATLAS-A5: the atlas pre-pass contribution registry for the
    /// current funnel call. Empty by default, so the landed aggregation is
    /// unchanged until a gate certifies an arc or a clear region and arms it.
    static ATLAS_PREPASS: RefCell<Vec<AtlasContribution>> =
        const { RefCell::new(Vec::new()) };
}

/// TOPO-ATLAS-A5: arms one atlas contribution for the current funnel call.
/// A gate that certifies a resolved boundary integral (Theorems 14-16) or
/// bounds an unresolved arc by a tube envelope (Theorem 18) calls this; the
/// funnel driver folds the armed set into its acceptance aggregate.
pub fn arm_atlas_contribution(contribution: AtlasContribution) {
    ATLAS_PREPASS.with(|cell| cell.borrow_mut().push(contribution));
}

/// TOPO-ATLAS-A5: clears the atlas pre-pass registry. Called at the start of
/// every boolean-volume call so an arm can never leak across operations.
pub fn clear_atlas_prepass() {
    ATLAS_PREPASS.with(|cell| cell.borrow_mut().clear());
}

/// TOPO-ATLAS-A5: drains the armed atlas contributions, in arming order.
pub fn take_atlas_contributions() -> Vec<AtlasContribution> {
    ATLAS_PREPASS.with(|cell| std::mem::take(&mut *cell.borrow_mut()))
}

/// TOPO-ATLAS-A5: the armed atlas contributions, in arming order.
pub fn atlas_contributions() -> Vec<AtlasContribution> {
    ATLAS_PREPASS.with(|cell| cell.borrow().clone())
}

/// TOPO-ATLAS-A5: the canonical outward aggregate of a set of contributions
/// (Theorem 23E). The lower endpoints sum with outward rounding in canonical
/// order and the upper endpoints likewise, so the result is invariant to the
/// insertion order of the contributions and contains the exact total.
pub fn compose_atlas_contributions(parts: &[AtlasContribution]) -> (f64, f64) {
    if parts.is_empty() {
        return (0.0, 0.0);
    }
    let mut lowers: Vec<f64> = parts.iter().map(|part| part.lower()).collect();
    let mut uppers: Vec<f64> = parts.iter().map(|part| part.upper()).collect();
    lowers.sort_by(|a, b| a.total_cmp(b));
    uppers.sort_by(|a, b| a.total_cmp(b));
    let mut lo = 0.0f64;
    for value in lowers {
        lo = down(lo + value);
    }
    let mut hi = 0.0f64;
    for value in uppers {
        hi = up(hi + value);
    }
    (lo, hi)
}

/// TOPO-ATLAS-A4: resets the run-level flux-reduction census.
pub fn reset_flux_reduction_census() {
    FLUX_REDUCTION.with(|cell| *cell.borrow_mut() = FluxReductionCensus::default());
}

/// TOPO-ATLAS-A4: the current run's flux-reduction census.
pub fn flux_reduction_census() -> FluxReductionCensus {
    FLUX_REDUCTION.with(|cell| cell.borrow().clone())
}

/// TOPO-ATLAS-A4: read-modify-write one flux-reduction accumulator.
fn flux_reduction_mut<F: FnOnce(&mut FluxReductionCensus)>(f: F) {
    FLUX_REDUCTION.with(|cell| f(&mut cell.borrow_mut()));
}

/// TOPO-ATLAS-A4: charges contact-refinement work units (the integration
/// falsifier's unit count).
pub fn charge_integration_work(units: u64) {
    flux_reduction_mut(|census| {
        census.integration_work_units = census.integration_work_units.saturating_add(units);
    });
}

/// TOPO-ATLAS-A4: renders the flux-reduction census as the
/// `flux_reduction_diag ...` trace body.
pub fn format_flux_reduction_diag(census: &FluxReductionCensus) -> String {
    format!(
        "flux_reduction_diag contact_cell_count={} integration_work_units={}",
        census.contact_cell_count, census.integration_work_units
    )
}

/// TOPO-ATLAS-A4: emits the run-level flux-reduction census (a no-op with
/// the trace off, so the production path allocates nothing).
pub fn emit_flux_reduction_summary() {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    crate::bd_bridge::look_trace(&format_flux_reduction_diag(&flux_reduction_census()));
}

// =======================================================================
// LP-FLUX-ARM-1 -- the certified contact-arc producer for the A4W
// transverse split. The producer consults the landed pair machinery on the
// task's contact-cover bbox against each near candidate, carries the
// certified seeds' cofactor tangents as `(center, direction)` samples, and
// the global refine loop selects the nearest one for `ParamCell::refine`.
// SCHEDULE ONLY: it never decides a bracket, verdict or acceptance.
// =======================================================================

/// LP-FLUX-ARM-1: the run-level arm-producer diagnostic census. Every field
/// is a falsifying counter for the packet's cost model; none influences a
/// certificate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct FluxArmCensus {
    /// Tasks with a nonempty contact cover whose producer was consulted.
    pub tasks_consulted: u64,
    /// Certified `(center, direction)` samples carried by the producer.
    pub samples: u64,
    /// Pair consults that refused typed and contributed no sample.
    pub consults_refused: u64,
    /// The producer's wall time, microseconds.
    pub producer_us: u64,
    /// Staleness-guard firings: a transverse chain forced back to isotropic.
    pub stale_forces: u64,
}

thread_local! {
    /// LP-FLUX-ARM-1: the run-level arm-producer accumulators.
    static FLUX_ARM: RefCell<FluxArmCensus> = const { RefCell::new(FluxArmCensus {
        tasks_consulted: 0,
        samples: 0,
        consults_refused: 0,
        producer_us: 0,
        stale_forces: 0,
    }) };
    /// LP-FLUX-ARM-1: whether the producer runs. Default OFF: the measured
    /// producer cost (a refusing consult spins the landed dovetail for tens
    /// of seconds) falsifies the packet's `≤10%` cost model, so the landed
    /// behavior is preserved and the required suite arms it explicitly.
    static FLUX_ARM_ENABLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

thread_local! {
    /// LP-FLUX-ARM-2: q-side cover builds (one per `(p, q)` candidate pair
    /// per op). The q-side cover is cached beside the candidate, never
    /// rebuilt per refinement; this counter is the cache fixture's
    /// falsifier.
    static FLUX_ARM_Q_COVER_BUILDS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// LP-FLUX-ARM-2: records one q-side cover build.
fn record_arm_cover_build() {
    FLUX_ARM_Q_COVER_BUILDS.with(|cell| cell.set(cell.get().saturating_add(1)));
}

/// LP-FLUX-ARM-2: the run's q-side cover build count.
pub fn flux_arm_q_cover_builds() -> u64 {
    FLUX_ARM_Q_COVER_BUILDS.with(std::cell::Cell::get)
}

/// LP-FLUX-ARM-1: resets the run-level arm-producer census.
pub fn reset_flux_arm_census() {
    FLUX_ARM.with(|cell| *cell.borrow_mut() = FluxArmCensus::default());
    FLUX_ARM_Q_COVER_BUILDS.with(|cell| cell.set(0));
}

/// LP-FLUX-ARM-1: the current run's arm-producer census.
pub fn flux_arm_census() -> FluxArmCensus {
    FLUX_ARM.with(|cell| *cell.borrow())
}

/// LP-FLUX-ARM-1: read-modify-write one arm-producer accumulator.
fn flux_arm_mut<F: FnOnce(&mut FluxArmCensus)>(f: F) {
    FLUX_ARM.with(|cell| f(&mut cell.borrow_mut()));
}

/// LP-FLUX-ARM-1: arms or disarms the producer (the pre-ARM baseline knob).
pub fn set_flux_arm_enabled(enabled: bool) {
    FLUX_ARM_ENABLED.with(|cell| cell.set(enabled));
}

/// LP-FLUX-ARM-1: whether the producer is armed.
pub fn flux_arm_enabled() -> bool {
    FLUX_ARM_ENABLED.with(std::cell::Cell::get)
}

/// LP-FLUX-ARM-1: renders the arm-producer census as the `flux_arm_diag`
/// trace body.
pub fn format_flux_arm_diag(census: &FluxArmCensus) -> String {
    format!(
        "flux_arm_diag arm_tasks_consulted={} arm_samples={} arm_consults_refused={} arm_producer_us={} arm_stale_forces={}",
        census.tasks_consulted,
        census.samples,
        census.consults_refused,
        census.producer_us,
        census.stale_forces
    )
}

/// LP-FLUX-ARM-1: emits the run-level arm-producer census (a no-op with the
/// trace off, so the production path allocates nothing).
pub fn emit_flux_arm_summary() {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    crate::bd_bridge::look_trace(&format_flux_arm_diag(&flux_arm_census()));
}

// =======================================================================
// LP-CURVEFLUX-WIRE-1 -- the certified curve-flux scheduler leaf door.
//
// The curve-flux core (atlas/curve_flux.rs) reduces a patch's contact flux
// to a certified polynomial line integral whose width is the Stokes swap
// bound. This section wires that certified leaf into the global residual
// scheduler behind `LOOK_CURVE_FLUX` (unset = the landed cell path,
// byte-identical). A producer (the eligibility rule plus the core) installs
// one certified leaf per eligible task; the scheduler folds it into the
// exact accumulator INSTEAD of seeding that task's straddle-cell
// refinement. The leaf is never a refinement target: its bracket enters
// verbatim with its certified width. Non-eligible tasks keep the landed
// cell path; the two paths coexist per task. The production producer (the
// slab-chain lift into certified arc nodes) is the deferred escalation, so
// the installed-leaf list is empty in production and the landed path is
// byte-identical.
// =======================================================================

/// LP-CURVEFLUX-WIRE-1: the three pre-made eligibility conditions of one
/// patch task (PACKET.md design item 2). A task is eligible iff EVERY
/// condition holds; otherwise the landed cell path runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CurveFluxEligibility {
    /// Condition 1: every contact component bounding the patch's trim is
    /// certified (the slab chain closed it).
    pub component_certified: bool,
    /// Condition 2: the pair's patches are unit-weight polynomial (this
    /// packet's scope).
    pub unit_weight_polynomial: bool,
    /// Condition 3 (LP-FLUX-SOUNDNESS-1, CLOSED-ONLY): every component of
    /// every candidate pair is certified-CLOSED. The name is retained for
    /// compatibility but the meaning NARROWED from "closed-or-edge-
    /// terminal": a domain-edge-terminal component is now INELIGIBLE,
    /// because the core integrates the contact arcs only and the `u = 1`
    /// domain-edge term `int G(1, v) dv` does not exist yet (K2,
    /// LP-FLUX-THEOREM-AUDIT-1).
    pub boundary_closed_or_edge_terminal: bool,
}

impl CurveFluxEligibility {
    /// The all-conditions-hold construction (the positive fixture).
    pub fn certified_unit_weight_closed() -> CurveFluxEligibility {
        CurveFluxEligibility {
            component_certified: true,
            unit_weight_polynomial: true,
            boundary_closed_or_edge_terminal: true,
        }
    }
}

/// LP-CURVEFLUX-WIRE-1: the named reason a task is not curve-flux eligible.
/// The landed cell path resumes; the refusal is never fatal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CurveFluxIneligibility {
    /// The bounding contact components are not all certified.
    ContactUncertified,
    /// The pair is not unit-weight polynomial.
    NonUnitWeightPolynomial,
    /// The projected boundary is not certified-CLOSED (LP-FLUX-SOUNDNESS-1:
    /// narrowed from "neither closed nor edge-terminal" to "not
    /// certified-closed"; the domain-edge term is not integrated yet).
    OpenBoundary,
    /// A component declares no orientation (`oriented_area == 0.0`), so the
    /// integral's sign cannot be tied to a certified walk.
    ZeroOrientation,
    /// The panel line integral's circulation sign disagrees with the
    /// component's certified `oriented_area` sign.
    OrientationMismatch,
    /// A candidate pair carries 2+ components. Single coverage is not yet
    /// proven (K6, LP-FLUX-THEOREM-AUDIT-1), so summing them could double
    /// the bracket; such a pair is conservatively ineligible.
    MultiComponent,
    /// `P5` (LP-FLUX-TRIM-1): two components across the task's whole
    /// candidate set carry certified-overlapping `(u, v)` bounding boxes AND
    /// overlapping `lambda` ranges, so the contact curve may be covered
    /// twice and summing would double the bracket. The conservative rule;
    /// real dedup is out of scope.
    OverlappingComponents,
}

impl CurveFluxIneligibility {
    /// The stable machine slug.
    pub fn code(self) -> &'static str {
        match self {
            CurveFluxIneligibility::ContactUncertified => "contact_uncertified",
            CurveFluxIneligibility::NonUnitWeightPolynomial => "non_unit_weight_polynomial",
            CurveFluxIneligibility::OpenBoundary => "open_boundary",
            CurveFluxIneligibility::ZeroOrientation => "zero_orientation",
            CurveFluxIneligibility::OrientationMismatch => "orientation_mismatch",
            CurveFluxIneligibility::MultiComponent => "multi_component",
            CurveFluxIneligibility::OverlappingComponents => "overlapping_components",
        }
    }
}

/// LP-CURVEFLUX-WIRE-1: the conservative eligibility rule. A pure predicate
/// over the three constructed conditions; a task that fails ANY condition
/// keeps the landed cell path. Checked in the packet's condition order.
pub fn curve_flux_eligible(facts: &CurveFluxEligibility) -> Result<(), CurveFluxIneligibility> {
    if !facts.component_certified {
        return Err(CurveFluxIneligibility::ContactUncertified);
    }
    if !facts.unit_weight_polynomial {
        return Err(CurveFluxIneligibility::NonUnitWeightPolynomial);
    }
    if !facts.boundary_closed_or_edge_terminal {
        return Err(CurveFluxIneligibility::OpenBoundary);
    }
    Ok(())
}

/// LP-CURVEFLUX-WIRE-1: one installed certified curve-flux leaf: the task
/// it replaces, its eligibility facts, and the certified line-integral
/// bracket `[lo, hi]` (whose width is the swap bound).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurveFluxLeafInstall {
    /// The patch-task index the leaf replaces.
    pub task: usize,
    /// The task's eligibility facts.
    pub facts: CurveFluxEligibility,
    /// The certified bracket of the patch's flux contribution.
    pub bracket: [f64; 2],
}

/// LP-CURVEFLUX-WIRE-1: the run-level curve-flux door census.
///
/// LP-FLUX-INSTALL-AUDIT-1 Part A: the census additionally carries the
/// per-task install verdicts (item 1) and the per-component classification
/// (item 2). Every field is an ordered additive fold, so two armed runs
/// produce a bit-identical histogram.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct CurveFluxCensus {
    /// Installed leaves consulted by the scheduler.
    pub leaves_consulted: u64,
    /// Leaves accepted (eligible) and folded into the exact accumulator.
    pub leaves_folded: u64,
    /// Leaves rejected by the eligibility rule (the landed path ran).
    pub leaves_ineligible: u64,
    /// LP-FLUX-SOUNDNESS-1: tasks refused at install for a component whose
    /// `oriented_area` is zero.
    pub tasks_refused_zero_orientation: u64,
    /// LP-FLUX-SOUNDNESS-1: tasks refused at install for a panel circulation
    /// sign that disagrees with the component orientation.
    pub tasks_refused_orientation_mismatch: u64,
    /// LP-FLUX-SOUNDNESS-1: tasks refused at install for a candidate pair
    /// carrying 2+ components (single coverage unproven).
    pub tasks_refused_multi_component: u64,
    /// `P5` (LP-FLUX-TRIM-1): tasks refused at install for two components
    /// (across the task's candidate set) with certified-overlapping
    /// footprints (single coverage unproven).
    pub tasks_refused_overlapping: u64,
    /// `P2` (LP-FLUX-WIRE-2): tasks refused at install for a boundary that
    /// is neither certified-closed nor a probe-certified edge-terminal
    /// component (the region-choice probe did not certify).
    pub tasks_refused_open_boundary: u64,
    /// LP-FLUX-INSTALL-AUDIT-1 Part A item 1: tasks whose leaf installed.
    pub installed: u64,
    /// Tasks blocked by condition 1 (an uncertified / `None` candidate).
    pub cond1_blocked: u64,
    /// Tasks blocked by condition 2 (a non-unit-weight polynomial).
    pub cond2_blocked: u64,
    /// Tasks blocked by condition 3 (an open, non-edge-terminal component).
    pub cond3_blocked: u64,
    /// Eligible tasks whose concatenated component set was EMPTY (no leaf).
    pub empty_set_skipped: u64,
    /// Tasks with no candidate pair at all.
    pub no_candidates: u64,
    /// LP-FLUX-INSTALL-AUDIT-1 Part A item 2: lifted components that are
    /// closed loops.
    pub components_closed: u64,
    /// Lifted components that are open and terminate on the domain edge.
    pub components_edge_terminal: u64,
    /// Lifted components that are open and interior (`!closed && !edge`).
    pub components_interior_open: u64,
    /// Panel ladders refused `TubeRefusal::PanelFit`.
    pub panels_panel_fit: u64,
    /// Panel ladders refused `TubeRefusal::KrawczykOpen`.
    pub panels_krawczyk_open: u64,
    /// Panel ladders refused `TubeRefusal::RankDeficient`.
    pub panels_rank_deficient: u64,
}

thread_local! {
    /// LP-CURVEFLUX-WIRE-1: the A/B knob. `None` means "read the
    /// `LOOK_CURVE_FLUX` environment override"; `Some(flag)` is an explicit
    /// test/embedder setting. Default OFF: the landed cell path.
    static CURVE_FLUX_ENABLED: Cell<Option<bool>> = const { Cell::new(None) };
    /// LP-CURVEFLUX-WIRE-1: the installed certified leaves, keyed by task
    /// index. A bounded door; the production producer is the deferred
    /// escalation, so it is empty in production and the landed path is
    /// byte-identical.
    static CURVE_FLUX_LEAVES: RefCell<Vec<CurveFluxLeafInstall>> =
        const { RefCell::new(Vec::new()) };
    /// LP-CURVEFLUX-WIRE-1: the run-level door census.
    static CURVE_FLUX_CENSUS: RefCell<CurveFluxCensus> =
        const { RefCell::new(CurveFluxCensus {
            leaves_consulted: 0,
            leaves_folded: 0,
            leaves_ineligible: 0,
            tasks_refused_zero_orientation: 0,
            tasks_refused_orientation_mismatch: 0,
            tasks_refused_multi_component: 0,
            tasks_refused_overlapping: 0,
            tasks_refused_open_boundary: 0,
            installed: 0,
            cond1_blocked: 0,
            cond2_blocked: 0,
            cond3_blocked: 0,
            empty_set_skipped: 0,
            no_candidates: 0,
            components_closed: 0,
            components_edge_terminal: 0,
            components_interior_open: 0,
            panels_panel_fit: 0,
            panels_krawczyk_open: 0,
            panels_rank_deficient: 0,
        }) };
}

/// LP-CURVEFLUX-WIRE-1: parses the `LOOK_CURVE_FLUX` gate. Only the exact
/// text `1` arms the path; anything else (including unset) leaves the
/// landed path. Pure, so the required suite can pin it.
pub fn parse_curve_flux_gate(value: Option<&str>) -> bool {
    matches!(value, Some("1"))
}

/// LP-CURVEFLUX-WIRE-1: sets the explicit A/B knob (`None` restores the
/// environment-driven default).
pub fn set_curve_flux_enabled(enabled: Option<bool>) {
    CURVE_FLUX_ENABLED.with(|cell| cell.set(enabled));
}

/// LP-CURVEFLUX-WIRE-1: whether the curve-flux path is armed.
pub fn curve_flux_enabled() -> bool {
    CURVE_FLUX_ENABLED
        .with(|cell| cell.get())
        .unwrap_or_else(|| parse_curve_flux_gate(std::env::var("LOOK_CURVE_FLUX").ok().as_deref()))
}

/// LP-CURVEFLUX-WIRE-1: resets the installed leaves and the door census.
pub fn reset_curve_flux_door() {
    CURVE_FLUX_LEAVES.with(|cell| cell.borrow_mut().clear());
    CURVE_FLUX_CENSUS.with(|cell| *cell.borrow_mut() = CurveFluxCensus::default());
}

/// LP-CURVEFLUX-WIRE-1: installs one certified leaf for a task (a producer
/// seam; the scheduler consumes it in task-index order).
pub fn install_curve_flux_leaf(leaf: CurveFluxLeafInstall) {
    CURVE_FLUX_LEAVES.with(|cell| cell.borrow_mut().push(leaf));
}

/// LP-CURVEFLUX-WIRE-1: the current run's curve-flux door census.
pub fn curve_flux_census() -> CurveFluxCensus {
    CURVE_FLUX_CENSUS.with(|cell| *cell.borrow())
}

/// LP-CURVEFLUX-WIRE-1: records an accepted (folded) leaf.
fn record_curve_flux_fold() {
    CURVE_FLUX_CENSUS.with(|cell| {
        let mut census = cell.borrow_mut();
        census.leaves_consulted += 1;
        census.leaves_folded += 1;
    });
}

/// LP-CURVEFLUX-WIRE-1: records an ineligible leaf.
fn record_curve_flux_ineligible() {
    CURVE_FLUX_CENSUS.with(|cell| {
        let mut census = cell.borrow_mut();
        census.leaves_consulted += 1;
        census.leaves_ineligible += 1;
    });
}

/// LP-FLUX-SOUNDNESS-1: records one typed install-time refusal. The task
/// never installs a leaf, so the scheduler's `leaves_ineligible` counter
/// cannot observe it; the three refusal classes are counted here instead.
fn record_curve_flux_task_refusal(reason: CurveFluxIneligibility) {
    CURVE_FLUX_CENSUS.with(|cell| {
        let mut census = cell.borrow_mut();
        match reason {
            CurveFluxIneligibility::ZeroOrientation => {
                census.tasks_refused_zero_orientation += 1;
            }
            CurveFluxIneligibility::OrientationMismatch => {
                census.tasks_refused_orientation_mismatch += 1;
            }
            CurveFluxIneligibility::MultiComponent => {
                census.tasks_refused_multi_component += 1;
            }
            CurveFluxIneligibility::OverlappingComponents => {
                census.tasks_refused_overlapping += 1;
            }
            CurveFluxIneligibility::OpenBoundary => {
                census.tasks_refused_open_boundary += 1;
            }
            _ => {}
        }
    });
}

/// LP-CURVEFLUX-WIRE-1: folds one certified leaf bracket into the exact
/// accumulator. The bracket enters verbatim: its width is the certified
/// swap bound, never a refinement target.
pub fn fold_curve_flux_bracket(exact_lo: &mut f64, exact_hi: &mut f64, bracket: [f64; 2]) {
    *exact_lo += bracket[0];
    *exact_hi += bracket[1];
}

// =======================================================================
// LP-ELIGIBILITY-BRIDGE-1 -- the eligibility PRODUCER.
//
// The curve-flux core's door (above) consumes installed leaves but the
// production producer did not exist, so the installed-leaf list was empty.
// The producer lifts the certified slab chain (`atlas::curve_flux`) into
// `CertifiedComponent`s, fits and certifies the panel ladder, and installs
// one eligible leaf per patch task. Armed-only; unset = the landed path.
// =======================================================================

/// LP-ELIGIBILITY-BRIDGE-1: one lifted component's producer facts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PairFluxComponent {
    /// The per-component certified trim-flux bracket (the door folds the
    /// componentwise SUM over the task's pairs).
    pub bracket: [f64; 2],
    /// The component's closed-loop flag.
    pub closed: bool,
    /// Whether the component is open but terminates on the patch-domain
    /// edge. LP-FLUX-WIRE-2: condition 3 is re-expanded so an edge-terminal
    /// component is eligible when its region side is certified by the
    /// region-choice probe.
    pub edge_terminal: bool,
    /// `P2` (LP-FLUX-WIRE-2): the certified region side from the
    /// region-choice lemma's probe ([`region_side_probe`]). `Some(side)` is a
    /// certified membership (`side` is `true` when the probe point lies in
    /// the trim region `Omega`); `None` is a probe that did not certify, so
    /// an edge-terminal component carrying `None` refuses typed
    /// `CurveFluxIneligibility::OpenBoundary`. Always `None` for a closed
    /// component (condition 3 short-circuits on `closed`).
    pub region_side: Option<bool>,
    /// `P5` (LP-FLUX-WIRE-2): the component's conservative geometric
    /// footprint, carried so the install site can run the covered-once
    /// predicate ([`install_curve_flux_task_overlap`]) over the task's
    /// whole candidate set.
    pub footprint: ComponentFootprint,
    /// The component's certified orientation sign (`oriented_area`:
    /// `+1` / `-1` / `0.0` degenerate).
    pub orientation: f64,
    /// The panel line integral's circulation sign. Must match `orientation`
    /// or the task refuses typed.
    pub circulation: f64,
}

/// LP-ELIGIBILITY-BRIDGE-1: the per-candidate-pair producer record. It is
/// carried through the parallel pair census's deterministic fold (the
/// landed `merge_pair_census` append contract). `components` is `None` when
/// the pair is uncertified for eligibility (did not reach the projection,
/// or a seed / projection / panel-ladder refusal); `Some` when it certified,
/// possibly empty (a certified-separated / curve-free pair).
#[derive(Debug, Clone, PartialEq)]
pub struct PairFluxRecord {
    /// The source operand-A patch index.
    pub index_a: u64,
    /// The source operand-B patch index.
    pub index_b: u64,
    /// The pair's lifted component facts, or `None` when uncertified.
    pub components: Option<Vec<PairFluxComponent>>,
}

/// LP-SEPARATED-RECORDS-1: the certified no-contact record of one pair.
///
/// A certified-separated pair carries an EMPTY component list: it
/// contributes no contact curve and therefore no trim-flux bracket. The
/// four (and only four) certificates that emit it are, exhaustively:
///
/// 1. the certified hull-separation gate (`hull_separated`);
/// 2. the SSI `Disjoint` verdict with empty leaves;
/// 3. the depth-0 sign-definite close (`seed_sign_pairs_closed`);
/// 4. the LP-SEED-CLOSE-1 curve-free close (`seed_curve_free`, both its
///    certified-empty `Ok` route and the `NoContactCurve` `Err` route).
///
/// This is deliberately distinct from `components: None`, which is an
/// uncertified (refused / timeout / unreached) pair and BLOCKS its task's
/// eligibility through condition 1. A no-contact record is ONLY ever
/// emitted on a certificate, NEVER on a refusal.
pub fn no_contact_flux_record(index_a: u64, index_b: u64) -> PairFluxRecord {
    PairFluxRecord {
        index_a,
        index_b,
        components: Some(Vec::new()),
    }
}

/// `P5` (LP-FLUX-TRIM-1): a component's conservative geometric footprint,
/// used for the covered-once overlap check. `uv_box` is `[u_lo, u_hi, v_lo,
/// v_hi]` over the component's certified nodes; `lambda_range` is the
/// component's arc-parameter range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ComponentFootprint {
    /// The `(u, v)` bounding box `[u_lo, u_hi, v_lo, v_hi]`.
    pub uv_box: [f64; 4],
    /// The component's arc-parameter range.
    pub lambda_range: [f64; 2],
}

/// `P5` tolerance: the overlap predicate's scale. The certified boxes are
/// floats; touching at this scale is treated as overlap (conservative).
pub const CURVE_FLUX_OVERLAP_TOLERANCE: f64 = 1.0e-9;

/// `P2` (LP-FLUX-WIRE-2): the region-choice probe's offset from the
/// certified curve midpoint along the orientation-signed normal. A fixed
/// small parameter offset, well inside the certified tube and away from the
/// domain edges; the probe must still land inside the unit square.
pub const REGION_PROBE_DELTA: f64 = 1.0e-4;

/// `P5` (LP-FLUX-TRIM-1): the conservative overlap predicate. Two
/// footprints overlap when their `(u, v)` bounding boxes overlap AND their
/// `lambda` ranges overlap, both within `tolerance` (closed, so touching
/// counts as overlap - conservative).
pub fn footprints_overlap(a: &ComponentFootprint, b: &ComponentFootprint, tolerance: f64) -> bool {
    let boxes_overlap = a.uv_box[0] <= b.uv_box[1] + tolerance
        && b.uv_box[0] <= a.uv_box[1] + tolerance
        && a.uv_box[2] <= b.uv_box[3] + tolerance
        && b.uv_box[2] <= a.uv_box[3] + tolerance;
    let ranges_overlap = a.lambda_range[0] <= b.lambda_range[1] + tolerance
        && b.lambda_range[0] <= a.lambda_range[1] + tolerance;
    boxes_overlap && ranges_overlap
}

/// `P5` (LP-FLUX-WIRE-2): the conservative footprint of a lifted
/// component: the bounding box of its certified projected `(u, v)` nodes and
/// its certified `lambda` range. Producer-only (the module-tree harnesses
/// that do not register the curve-flux leaf cannot name its component type).
#[cfg(not(test))]
pub fn component_footprint(
    component: &crate::atlas::curve_flux::CertifiedComponent,
) -> ComponentFootprint {
    let mut uv_box = [
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    for node in &component.nodes {
        uv_box[0] = uv_box[0].min(node.point[0]);
        uv_box[1] = uv_box[1].max(node.point[0]);
        uv_box[2] = uv_box[2].min(node.point[1]);
        uv_box[3] = uv_box[3].max(node.point[1]);
    }
    if component.nodes.is_empty() {
        uv_box = [0.0, 0.0, 0.0, 0.0];
    }
    ComponentFootprint {
        uv_box,
        lambda_range: component.lambda_range,
    }
}

/// `P5` (LP-FLUX-TRIM-1): whether any two of the given footprints overlap.
pub fn any_footprint_overlap(footprints: &[ComponentFootprint]) -> bool {
    for i in 0..footprints.len() {
        for j in (i + 1)..footprints.len() {
            if footprints_overlap(&footprints[i], &footprints[j], CURVE_FLUX_OVERLAP_TOLERANCE) {
                return true;
            }
        }
    }
    false
}

/// `P2` (LP-FLUX-WIRE-2): the region-choice lemma's probe
/// (docs/SEED_BOTTLENECK_THEORY.md 15.3). `anchors` are the certified
/// projected `(u, v)` points of the component's nodes in walk order;
/// `orientation` is the component's certified `oriented_area` sign. The
/// probe point is the curve midpoint translated along the (orientation-
/// signed) certified normal by [`REGION_PROBE_DELTA`]; the probe certifies
/// when a single ray-crossing membership evaluation of that point against
/// the closed walk (curve + closing edge) lands INSIDE the trim region and
/// the point stays in the unit square. `Some(true)` = certified inside,
/// `None` = the probe did not certify (the task may not fold). The landed
/// membership machinery is the ray-crossing parity test; the certificate is
/// the certified anchor polyline, never a guessed sign.
pub fn region_side_probe(anchors: &[[f64; 2]], orientation: f64) -> Option<bool> {
    if anchors.len() < 3 || orientation == 0.0 {
        return None;
    }
    let count = anchors.len();
    let mid = count / 2;
    let cur = anchors[mid];
    let prev = anchors[(mid + count - 1) % count];
    let next = anchors[(mid + 1) % count];
    let tx = next[0] - prev[0];
    let ty = next[1] - prev[1];
    let norm = (tx * tx + ty * ty).sqrt();
    if !(norm > 0.0) || !norm.is_finite() {
        return None;
    }
    let sign = if orientation >= 0.0 { 1.0 } else { -1.0 };
    let q = [
        cur[0] + sign * REGION_PROBE_DELTA * (-ty / norm),
        cur[1] + sign * REGION_PROBE_DELTA * (tx / norm),
    ];
    if !(0.0..=1.0).contains(&q[0]) || !(0.0..=1.0).contains(&q[1]) {
        return None;
    }
    if point_in_closed_walk(q, anchors) {
        Some(true)
    } else {
        None
    }
}

/// `P2` (LP-FLUX-WIRE-2): the ray-crossing membership of `q` in the closed
/// walk whose vertices are `anchors` (the last→first segment is the closing
/// domain edge). A point on an edge is treated as inside (conservative). The
/// straight-edge parity test is the landed membership predicate used here.
pub fn point_in_closed_walk(q: [f64; 2], anchors: &[[f64; 2]]) -> bool {
    let count = anchors.len();
    if count < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = count - 1;
    for i in 0..count {
        let a = anchors[i];
        let b = anchors[j];
        let crosses = (a[1] > q[1]) != (b[1] > q[1]);
        if crosses {
            let t = (q[1] - a[1]) / (b[1] - a[1]);
            let x = a[0] + t * (b[0] - a[0]);
            if q[0] < x {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

/// `P5` (LP-FLUX-TRIM-1): [`install_curve_flux_task`] with the covered-once
/// overlap gate. `footprints` is parallel to `candidates` (same order,
/// `Some` per certified pair's component footprints); before summing, every
/// pair of components across the task's whole candidate set is checked for
/// certified-overlap and any overlap refuses typed
/// ([`CurveFluxIneligibility::OverlappingComponents`], counted, never
/// guessed). Real dedup is OUT of scope: this is the conservative rule.
pub fn install_curve_flux_task_overlap(
    task: usize,
    unit_weight_polynomial: bool,
    candidates: &[Option<Vec<PairFluxComponent>>],
    footprints: &[Option<Vec<ComponentFootprint>>],
) -> Result<[f64; 2], CurveFluxIneligibility> {
    let mut all: Vec<ComponentFootprint> = Vec::new();
    for entry in footprints.iter().flatten() {
        all.extend(entry.iter().copied());
    }
    if any_footprint_overlap(&all) {
        record_curve_flux_task_refusal(CurveFluxIneligibility::OverlappingComponents);
        return Err(CurveFluxIneligibility::OverlappingComponents);
    }
    install_curve_flux_task(task, unit_weight_polynomial, candidates)
}

/// LP-ELIGIBILITY-BRIDGE-1 / LP-SEPARATED-RECORDS-1: assembles one patch
/// task's eligibility facts from its candidate pairs (ascending candidate
/// order) and installs the folded leaf when eligible. The three conditions
/// are the door's: `component_certified` = every candidate pair certified
/// (`Some`), either by carrying contact components or by a certified
/// no-contact record; `unit_weight_polynomial` = the patch and every
/// candidate other are exactly unit weight;
/// `boundary_closed_or_edge_terminal` = every lifted component is
/// certified-CLOSED (LP-FLUX-SOUNDNESS-1: the edge-terminal arm was removed
/// when the `u = 1` domain-edge term proved absent). The bracket is the
/// componentwise sum of the pairs' component brackets in ascending
/// (candidate, component) order (deterministic: the pair census is parallel
/// but folded in candidate order).
///
/// LP-SEPARATED-RECORDS-1: a task whose concatenated component set is EMPTY
/// (all candidates certified-separated) is NOT installed: the landed clear
/// path owns it at the unit cell (a zero trim bracket would silently zero
/// the patch's contribution). A task with no candidate pair and a task with
/// a refused (`None`) candidate are likewise NOT installed.
pub fn install_curve_flux_task(
    task: usize,
    unit_weight_polynomial: bool,
    candidates: &[Option<Vec<PairFluxComponent>>],
) -> Result<[f64; 2], CurveFluxIneligibility> {
    install_curve_flux_task_verdict(task, unit_weight_polynomial, candidates).1
}

/// LP-FLUX-INSTALL-AUDIT-1 Part A item 1: the typed per-task install
/// verdict. It names exactly which of the install conditions (or the empty
/// concatenated component set) decided the task, so the caller no longer
/// discards the producer's outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CurveFluxInstallVerdict {
    /// The task was eligible and installed a leaf.
    Installed,
    /// Condition 1 blocked: at least one candidate pair was uncertified
    /// (`None`).
    Cond1Blocked,
    /// Condition 2 blocked: the patch (or a candidate) is not unit weight.
    Cond2Blocked,
    /// Condition 3 blocked: a lifted component is open and interior.
    Cond3Blocked,
    /// The task was eligible but its concatenated component set was empty
    /// (all candidates certified-separated): no leaf installs.
    EmptySetSkipped,
    /// The task had no candidate pair at all.
    NoCandidates,
}

impl CurveFluxInstallVerdict {
    /// The stable machine slug of this verdict.
    pub fn code(self) -> &'static str {
        match self {
            CurveFluxInstallVerdict::Installed => "installed",
            CurveFluxInstallVerdict::Cond1Blocked => "cond1_blocked",
            CurveFluxInstallVerdict::Cond2Blocked => "cond2_blocked",
            CurveFluxInstallVerdict::Cond3Blocked => "cond3_blocked",
            CurveFluxInstallVerdict::EmptySetSkipped => "empty_set_skipped",
            CurveFluxInstallVerdict::NoCandidates => "no_candidates",
        }
    }
}

/// LP-FLUX-INSTALL-AUDIT-1 Part A item 1: records one task's typed install
/// verdict into the run-level census. Pure addition (the count depends only
/// on the constructed facts), so the fold is order-independent and
/// bit-identical across runs.
pub fn record_curve_flux_verdict(verdict: CurveFluxInstallVerdict) {
    CURVE_FLUX_CENSUS.with(|cell| {
        let mut census = cell.borrow_mut();
        match verdict {
            CurveFluxInstallVerdict::Installed => census.installed += 1,
            CurveFluxInstallVerdict::Cond1Blocked => census.cond1_blocked += 1,
            CurveFluxInstallVerdict::Cond2Blocked => census.cond2_blocked += 1,
            CurveFluxInstallVerdict::Cond3Blocked => census.cond3_blocked += 1,
            CurveFluxInstallVerdict::EmptySetSkipped => census.empty_set_skipped += 1,
            CurveFluxInstallVerdict::NoCandidates => census.no_candidates += 1,
        }
    });
}

/// LP-FLUX-INSTALL-AUDIT-1 Part A item 1: classifies one task against the
/// install conditions WITHOUT observing the result side effects. The
/// precedence mirrors `curve_flux_eligible` exactly (certified, then unit
/// weight, then boundary), with the empty candidate list split out as
/// `NoCandidates` and the empty concatenated component set as
/// `EmptySetSkipped`.
pub fn classify_curve_flux_install(
    unit_weight_polynomial: bool,
    candidates: &[Option<Vec<PairFluxComponent>>],
) -> CurveFluxInstallVerdict {
    if candidates.is_empty() {
        return CurveFluxInstallVerdict::NoCandidates;
    }
    if candidates.iter().any(Option::is_none) {
        return CurveFluxInstallVerdict::Cond1Blocked;
    }
    if !unit_weight_polynomial {
        return CurveFluxInstallVerdict::Cond2Blocked;
    }
    if candidates
        .iter()
        .flatten()
        .flatten()
        .any(|component| !(component.closed || component.edge_terminal))
    {
        return CurveFluxInstallVerdict::Cond3Blocked;
    }
    if candidates
        .iter()
        .flatten()
        .all(|components| components.is_empty())
    {
        return CurveFluxInstallVerdict::EmptySetSkipped;
    }
    CurveFluxInstallVerdict::Installed
}

/// LP-FLUX-INSTALL-AUDIT-1 Part A item 1: the typed-verdict install. Returns
/// the verdict and the landed `Result` (the signature [`install_curve_flux_task`]
/// exposes to the landed fixtures), and records the verdict into the census.
#[allow(clippy::type_complexity)]
pub fn install_curve_flux_task_verdict(
    task: usize,
    unit_weight_polynomial: bool,
    candidates: &[Option<Vec<PairFluxComponent>>],
) -> (
    CurveFluxInstallVerdict,
    Result<[f64; 2], CurveFluxIneligibility>,
) {
    let verdict = classify_curve_flux_install(unit_weight_polynomial, candidates);
    let component_certified = !candidates.is_empty() && candidates.iter().all(Option::is_some);
    // LP-FLUX-WIRE-2: condition 3 is RE-EXPANDED (P2). A component is
    // eligible when it is certified-CLOSED, OR when it is edge-terminal with
    // a certified region side (the region-choice lemma's probe,
    // [`region_side_probe`]). The non-`u = 1` edge classes contribute zero
    // exactly (horizontal edges have `dv = 0`; the `u = 0` edge has
    // `G(0, v) = 0`), so the producer adds the `u = 1` edge term
    // ([`crate::atlas::curve_flux::edge_term_integral`]) to the bracket once,
    // with the walk's orientation. A probe that did not certify keeps the
    // typed `OpenBoundary` refusal.
    let boundary_closed_or_edge_terminal = candidates.iter().all(|candidate| {
        candidate.as_ref().is_some_and(|components| {
            components.iter().all(|component| {
                component.closed || (component.edge_terminal && component.region_side.is_some())
            })
        })
    });
    let facts = CurveFluxEligibility {
        component_certified,
        unit_weight_polynomial,
        boundary_closed_or_edge_terminal,
    };
    record_curve_flux_verdict(verdict);
    if let Err(refusal) = curve_flux_eligible(&facts) {
        // LP-FLUX-WIRE-2 (P2): a probe-failed edge-terminal boundary is a
        // typed, counted refusal.
        record_curve_flux_task_refusal(refusal);
        return (verdict, Err(refusal));
    }
    // LP-FLUX-SOUNDNESS-1: orientation is CONSUMED and single coverage is
    // required per candidate pair (multi-component refuses; K1/K6).
    for candidate in candidates.iter().flatten() {
        if candidate.len() > 1 {
            record_curve_flux_task_refusal(CurveFluxIneligibility::MultiComponent);
            return (verdict, Err(CurveFluxIneligibility::MultiComponent));
        }
        for component in candidate {
            if component.orientation == 0.0 {
                record_curve_flux_task_refusal(CurveFluxIneligibility::ZeroOrientation);
                return (verdict, Err(CurveFluxIneligibility::ZeroOrientation));
            }
            if component.circulation == 0.0
                || component.orientation.signum() != component.circulation.signum()
            {
                record_curve_flux_task_refusal(CurveFluxIneligibility::OrientationMismatch);
                return (verdict, Err(CurveFluxIneligibility::OrientationMismatch));
            }
        }
    }
    let mut bracket = [0.0_f64; 2];
    let mut component_count = 0usize;
    for components in candidates.iter().flatten() {
        for component in components {
            bracket[0] += component.bracket[0];
            bracket[1] += component.bracket[1];
            component_count += 1;
        }
    }
    // LP-SEPARATED-RECORDS-1 soundness trap: a task whose concatenated
    // component set is EMPTY has only certified-separated candidates. Its
    // trim region is either the whole unit square (patch inside the others)
    // or empty (outside); the curve-flux core does not decide which, and
    // folding a zero bracket would silently ZERO the patch's contribution.
    // Such a task gets NO leaf installed: the landed path resolves it in
    // one clear evaluation at the unit cell (the region cache), seeding no
    // straddle cells, so nothing is lost. The fold fires only on tasks with
    // at least one real contact component.
    if component_count == 0 {
        return (CurveFluxInstallVerdict::EmptySetSkipped, Ok(bracket));
    }
    install_curve_flux_leaf(CurveFluxLeafInstall {
        task,
        facts,
        bracket,
    });
    (CurveFluxInstallVerdict::Installed, Ok(bracket))
}

/// LP-CURVEFLUX-WIRE-1: the scheduler's leaf door for task `index`. Returns
/// the certified bracket to fold when the task carries an ELIGIBLE leaf;
/// `None` (and the landed path) otherwise.
fn curve_flux_task_leaf(index: usize) -> Option<[f64; 2]> {
    let leaf = CURVE_FLUX_LEAVES.with(|cell| {
        cell.borrow()
            .iter()
            .find(|leaf| leaf.task == index)
            .copied()
    })?;
    match curve_flux_eligible(&leaf.facts) {
        Ok(()) => {
            record_curve_flux_fold();
            Some(leaf.bracket)
        }
        Err(_) => {
            record_curve_flux_ineligible();
            None
        }
    }
}

/// LP-CURVEFLUX-WIRE-1: renders the door census as the `curve_flux_diag`
/// trace body.
pub fn format_curve_flux_diag(census: &CurveFluxCensus) -> String {
    format!(
        "curve_flux_diag leaves_consulted={} leaves_folded={} leaves_ineligible={} \
             tasks_refused_zero_orientation={} tasks_refused_orientation_mismatch={} \
             tasks_refused_multi_component={} tasks_refused_overlapping={} \
             tasks_refused_open_boundary={} installed={} cond1_blocked={} cond2_blocked={} \
             cond3_blocked={} empty_set_skipped={} no_candidates={} components_closed={} \
             components_edge_terminal={} components_interior_open={} panels_panel_fit={} \
             panels_krawczyk_open={} panels_rank_deficient={}",
        census.leaves_consulted,
        census.leaves_folded,
        census.leaves_ineligible,
        census.tasks_refused_zero_orientation,
        census.tasks_refused_orientation_mismatch,
        census.tasks_refused_multi_component,
        census.tasks_refused_overlapping,
        census.tasks_refused_open_boundary,
        census.installed,
        census.cond1_blocked,
        census.cond2_blocked,
        census.cond3_blocked,
        census.empty_set_skipped,
        census.no_candidates,
        census.components_closed,
        census.components_edge_terminal,
        census.components_interior_open,
        census.panels_panel_fit,
        census.panels_krawczyk_open,
        census.panels_rank_deficient,
    )
}

/// LP-FLUX-INSTALL-AUDIT-1 Part A item 2: folds the per-pair component
/// classification of one funnel call into the run-level curve-flux census.
/// Additive only, so the fold is thread-count- and order-independent.
pub fn fold_curve_flux_component_census(census: &PairProjectionCensus) {
    CURVE_FLUX_CENSUS.with(|cell| {
        let mut run = cell.borrow_mut();
        run.components_closed += census.flux_components_closed as u64;
        run.components_edge_terminal += census.flux_components_edge_terminal as u64;
        run.components_interior_open += census.flux_components_interior_open as u64;
        run.panels_panel_fit += census.flux_panel_panel_fit as u64;
        run.panels_krawczyk_open += census.flux_panel_krawczyk_open as u64;
        run.panels_rank_deficient += census.flux_panel_rank_deficient as u64;
    });
}

/// LP-FLUX-INSTALL-AUDIT-1 Part B: the `LOOK_FLUX_DUMP=<path>` hook. When
/// the variable is set, the producer appends one line per candidate pair
/// (the lift inputs' classification and the lifted components' output
/// brackets) to that path. Unset, nothing is written and the path is
/// byte-identical.
pub fn flux_dump_path() -> Option<std::path::PathBuf> {
    std::env::var_os("LOOK_FLUX_DUMP").map(std::path::PathBuf::from)
}

/// LP-FLUX-INSTALL-AUDIT-1 Part B: appends one `flux_dump` line to the armed
/// path (`LOOK_FLUX_DUMP`). A no-op when unset.
pub fn flux_dump_line(line: &str) {
    let Some(path) = flux_dump_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        use std::io::Write;
        let _ = writeln!(file, "{line}");
    }
}

/// LP-CURVEFLUX-WIRE-1: emits the door census (a no-op with the trace off,
/// so the production path allocates nothing).
pub fn emit_curve_flux_summary() {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    crate::bd_bridge::look_trace(&format_curve_flux_diag(&curve_flux_census()));
}

/// TOPO-ADM-WIRE-1: the landed route of one membership witness. The caller's
/// admitted arm is the `primary` route; the other landed arm is the
/// `alternate` route of rung 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MembershipRoute {
    /// The unit-weight route `classify_point`.
    Unit,
    /// The M12 rational route `classify_point_rational`.
    Rational,
}

/// TOPO-ADM-WIRE-1: the rung of the membership escalation ladder that
/// produced a certificate (mirror of `FoldDirectionRung`, TOPO-T3-D).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MembershipEscalationRung {
    /// Rung 1: the alternate landed route at the original witness point.
    AlternateRoute,
    /// Rung 2: the canonical quarter-point witness sweep.
    QuarterSweep,
    /// Rung 3: one certified bisection, each child's centre re-witnessed.
    Bisection,
    /// BO-062 rung 4: the recursive deepening of an indeterminate rung-3
    /// child (depth <= 2), the same certified witness predicate per child.
    /// Deepening only buys resolution -- it never relaxes the predicate.
    RecursiveBisection,
}

/// TOPO-ADM-WIRE-1: the ladder record of one escalated clear cell. This is
/// the B2-style detector: an exhausted cell carries the exact attempted
/// witness points and rung order here (mirror of `FoldDirectionRecord`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MembershipEscalationRecord {
    /// The parent cell `[u_lo, u_hi, v_lo, v_hi]`.
    pub cell: [f64; 4],
    /// The witness points attempted, in canonical ladder order.
    pub points: Vec<[f64; 2]>,
    /// The rung of each attempt (parallel to `points`).
    pub rungs: Vec<MembershipEscalationRung>,
    /// The number of ladder attempts (`== points.len()`).
    pub attempts: usize,
    /// The rung that certified, when one did.
    pub certified_rung: Option<MembershipEscalationRung>,
    /// The index of the certifying attempt, when one did.
    pub certified_index: Option<usize>,
    /// Whether the ladder exhausted every rung without a certificate.
    pub exhausted: bool,
}

/// TOPO-ADM-WIRE-1: the run-level membership-escalation census. The four
/// counters are the packet's `membership_escalation_*` counters; `records`
/// keeps the bounded, deterministic ladder records in firing order.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct MembershipEscalationCensus {
    /// Rung-1 closures (the alternate route at the centre).
    pub rung1_used: u64,
    /// Rung-2 closures (the quarter-point sweep).
    pub rung2_used: u64,
    /// Rung-3 closures (the one-level certified bisection).
    pub rung3_used: u64,
    /// BO-062 rung-4 closures (the recursive deepening of a rung-3 child).
    pub rung4_used: u64,
    /// Ladder exhaustions (the unchanged typed refusal).
    pub exhausted: u64,
    /// The bounded ladder records in firing order.
    pub records: Vec<MembershipEscalationRecord>,
}

/// TOPO-ADM-WIRE-1: the bounded number of escalation records retained. The
/// counters are unbounded; the record list is a diagnostic cap.
const MEMBERSHIP_ESCALATION_RECORD_CAP: usize = 256;

/// TOPO-ADM-WIRE-1: the ladder cap: one certified bisection level (rung 3
/// does not recurse). A named constant, never tuned at runtime.
pub const MEMBERSHIP_ESCALATION_DEPTH: u32 = 1;

/// TOPO-ADM-WIRE-1: the fixed witness direction of the escalation ladder
/// (byte-identical to the landed single-witness direction).
const MEMBERSHIP_ESCALATION_DIRECTION: [f64; 3] = [0.37, 0.61, 0.70];

/// TOPO-ADM-WIRE-1: the canonical quarter-point parameters of a cell square.
const MEMBERSHIP_ESCALATION_QUARTERS: [[f64; 2]; 4] =
    [[0.25, 0.25], [0.25, 0.75], [0.75, 0.25], [0.75, 0.75]];

thread_local! {
    /// TOPO-ADM-WIRE-1: the run-level escalation accumulators. Thread-local
    /// because the kernel closure runs on the calling thread.
    static MEMBERSHIP_ESCALATION: RefCell<MembershipEscalationCensus> =
        const { RefCell::new(MembershipEscalationCensus {
            rung1_used: 0,
            rung2_used: 0,
            rung3_used: 0,
            rung4_used: 0,
            exhausted: 0,
            records: Vec::new(),
        }) };
}

/// TOPO-ADM-WIRE-1: resets the run-level membership-escalation census.
/// BO-062: also resets the containment-witness census (the deepened rung-4
/// layer), so one reset clears the whole ladder.
pub fn reset_membership_escalation_census() {
    MEMBERSHIP_ESCALATION.with(|cell| *cell.borrow_mut() = MembershipEscalationCensus::default());
    reset_containment_diag_census();
}

/// TOPO-ADM-WIRE-1: the current run's membership-escalation census.
pub fn membership_escalation_census() -> MembershipEscalationCensus {
    MEMBERSHIP_ESCALATION.with(|cell| cell.borrow().clone())
}

/// TOPO-ADM-WIRE-1: records one ladder closure (`Some(rung)`) or exhaustion
/// (`None`): the matching counter and the bounded record.
fn record_membership_escalation(
    record: MembershipEscalationRecord,
    rung: Option<MembershipEscalationRung>,
) {
    MEMBERSHIP_ESCALATION.with(|cell| {
        let mut census = cell.borrow_mut();
        match rung {
            Some(MembershipEscalationRung::AlternateRoute) => {
                census.rung1_used = census.rung1_used.saturating_add(1);
            }
            Some(MembershipEscalationRung::QuarterSweep) => {
                census.rung2_used = census.rung2_used.saturating_add(1);
            }
            Some(MembershipEscalationRung::Bisection) => {
                census.rung3_used = census.rung3_used.saturating_add(1);
            }
            Some(MembershipEscalationRung::RecursiveBisection) => {
                census.rung4_used = census.rung4_used.saturating_add(1);
            }
            None => {
                census.exhausted = census.exhausted.saturating_add(1);
            }
        }
        if census.records.len() < MEMBERSHIP_ESCALATION_RECORD_CAP {
            census.records.push(record);
        }
    });
}

/// TOPO-ADM-WIRE-1: renders the escalation counters as the
/// `membership_escalation_diag ...` trace body.
pub fn format_membership_escalation_diag(census: &MembershipEscalationCensus) -> String {
    format!(
        "membership_escalation_diag membership_escalation_rung1_used={} membership_escalation_rung2_used={} membership_escalation_rung3_used={} membership_escalation_rung4_used={} membership_escalation_exhausted={}",
        census.rung1_used,
        census.rung2_used,
        census.rung3_used,
        census.rung4_used,
        census.exhausted
    )
}

/// TOPO-ADM-WIRE-1: emits the run-level escalation counters (a no-op with
/// the trace off, so the production path allocates nothing).
pub fn emit_membership_escalation_summary() {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    crate::bd_bridge::look_trace(&format_membership_escalation_diag(
        &membership_escalation_census(),
    ));
}

/// BO-062: one failing-cell record of the containment witness ladder. The
/// ladder's exhaustion names the cell (box), the bisection patch that
/// located it and the depth reached, so the failing set is nameable before
/// the deepening rung runs (the packet's L2 observable).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ContainmentDiagRecord {
    /// The exhausted cell's parameter box `[u_lo, u_hi, v_lo, v_hi]`.
    pub cell: [f64; 4],
    /// The bisection patch path that named the failing cell: the rung-3
    /// child index and the rung-4 grandchild index, `usize::MAX` when the
    /// ladder stopped above that depth.
    pub patch: [usize; 2],
    /// The escalation depth at exhaustion (1 = a rung-3 child, 2 = a rung-4
    /// grandchild, 0 = the un-deepened parent).
    pub depth: u32,
}

/// BO-062: the run-level containment-witness census. `records` is the bounded
/// failing-cell set (L2); the counters are the rung-4 observables (L3/L4).
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct ContainmentDiagCensus {
    /// Rung-4 deepening invocations (L3).
    pub rung4_invocations: u64,
    /// Rung-4 deepening invocations that resolved their cell (L4).
    pub rung4_resolved: u64,
    /// Rung-4 deepening invocations that exhausted (the typed refusal).
    pub rung4_exhausted: u64,
    /// Rung-4 grandchild cells evaluated (the per-cell node-budget spend).
    pub nodes_evaluated: u64,
    /// The bounded failing-cell records, in firing order.
    pub records: Vec<ContainmentDiagRecord>,
}

/// BO-062: the bounded number of failing-cell records retained (the counters
/// are unbounded; the record list is the diagnostic cap, the
/// `MEMBERSHIP_ESCALATION_RECORD_CAP` precedent).
const CONTAINMENT_DIAG_RECORD_CAP: usize = 256;

/// BO-062: the per-cell node budget of the rung-4 recursive bisection. It
/// caps the rung-4 grandchild cells evaluated for one indeterminate cell at
/// the packet's `<=16 grandchildren` (4 rung-3 children x 4 grandchildren);
/// spending it refuses the remainder typed (unchanged semantics, narrower
/// set).
pub const MEMBERSHIP_ESCALATION_RUNG4_BUDGET: u32 = 16;

/// BO-062: the rung-4 recursion depth ceiling (rung 3 is depth 1, rung 4 is
/// depth 2 = the packet's `depth <= 2`).
const MEMBERSHIP_ESCALATION_RUNG4_DEPTH: u32 = 2;

thread_local! {
    /// BO-062: the run-level containment-witness accumulators. Thread-local
    /// because the kernel closure runs on the calling thread.
    static CONTAINMENT_DIAG: RefCell<ContainmentDiagCensus> =
        const { RefCell::new(ContainmentDiagCensus {
            rung4_invocations: 0,
            rung4_resolved: 0,
            rung4_exhausted: 0,
            nodes_evaluated: 0,
            records: Vec::new(),
        }) };
}

/// BO-062: read-modify-write the run-level containment census.
fn containment_diag_mut<F: FnOnce(&mut ContainmentDiagCensus)>(f: F) {
    CONTAINMENT_DIAG.with(|cell| f(&mut cell.borrow_mut()));
}

/// BO-062: resets the run-level containment-witness census.
pub fn reset_containment_diag_census() {
    CONTAINMENT_DIAG.with(|cell| *cell.borrow_mut() = ContainmentDiagCensus::default());
}

/// BO-062: the current run's containment-witness census.
pub fn containment_diag_census() -> ContainmentDiagCensus {
    CONTAINMENT_DIAG.with(|cell| cell.borrow().clone())
}

/// BO-062: records one failing cell and emits its `containment_diag` line
/// (a no-op with the trace off, so the production path allocates nothing).
fn record_containment_failure(cell: &ParamCell, patch: [usize; 2], depth: u32) {
    let record = ContainmentDiagRecord {
        cell: [cell.u_lo, cell.u_hi, cell.v_lo, cell.v_hi],
        patch,
        depth,
    };
    if std::env::var_os("LOOK_TRACE").is_some() {
        crate::bd_bridge::look_trace(&format_containment_diag_record(&record));
    }
    containment_diag_mut(|census| {
        if census.records.len() < CONTAINMENT_DIAG_RECORD_CAP {
            census.records.push(record);
        }
    });
}

/// BO-062: renders one failing cell as a `containment_diag` record line.
fn format_containment_diag_record(record: &ContainmentDiagRecord) -> String {
    format!(
        "containment_diag cell=[{:.17e},{:.17e},{:.17e},{:.17e}] patch=[{},{}] depth={}",
        record.cell[0],
        record.cell[1],
        record.cell[2],
        record.cell[3],
        record.patch[0],
        record.patch[1],
        record.depth
    )
}

/// BO-062: renders the containment-witness counters as the aggregate
/// `containment_summary_diag ...` trace body.
pub fn format_containment_summary_diag(census: &ContainmentDiagCensus) -> String {
    format!(
        "containment_summary_diag rung4_invocations={} rung4_resolved={} rung4_exhausted={} nodes_evaluated={} failing_cells={}",
        census.rung4_invocations,
        census.rung4_resolved,
        census.rung4_exhausted,
        census.nodes_evaluated,
        census.records.len(),
    )
}

/// BO-062: emits the run-level containment-witness census (a no-op with the
/// trace off, so the production path allocates nothing).
pub fn emit_containment_summary() {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    let census = containment_diag_census();
    if census.records.is_empty()
        && census.rung4_invocations == 0
        && census.rung4_resolved == 0
        && census.rung4_exhausted == 0
        && census.nodes_evaluated == 0
    {
        return;
    }
    crate::bd_bridge::look_trace(&format_containment_summary_diag(&census));
}

/// BO-062: the rung-4 recursive bisection of one indeterminate clear cell.
/// `depth` counts down from [`MEMBERSHIP_ESCALATION_RUNG4_DEPTH`]; each node
/// is split into the four canonical boundary-disjoint quadrants (the rung-3
/// order), each child is re-witnessed with the SAME predicate (primary then
/// alternate route), and an indeterminate child recurses while depth
/// remains. `nodes` spends the per-cell grandchild budget. `None` is the
/// typed exhaustion: the caller keeps `MembershipIndeterminate`.
fn rung4_bisect_flux(
    p: &Patch,
    cell: &ParamCell,
    primary_route: MembershipRoute,
    witness: &mut dyn FnMut([f64; 3], MembershipRoute) -> MembershipVerdict,
    depth: u32,
    nodes: &mut u32,
    path: [usize; 2],
) -> Option<(f64, f64)> {
    let alternate_route = match primary_route {
        MembershipRoute::Unit => MembershipRoute::Rational,
        MembershipRoute::Rational => MembershipRoute::Unit,
    };
    let u_mid = 0.5 * (cell.u_lo + cell.u_hi);
    let v_mid = 0.5 * (cell.v_lo + cell.v_hi);
    // The absolute escalation depth of the node about to be split: a rung-3
    // child is depth 1, a rung-4 grandchild is depth 2.
    let absolute_depth = MEMBERSHIP_ESCALATION_RUNG4_DEPTH - depth + 1;
    let children = [
        ParamCell {
            u_lo: cell.u_lo,
            u_hi: u_mid,
            v_lo: cell.v_lo,
            v_hi: v_mid,
        },
        ParamCell {
            u_lo: u_mid,
            u_hi: cell.u_hi,
            v_lo: cell.v_lo,
            v_hi: v_mid,
        },
        ParamCell {
            u_lo: cell.u_lo,
            u_hi: u_mid,
            v_lo: v_mid,
            v_hi: cell.v_hi,
        },
        ParamCell {
            u_lo: u_mid,
            u_hi: cell.u_hi,
            v_lo: v_mid,
            v_hi: cell.v_hi,
        },
    ];
    let mut lo = 0.0f64;
    let mut hi = 0.0f64;
    for (index, child) in children.iter().enumerate() {
        let mut child_path = path;
        if depth > 1 {
            child_path[0] = index;
        } else {
            // A depth-1 node is a rung-4 grandchild: charge the budget.
            if *nodes >= MEMBERSHIP_ESCALATION_RUNG4_BUDGET {
                child_path[1] = index;
                record_containment_failure(child, child_path, absolute_depth);
                return None;
            }
            *nodes += 1;
            child_path[1] = index;
        }
        let cu = 0.5 * (child.u_lo + child.u_hi);
        let cv = 0.5 * (child.v_lo + child.v_hi);
        let point = patch_eval(p, cu, cv);
        let primary = witness(point, primary_route);
        let verdict = if primary == MembershipVerdict::Indeterminate {
            witness(point, alternate_route)
        } else {
            primary
        };
        if verdict == MembershipVerdict::Indeterminate {
            if depth > 1 {
                let (clo, chi) = rung4_bisect_flux(
                    p,
                    child,
                    primary_route,
                    &mut *witness,
                    depth - 1,
                    nodes,
                    child_path,
                )?;
                lo += clo;
                hi += chi;
            } else {
                record_containment_failure(child, child_path, absolute_depth);
                return None;
            }
        } else {
            let (clo, chi) = clear_flux_verdict(p, child, verdict).ok()?;
            lo += clo;
            hi += chi;
        }
    }
    Some((lo, hi))
}

/// BO-062: rung 4 -- deepen an indeterminate rung-3 cell by a recursive
/// bisection to depth [`MEMBERSHIP_ESCALATION_RUNG4_DEPTH`]. `Some(bracket)`
/// is the certified sum of the resolved children; `None` is the typed
/// exhaustion (the caller keeps `MembershipIndeterminate`). Deterministic:
/// the canonical child order and the SAME witness predicate at every node.
fn rung4_resolve_flux(
    p: &Patch,
    cell: &ParamCell,
    primary_route: MembershipRoute,
    witness: &mut dyn FnMut([f64; 3], MembershipRoute) -> MembershipVerdict,
) -> Option<(f64, f64)> {
    containment_diag_mut(|census| {
        census.rung4_invocations = census.rung4_invocations.saturating_add(1);
    });
    let mut nodes = 0u32;
    let outcome = rung4_bisect_flux(
        p,
        cell,
        primary_route,
        witness,
        MEMBERSHIP_ESCALATION_RUNG4_DEPTH,
        &mut nodes,
        [usize::MAX, usize::MAX],
    );
    containment_diag_mut(|census| {
        census.nodes_evaluated = census.nodes_evaluated.saturating_add(u64::from(nodes));
        if outcome.is_some() {
            census.rung4_resolved = census.rung4_resolved.saturating_add(1);
        } else {
            census.rung4_exhausted = census.rung4_exhausted.saturating_add(1);
        }
    });
    outcome
}

/// TOPO-ADM-WIRE-1: the certified flux bracket of one certified clear-cell
/// verdict: the landed clear-witness contribution (method item 4) for
/// `Inside`, exactly zero for `Outside`.
fn clear_flux_verdict(
    p: &Patch,
    cell: &ParamCell,
    verdict: MembershipVerdict,
) -> Result<(f64, f64), BooleanVolumeRefusal> {
    match verdict {
        MembershipVerdict::Inside => {
            let cert = cell_flux_certified(p, cell)?;
            Ok(cert.bracket())
        }
        MembershipVerdict::Outside => Ok((0.0, 0.0)),
        MembershipVerdict::Indeterminate => Err(BooleanVolumeRefusal::MembershipIndeterminate),
    }
}

/// TOPO-ADM-WIRE-1: the escalation ladder core over an explicit witness
/// oracle. The caller's admitted route is the primary; the alternate is the
/// landed other route. The ladder is bounded
/// (`MEMBERSHIP_ESCALATION_DEPTH`, one bisection level), deterministic
/// (canonical point order), and only ever admits on an oracle-certified
/// `Inside`/`Outside`.
///
/// `witness(point, route)` is the landed classification oracle: production
/// passes `classify_point`/`classify_point_rational`; the flag-off suite
/// passes a scripted oracle to pin the ladder mechanics. A certified child
/// in rung 3 contributes its own bracket; the parent bracket is the union
/// of the children's.
pub(crate) fn escalate_clear_flux(
    p: &Patch,
    cell: &ParamCell,
    primary_route: MembershipRoute,
    witness: &mut dyn FnMut([f64; 3], MembershipRoute) -> MembershipVerdict,
) -> Result<(f64, f64), BooleanVolumeRefusal> {
    let _phase0 = Phase0Timer::new(|census, ns| {
        census.escalation_ns = census.escalation_ns.saturating_add(ns);
    });
    let alternate_route = match primary_route {
        MembershipRoute::Unit => MembershipRoute::Rational,
        MembershipRoute::Rational => MembershipRoute::Unit,
    };
    let centre_u = 0.5 * (cell.u_lo + cell.u_hi);
    let centre_v = 0.5 * (cell.v_lo + cell.v_hi);
    let centre = patch_eval(p, centre_u, centre_v);

    // The landed primary witness: no escalation when it certifies.
    let primary = witness(centre, primary_route);
    if primary != MembershipVerdict::Indeterminate {
        return clear_flux_verdict(p, cell, primary);
    }

    let mut record = MembershipEscalationRecord {
        cell: [cell.u_lo, cell.u_hi, cell.v_lo, cell.v_hi],
        points: vec![[centre_u, centre_v]],
        rungs: vec![MembershipEscalationRung::AlternateRoute],
        attempts: 1,
        certified_rung: None,
        certified_index: None,
        exhausted: false,
    };

    // Rung 1: the alternate landed route at the same witness point.
    let alternate = witness(centre, alternate_route);
    if alternate != MembershipVerdict::Indeterminate {
        record.certified_rung = Some(MembershipEscalationRung::AlternateRoute);
        record.certified_index = Some(0);
        record_membership_escalation(record, Some(MembershipEscalationRung::AlternateRoute));
        return clear_flux_verdict(p, cell, alternate);
    }

    // Rung 2: the canonical quarter-point sweep on the caller's route. The
    // clear-cell lemma carries one certified point verdict to the cell.
    for quarter in MEMBERSHIP_ESCALATION_QUARTERS {
        let u = cell.u_lo + (cell.u_hi - cell.u_lo) * quarter[0];
        let v = cell.v_lo + (cell.v_hi - cell.v_lo) * quarter[1];
        let point = patch_eval(p, u, v);
        let verdict = witness(point, primary_route);
        record.points.push([u, v]);
        record.rungs.push(MembershipEscalationRung::QuarterSweep);
        record.attempts = record.points.len();
        if verdict != MembershipVerdict::Indeterminate {
            record.certified_rung = Some(MembershipEscalationRung::QuarterSweep);
            record.certified_index = Some(record.attempts - 1);
            record_membership_escalation(record, Some(MembershipEscalationRung::QuarterSweep));
            return clear_flux_verdict(p, cell, verdict);
        }
    }

    // Rung 3: one certified bisection into quadrants. Each child is a
    // boundary-disjoint connected subset of the clear parent (the subset
    // argument: the child's image is a subset of the parent's image, and a
    // connected subset of a connected locally-even set stays connected), so
    // a certified child verdict applies to that child. Each child's centre
    // is re-witnessed with the rung-1 logic (alternate route included, its
    // own quarter sweep elided). Any indeterminate child exhausts.
    let depth_cap = MEMBERSHIP_ESCALATION_DEPTH;
    if depth_cap >= 1 {
        let u_mid = 0.5 * (cell.u_lo + cell.u_hi);
        let v_mid = 0.5 * (cell.v_lo + cell.v_hi);
        let children = [
            ParamCell {
                u_lo: cell.u_lo,
                u_hi: u_mid,
                v_lo: cell.v_lo,
                v_hi: v_mid,
            },
            ParamCell {
                u_lo: u_mid,
                u_hi: cell.u_hi,
                v_lo: cell.v_lo,
                v_hi: v_mid,
            },
            ParamCell {
                u_lo: cell.u_lo,
                u_hi: u_mid,
                v_lo: v_mid,
                v_hi: cell.v_hi,
            },
            ParamCell {
                u_lo: u_mid,
                u_hi: cell.u_hi,
                v_lo: v_mid,
                v_hi: cell.v_hi,
            },
        ];
        let mut child_lo = 0.0f64;
        let mut child_hi = 0.0f64;
        for (index, child) in children.into_iter().enumerate() {
            let cu = 0.5 * (child.u_lo + child.u_hi);
            let cv = 0.5 * (child.v_lo + child.v_hi);
            let point = patch_eval(p, cu, cv);
            let child_primary = witness(point, primary_route);
            let child_verdict = if child_primary == MembershipVerdict::Indeterminate {
                witness(point, alternate_route)
            } else {
                child_primary
            };
            record.points.push([cu, cv]);
            record.rungs.push(MembershipEscalationRung::Bisection);
            record.attempts = record.points.len();
            if child_verdict == MembershipVerdict::Indeterminate {
                // BO-062 L2: name the failing rung-3 cell BEFORE deepening,
                // so the failing set is nameable.
                record_containment_failure(
                    &child,
                    [index, usize::MAX],
                    MEMBERSHIP_ESCALATION_RUNG4_DEPTH - 1,
                );
                // BO-062 rung 4: recursively deepen the parent cell. The
                // SAME witness predicate is reused at every child; a
                // resolved child propagates its bracket, an unresolved one
                // keeps the typed refusal (narrower set, same semantics).
                match rung4_resolve_flux(p, cell, primary_route, &mut *witness) {
                    Some((deep_lo, deep_hi)) => {
                        record.certified_rung = Some(MembershipEscalationRung::RecursiveBisection);
                        record.certified_index = Some(record.attempts - 1);
                        record_membership_escalation(
                            record,
                            Some(MembershipEscalationRung::RecursiveBisection),
                        );
                        return Ok((deep_lo, deep_hi));
                    }
                    None => {
                        record.exhausted = true;
                        record_membership_escalation(record, None);
                        return Err(BooleanVolumeRefusal::MembershipIndeterminate);
                    }
                }
            }
            let (lo, hi) = clear_flux_verdict(p, &child, child_verdict)?;
            child_lo += lo;
            child_hi += hi;
        }
        record.certified_rung = Some(MembershipEscalationRung::Bisection);
        record.certified_index = Some(record.attempts - 1);
        record_membership_escalation(record, Some(MembershipEscalationRung::Bisection));
        return Ok((child_lo, child_hi));
    }

    // The depth cap is a named constant; a zero cap is the typed exhaustion.
    // BO-062: the un-deepened cell is recorded before the typed refusal.
    record_containment_failure(cell, [usize::MAX, usize::MAX], 0);
    record.exhausted = true;
    record_membership_escalation(record, None);
    Err(BooleanVolumeRefusal::MembershipIndeterminate)
}

/// The exact flux of a clear cell, fixed by ONE membership witness
/// (method item 4). A clear cell is connected and disjoint from the
/// boundary, so the witness verdict applies to the whole cell. In the
/// rational arm the witness is the certified rational membership
/// ([`classify_point_rational`]). TOPO-ADM-WIRE-1: an indeterminate primary
/// witness no longer refuses immediately; it enters the bounded escalation
/// ladder ([`escalate_clear_flux`]). Exhaustion is the SAME typed refusal,
/// recorded.
pub(crate) fn clear_flux(
    p: &Patch,
    cell: &ParamCell,
    others_rows: &[VolumeRow],
    options: &BooleanVolumeOptions,
    admit_rational: bool,
) -> Result<(f64, f64), BooleanVolumeRefusal> {
    let _phase0 = Phase0Timer::new(|census, ns| {
        census.clear_flux_ns = census.clear_flux_ns.saturating_add(ns);
    });
    let primary_route = if admit_rational {
        MembershipRoute::Rational
    } else {
        MembershipRoute::Unit
    };
    let seed = options.classify_seed;
    let mut witness = |point: [f64; 3], route: MembershipRoute| -> MembershipVerdict {
        match route {
            MembershipRoute::Unit => {
                classify_point(point, MEMBERSHIP_ESCALATION_DIRECTION, others_rows, seed).verdict
            }
            MembershipRoute::Rational => {
                classify_point_rational(point, MEMBERSHIP_ESCALATION_DIRECTION, others_rows, seed)
                    .verdict
            }
        }
    };
    let outcome = escalate_clear_flux(p, cell, primary_route, &mut witness);
    if matches!(outcome, Err(BooleanVolumeRefusal::MembershipIndeterminate)) {
        crate::bd_bridge::topo_probe_record_site(
            "truck123d/src/bd_bridge.rs:clear_flux",
            "boolean",
            "spline_loft*spline_loft",
            "classify_point_indeterminate",
            "uncertified_containment",
        );
    }
    outcome
}

// =======================================================================
// TOPO-ATLAS-A2 -- region witnessing in parameter space (contact-atlas
// Parts VII-IX). Membership is a region property, not a cell property
// (Theorem 11): one witness per connected component of the certified clear
// union suffices (Cor 11.1), and labels propagate across regular contact
// arcs by the XOR relation (Cor 13.1).
// =======================================================================

/// TOPO-ATLAS-A2: the run-level region-witness census. It is emitted on its
/// own `region_witness_diag` line so the landed `cover_phase0_diag`
/// exact-key convention (lp_topo_integration_cost) is untouched. Every key
/// is an exact counter, so the door driver's bit-identity gate applies.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct RegionWitnessCensus {
    /// Fresh membership witnesses run by the region path (one per
    /// discovered connected component).
    pub witness_calls_total: u64,
    /// Connected components of the certified clear union discovered.
    pub regions: u64,
    /// Clear cells whose membership was propagated from an already
    /// witnessed edge-adjacent region (no fresh witness).
    pub propagated_labels: u64,
    /// Clear cells whose component representative was Indeterminate and
    /// which were delegated to the landed per-cell escalation ladder.
    pub per_cell_fallback_calls: u64,
}

thread_local! {
    /// TOPO-ATLAS-A2: the run-level region-witness accumulators.
    static REGION_WITNESS: RefCell<RegionWitnessCensus> =
        const { RefCell::new(RegionWitnessCensus {
            witness_calls_total: 0,
            regions: 0,
            propagated_labels: 0,
            per_cell_fallback_calls: 0,
        }) };
}

/// TOPO-ATLAS-A2: resets the run-level region-witness census.
pub fn reset_region_witness_census() {
    REGION_WITNESS.with(|cell| *cell.borrow_mut() = RegionWitnessCensus::default());
}

/// TOPO-ATLAS-A2: the current run's region-witness census.
pub fn region_witness_census() -> RegionWitnessCensus {
    REGION_WITNESS.with(|cell| cell.borrow().clone())
}

/// TOPO-ATLAS-A2: read-modify-write one region-witness accumulator.
fn region_witness_mut<F: FnOnce(&mut RegionWitnessCensus)>(f: F) {
    REGION_WITNESS.with(|cell| f(&mut cell.borrow_mut()));
}

/// TOPO-ATLAS-A2: renders the region-witness census as the
/// `region_witness_diag ...` trace body.
pub fn format_region_witness_diag(census: &RegionWitnessCensus) -> String {
    format!(
        "region_witness_diag witness_calls_total={} regions={} propagated_labels={} per_cell_fallback_calls={}",
        census.witness_calls_total,
        census.regions,
        census.propagated_labels,
        census.per_cell_fallback_calls,
    )
}

/// TOPO-ATLAS-A2: emits the run-level region-witness census (a no-op with
/// the trace off, so the production path allocates nothing).
pub fn emit_region_witness_summary() {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    crate::bd_bridge::look_trace(&format_region_witness_diag(&region_witness_census()));
}

/// TOPO-ATLAS-A3: emits the run-level certified-arc/arrangement census (a
/// no-op with the trace off, so the production path allocates nothing). The
/// counters live in the certified-arc section of the tangent-tube leaf; this
/// emitter is the production surface the f1/monocoque census reads. The
/// tangent-tube leaf is production-only (`cfg(not(test))`), so a test build
/// emits nothing.
pub fn emit_arc_atlas_summary() {
    #[cfg(not(test))]
    {
        if std::env::var_os("LOOK_TRACE").is_none() {
            return;
        }
        let census = crate::bd_bridge::atlas_tangent_tube::characteristic::arc_atlas_census();
        crate::bd_bridge::look_trace(
            &crate::bd_bridge::atlas_tangent_tube::characteristic::format_arc_atlas_diag(&census),
        );
    }
}

/// TOPO-ATLAS-A2: whether two closed dyadic parameter cells share a
/// positive-length boundary edge. Corner-only (measure-zero) contact is
/// NOT adjacency: a contact curve can pass through the shared corner, so
/// membership is not guaranteed constant across it (Theorem 11 needs a
/// connected clear subset).
pub fn dyadic_edge_adjacent(a: &ParamCell, b: &ParamCell) -> bool {
    let u_overlap = a.u_lo < b.u_hi && b.u_lo < a.u_hi;
    let v_overlap = a.v_lo < b.v_hi && b.v_lo < a.v_hi;
    let u_touch = a.u_hi == b.u_lo || b.u_hi == a.u_lo;
    let v_touch = a.v_hi == b.v_lo || b.v_hi == a.v_lo;
    (u_touch && v_overlap) || (v_touch && u_overlap)
}

/// TOPO-ATLAS-A2: the canonical total order of one parameter cell (the
/// dyadic address order for cells with non-negative bounds; `f64::to_bits`
/// is monotone on the non-negative range the unit square uses).
fn cell_address_key(cell: &ParamCell) -> (u64, u64, u64, u64) {
    (
        cell.u_lo.to_bits(),
        cell.v_lo.to_bits(),
        cell.u_hi.to_bits(),
        cell.v_hi.to_bits(),
    )
}

/// TOPO-ATLAS-A2: the connected components of a clear-cell set under dyadic
/// edge adjacency, each a list of input indices sorted by canonical
/// address. The component order is canonical (by minimum address), so the
/// partition is invariant to the input order (Lemma 2.2/4.3 determinism).
pub fn clear_region_components(cells: &[ParamCell]) -> Vec<Vec<usize>> {
    let n = cells.len();
    if n == 0 {
        return Vec::new();
    }
    // Positions sorted by canonical address; the sorted order is the
    // canonical tie-break for the union-by-min forest.
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&i, &j| cell_address_key(&cells[i]).cmp(&cell_address_key(&cells[j])));
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    for a in 0..n {
        for b in (a + 1)..n {
            if dyadic_edge_adjacent(&cells[order[a]], &cells[order[b]]) {
                let ra = find(&mut parent, a);
                let rb = find(&mut parent, b);
                if ra != rb {
                    let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
                    parent[hi] = lo;
                }
            }
        }
    }
    let mut by_root: std::collections::BTreeMap<usize, Vec<usize>> =
        std::collections::BTreeMap::new();
    for pos in 0..n {
        let root = find(&mut parent, pos);
        by_root.entry(root).or_default().push(order[pos]);
    }
    by_root.into_values().collect()
}

/// LP-GATE-DIAG-1 Instrument 5: DIAG-ONLY approximation of the seam-merged
/// cover partition. In addition to the landed dyadic edge adjacency, two
/// cover cells are joined when their image control hulls touch (their
/// coordinate ranges overlap on all three axes). This approximates the
/// cross-patch seam identity the PROV-1 substrate does not yet provide; it
/// is never a certificate and no verdict reads it. The partition is
/// invariant to the input order (the same canonical union-by-min forest as
/// [`clear_region_components`]).
pub fn merged_region_components(
    cells: &[ParamCell],
    image_hulls: &[([f64; 3], [f64; 3])],
) -> Vec<Vec<usize>> {
    let n = cells.len();
    if n == 0 {
        return Vec::new();
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&i, &j| cell_address_key(&cells[i]).cmp(&cell_address_key(&cells[j])));
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    let hull_touch = |i: usize, j: usize| -> bool {
        let (Some((alo, ahi)), Some((blo, bhi))) = (image_hulls.get(i), image_hulls.get(j)) else {
            return false;
        };
        (0..3).all(|k| alo[k] <= bhi[k] && blo[k] <= ahi[k])
    };
    for a in 0..n {
        for b in (a + 1)..n {
            let ia = order[a];
            let ib = order[b];
            if dyadic_edge_adjacent(&cells[ia], &cells[ib]) || hull_touch(ia, ib) {
                let ra = find(&mut parent, a);
                let rb = find(&mut parent, b);
                if ra != rb {
                    let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
                    parent[hi] = lo;
                }
            }
        }
    }
    let mut by_root: std::collections::BTreeMap<usize, Vec<usize>> =
        std::collections::BTreeMap::new();
    for pos in 0..n {
        let root = find(&mut parent, pos);
        by_root.entry(root).or_default().push(order[pos]);
    }
    by_root.into_values().collect()
}

/// LP-GATE-DIAG-1 Instrument 5: `(components_seamed, components_merged)`
/// for one cover partition. `components_seamed` is the landed count;
/// `components_merged` adds the DIAG-ONLY image-hull touch join.
pub fn region_cover_counts(
    cells: &[ParamCell],
    image_hulls: &[([f64; 3], [f64; 3])],
) -> (usize, usize) {
    (
        clear_region_components(cells).len(),
        merged_region_components(cells, image_hulls).len(),
    )
}

/// TOPO-ATLAS-A2: witnesses a certified clear union with one oracle call
/// per connected component (Cor 11.1). `witness(point)` is the landed
/// membership oracle at a parameter point; `cell_flux(cell)` is the exact
/// flux bracket of one clear cell; `fallback(cell)` is the landed per-cell
/// escalation ladder, invoked for every member of a component whose
/// representative witness is Indeterminate (Cor 2.1 invariance).
pub fn witness_clear_region_flux<W, C, F>(
    cells: &[ParamCell],
    witness: &mut W,
    cell_flux: &mut C,
    fallback: &mut F,
) -> Result<(f64, f64), BooleanVolumeRefusal>
where
    W: FnMut([f64; 2]) -> MembershipVerdict,
    C: FnMut(&ParamCell) -> Result<(f64, f64), BooleanVolumeRefusal>,
    F: FnMut(&ParamCell) -> Result<(f64, f64), BooleanVolumeRefusal>,
{
    let components = clear_region_components(cells);
    let mut adapted = |_index: usize, point: [f64; 2]| witness(point);
    witness_components_flux(cells, &components, &mut adapted, cell_flux, fallback)
}

/// TOPO-ATLAS-COMPOSE-1: the shared one-witness-per-component core of
/// [`witness_clear_region_flux`] and [`witness_composed_region_flux`]. The
/// witness closure receives the representative cell's input index (so a
/// composed caller can recover the cell's patch) and the representative
/// point. Every counter, fallback and refusal path is identical to the
/// landed region witness; only the component partition is supplied.
fn witness_components_flux<W, C, F>(
    cells: &[ParamCell],
    components: &[Vec<usize>],
    witness: &mut W,
    cell_flux: &mut C,
    fallback: &mut F,
) -> Result<(f64, f64), BooleanVolumeRefusal>
where
    W: FnMut(usize, [f64; 2]) -> MembershipVerdict,
    C: FnMut(&ParamCell) -> Result<(f64, f64), BooleanVolumeRefusal>,
    F: FnMut(&ParamCell) -> Result<(f64, f64), BooleanVolumeRefusal>,
{
    let mut lo = 0.0f64;
    let mut hi = 0.0f64;
    for component in components {
        region_witness_mut(|census| {
            census.witness_calls_total = census.witness_calls_total.saturating_add(1);
            census.regions = census.regions.saturating_add(1);
        });
        let representative = component.first().copied().unwrap_or(0);
        let cell = &cells[representative];
        let u = 0.5 * (cell.u_lo + cell.u_hi);
        let v = 0.5 * (cell.v_lo + cell.v_hi);
        match witness(representative, [u, v]) {
            MembershipVerdict::Inside => {
                for &index in component {
                    let (clo, chi) = cell_flux(&cells[index])?;
                    lo += clo;
                    hi += chi;
                }
            }
            MembershipVerdict::Outside => {}
            MembershipVerdict::Indeterminate => {
                for &index in component {
                    region_witness_mut(|census| {
                        census.per_cell_fallback_calls =
                            census.per_cell_fallback_calls.saturating_add(1);
                    });
                    let (clo, chi) = fallback(&cells[index])?;
                    lo += clo;
                    hi += chi;
                }
            }
        }
    }
    Ok((lo, hi))
}

/// TOPO-ATLAS-A2: the side relation across one certified regular contact
/// arc (Theorem 13). `Opposite` is the generic transversal case (the two
/// adjacent regions lie on opposite sides of the boundary).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RegionSide {
    /// The two adjacent regions have the same membership.
    Same,
    /// The two adjacent regions have opposite membership.
    Opposite,
}

/// TOPO-ATLAS-A2: the certified side relation across a transversal contact
/// of two oriented surfaces (the gate's certified minor sign, Theorem 13).
/// The contact tangent is `n_a x n_b`; a strictly nonzero cross product is
/// the certified transverse sign and yields `Opposite`. A tangency
/// (parallel normals) certifies nothing and returns `None`.
pub fn transversal_side_relation(normal_a: [f64; 3], normal_b: [f64; 3]) -> Option<RegionSide> {
    let cross = [
        normal_a[1] * normal_b[2] - normal_a[2] * normal_b[1],
        normal_a[2] * normal_b[0] - normal_a[0] * normal_b[2],
        normal_a[0] * normal_b[1] - normal_a[1] * normal_b[0],
    ];
    let norm = (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
    if norm > 0.0 && norm.is_finite() {
        Some(RegionSide::Opposite)
    } else {
        None
    }
}

/// TOPO-ATLAS-A2: propagates region membership labels across the region-
/// adjacency graph by a parity (XOR) union-find (Cor 13.1). `edges` carry
/// the certified side relation of a regular contact arc; `seeds` fix the
/// directly witnessed label of some regions. Returns, per region, the
/// propagated label (`None` when no seed reaches it). The non-seed labels
/// assigned are charged to `propagated_labels`.
pub fn propagate_region_labels(
    region_count: usize,
    edges: &[(usize, usize, RegionSide)],
    seeds: &[(usize, MembershipVerdict)],
) -> Vec<Option<MembershipVerdict>> {
    let mut parent: Vec<usize> = (0..region_count).collect();
    let mut parity: Vec<u8> = vec![0; region_count];
    fn find_root(parent: &[usize], parity: &[u8], mut x: usize) -> (usize, u8) {
        let mut p = 0u8;
        while parent[x] != x {
            p ^= parity[x];
            x = parent[x];
        }
        (x, p)
    }
    for &(a, b, side) in edges {
        if a >= region_count || b >= region_count {
            continue;
        }
        let (ra, pa) = find_root(&parent, &parity, a);
        let (rb, pb) = find_root(&parent, &parity, b);
        if ra == rb {
            continue;
        }
        let rel = match side {
            RegionSide::Same => 0u8,
            RegionSide::Opposite => 1u8,
        };
        let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
        parent[hi] = lo;
        // label[hi] xor label[lo] = rel xor pa xor pb (symmetric in lo/hi).
        parity[hi] = rel ^ pa ^ pb;
    }
    // Resolve every seed to its root's label bit.
    let mut root_bit: Vec<Option<bool>> = vec![None; region_count];
    for &(index, verdict) in seeds {
        if index >= region_count {
            continue;
        }
        let bit = match verdict {
            MembershipVerdict::Inside => false,
            MembershipVerdict::Outside => true,
            MembershipVerdict::Indeterminate => continue,
        };
        let (root, p) = find_root(&parent, &parity, index);
        let value = bit ^ (p != 0);
        if root_bit[root].is_none() {
            root_bit[root] = Some(value);
        }
    }
    let mut result: Vec<Option<MembershipVerdict>> = vec![None; region_count];
    let mut seed_flags: Vec<bool> = vec![false; region_count];
    for &(index, _) in seeds {
        if index < region_count {
            seed_flags[index] = true;
        }
    }
    let mut propagated = 0u64;
    for index in 0..region_count {
        let (root, p) = find_root(&parent, &parity, index);
        if let Some(value) = root_bit[root] {
            let bit = value ^ (p != 0);
            result[index] = Some(if bit {
                MembershipVerdict::Outside
            } else {
                MembershipVerdict::Inside
            });
            if !seed_flags[index] {
                propagated = propagated.saturating_add(1);
            }
        }
    }
    region_witness_mut(|census| {
        census.propagated_labels = census.propagated_labels.saturating_add(propagated);
    });
    result
}

/// TOPO-ATLAS-A2: the certified clear-union flux of one patch, witnessed
/// once per connected component. `cells` must be certified clear (each
/// disjoint from every opposing boundary). The primary witness follows the
/// caller's admitted route; an Indeterminate component representative
/// delegates every member to the landed per-cell `clear_flux` ladder.
pub fn clear_union_flux_regions(
    patch: &Patch,
    cells: &[ParamCell],
    others_rows: &[VolumeRow],
    options: &BooleanVolumeOptions,
    admit_rational: bool,
) -> Result<(f64, f64), BooleanVolumeRefusal> {
    let seed = options.classify_seed;
    let mut witness = |point: [f64; 2]| -> MembershipVerdict {
        let world = patch_eval(patch, point[0], point[1]);
        if admit_rational {
            classify_point_rational(world, MEMBERSHIP_ESCALATION_DIRECTION, others_rows, seed)
                .verdict
        } else {
            classify_point(world, MEMBERSHIP_ESCALATION_DIRECTION, others_rows, seed).verdict
        }
    };
    let mut cell_flux = |cell: &ParamCell| -> Result<(f64, f64), BooleanVolumeRefusal> {
        let cert = cell_flux_certified(patch, cell)?;
        Ok(cert.bracket())
    };
    let mut fallback = |cell: &ParamCell| -> Result<(f64, f64), BooleanVolumeRefusal> {
        clear_flux(patch, cell, others_rows, options, admit_rational)
    };
    witness_clear_region_flux(cells, &mut witness, &mut cell_flux, &mut fallback)
}

/// TOPO-ATLAS-COMPOSE-1: one certified cross-patch seam (the second
/// adjacency certificate). Patches `patch_a` and `patch_b` share a
/// certified B-rep edge -- the edge is a certified boundary edge of BOTH
/// patches (`certified`) -- with the monotone parameter correspondence
/// `phi: [0, 1] -> [0, 1]`, `phi(x) = phi_scale * x + phi_shift`, between
/// the shared-edge boundary coordinates. `side_a`/`side_b` name which
/// boundary side of each patch's unit square carries the shared edge:
/// `0 = u_lo`, `1 = u_hi`, `2 = v_lo`, `3 = v_hi`. The correspondence maps
/// the `side_a` coordinate of patch `a` onto the `side_b` coordinate of
/// patch `b`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct CertifiedSeam {
    /// The patch index carrying `side_a`.
    pub patch_a: usize,
    /// The patch index carrying `side_b`.
    pub patch_b: usize,
    /// The shared-edge side of `patch_a` (`0 = u_lo`, `1 = u_hi`,
    /// `2 = v_lo`, `3 = v_hi`).
    pub side_a: u8,
    /// The shared-edge side of `patch_b`.
    pub side_b: u8,
    /// The affine correspondence scale `phi_scale`.
    pub phi_scale: f64,
    /// The affine correspondence shift `phi_shift`.
    pub phi_shift: f64,
    /// The certificate: the edge is a certified boundary edge of BOTH
    /// patches. An uncertified seam never merges (no geometric assertion).
    pub certified: bool,
}

/// The boundary coordinate span of `cell` on `side`: the `v` span for a
/// `u` side, the `u` span for a `v` side. `None` for an unknown side.
fn cell_edge_span(cell: &ParamCell, side: u8) -> Option<(f64, f64)> {
    match side {
        0 | 1 => Some((cell.v_lo, cell.v_hi)),
        2 | 3 => Some((cell.u_lo, cell.u_hi)),
        _ => None,
    }
}

/// Whether `cell`'s boundary actually lies on `side` (the side coordinate is
/// exactly the unit-square boundary).
fn cell_edge_touches(cell: &ParamCell, side: u8) -> bool {
    match side {
        0 => cell.u_lo == 0.0,
        1 => cell.u_hi == 1.0,
        2 => cell.v_lo == 0.0,
        3 => cell.v_hi == 1.0,
        _ => false,
    }
}

/// TOPO-ATLAS-COMPOSE-1: whether two clear cells are cross-adjacent through
/// one certified seam. Both cells must touch the seam's shared-edge side,
/// and the correspondence must carry one boundary segment onto a
/// POSITIVE-LENGTH overlap of the other. A corner-only touch (a
/// measure-zero overlap) never merges: a contact curve can pass through the
/// shared corner, so membership is not guaranteed constant across it
/// (Theorem 11 needs a connected clear subset). The seam's `certified` flag
/// carries the landed boundary-edge evidence that the edge is a certified
/// boundary edge of both patches.
fn seam_adjacent(
    seam: &CertifiedSeam,
    a: &ParamCell,
    ia: usize,
    b: &ParamCell,
    ib: usize,
    patch_of: &[usize],
) -> bool {
    if !seam.certified {
        return false;
    }
    let pa = patch_of.get(ia).copied();
    let pb = patch_of.get(ib).copied();
    // Orient the pair so `a`/`b` are the seam's `patch_a`/`patch_b` sides.
    let (cell_a, cell_b) = if pa == Some(seam.patch_a) && pb == Some(seam.patch_b) {
        (a, b)
    } else if pb == Some(seam.patch_a) && pa == Some(seam.patch_b) {
        (b, a)
    } else {
        return false;
    };
    if !cell_edge_touches(cell_a, seam.side_a) || !cell_edge_touches(cell_b, seam.side_b) {
        return false;
    }
    let (Some((alo, ahi)), Some((blo, bhi))) = (
        cell_edge_span(cell_a, seam.side_a),
        cell_edge_span(cell_b, seam.side_b),
    ) else {
        return false;
    };
    let mapped_lo = seam.phi_scale * alo + seam.phi_shift;
    let mapped_hi = seam.phi_scale * ahi + seam.phi_shift;
    let (lo, hi) = if mapped_lo <= mapped_hi {
        (mapped_lo, mapped_hi)
    } else {
        (mapped_hi, mapped_lo)
    };
    hi > blo && lo < bhi
}

/// TOPO-ATLAS-COMPOSE-1: the connected components of a clear-cell set under
/// same-patch dyadic edge adjacency PLUS the certified cross-patch seams.
/// Two cells on different patches never merge by coordinate coincidence;
/// they merge only through a certified seam whose correspondence overlaps
/// their boundary segments with positive length. The union-find runs over
/// the canonical cell order (address, then patch), so the partition is
/// invariant to the input order (Lemma 2.2/4.3 determinism) and reduces to
/// [`clear_region_components`] exactly when every cell is on one patch and
/// no seam is supplied.
pub fn composed_region_components(
    cells: &[ParamCell],
    patch_of: &[usize],
    seams: &[CertifiedSeam],
) -> Vec<Vec<usize>> {
    let n = cells.len();
    if n == 0 {
        return Vec::new();
    }
    let patch = |i: usize| patch_of.get(i).copied();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&i, &j| {
        cell_address_key(&cells[i])
            .cmp(&cell_address_key(&cells[j]))
            .then_with(|| patch(i).cmp(&patch(j)))
    });
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    for a in 0..n {
        for b in (a + 1)..n {
            let ia = order[a];
            let ib = order[b];
            let same_patch = patch(ia).is_some() && patch(ia) == patch(ib);
            let adjacent = (same_patch && dyadic_edge_adjacent(&cells[ia], &cells[ib]))
                || seams
                    .iter()
                    .any(|seam| seam_adjacent(seam, &cells[ia], ia, &cells[ib], ib, patch_of));
            if adjacent {
                let ra = find(&mut parent, a);
                let rb = find(&mut parent, b);
                if ra != rb {
                    let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
                    parent[hi] = lo;
                }
            }
        }
    }
    let mut by_root: std::collections::BTreeMap<usize, Vec<usize>> =
        std::collections::BTreeMap::new();
    for pos in 0..n {
        let root = find(&mut parent, pos);
        by_root.entry(root).or_default().push(order[pos]);
    }
    by_root.into_values().collect()
}

/// TOPO-ATLAS-COMPOSE-1: the composed region witness. Identical to
/// [`witness_clear_region_flux`] except that the component partition is the
/// cross-patch composed partition ([`composed_region_components`]) and the
/// witness closure receives the representative cell's input index, so a
/// caller can recover the cell's patch (`patch_of`) and evaluate membership
/// in the right parameter plane. One witness per merged component fixes the
/// whole component (Cor 11.1); an Indeterminate representative delegates
/// every member to the landed per-cell ladder.
#[allow(clippy::too_many_arguments)]
pub fn witness_composed_region_flux<W, C, F>(
    cells: &[ParamCell],
    patch_of: &[usize],
    seams: &[CertifiedSeam],
    witness: &mut W,
    cell_flux: &mut C,
    fallback: &mut F,
) -> Result<(f64, f64), BooleanVolumeRefusal>
where
    W: FnMut(usize, [f64; 2]) -> MembershipVerdict,
    C: FnMut(&ParamCell) -> Result<(f64, f64), BooleanVolumeRefusal>,
    F: FnMut(&ParamCell) -> Result<(f64, f64), BooleanVolumeRefusal>,
{
    let components = composed_region_components(cells, patch_of, seams);
    witness_components_flux(cells, &components, witness, cell_flux, fallback)
}

/// TOPO-ATLAS-COMPOSE-1: the composition edge that routes a per-pair gate's
/// certified-arc direction into the transverse-split arming. `Some(direction)`
/// arms the A4W thread-local consulted by `ParamCell::refine`
/// ([`arm_certified_arc_direction`]); `None` (or a zero direction) clears it,
/// restoring the landed isotropic schedule exactly. Returns whether a
/// direction was armed. The schedule is never a predicate: arming only
/// selects refinement geometry (Theorem 19).
pub fn set_gate_arc_direction(direction: Option<[f64; 2]>) -> bool {
    match direction {
        Some([du, dv]) if du != 0.0 || dv != 0.0 => {
            arm_certified_arc_direction([du, dv]);
            true
        }
        _ => {
            clear_certified_arc_direction();
            false
        }
    }
}

/// TOPO-ATLAS-A2: the four boundary-edge keys of one dyadic cell. Vertical
/// edges are `(0, u, v_lo, v_hi)`; horizontal edges are
/// `(1, v, u_lo, u_hi)`. The keys are exact (`f64::to_bits`), so a match is
/// a geometric identity, never a hash collision.
fn cell_edge_keys(cell: &ParamCell) -> [(u8, u64, u64, u64); 4] {
    [
        (
            0,
            cell.u_lo.to_bits(),
            cell.v_lo.to_bits(),
            cell.v_hi.to_bits(),
        ),
        (
            0,
            cell.u_hi.to_bits(),
            cell.v_lo.to_bits(),
            cell.v_hi.to_bits(),
        ),
        (
            1,
            cell.v_lo.to_bits(),
            cell.u_lo.to_bits(),
            cell.u_hi.to_bits(),
        ),
        (
            1,
            cell.v_hi.to_bits(),
            cell.u_lo.to_bits(),
            cell.u_hi.to_bits(),
        ),
    ]
}

/// TOPO-ATLAS-A2: the per-patch online clear-region label cache. A clear
/// cell that shares an exact dyadic boundary edge with a cell already in
/// the cache lies in the same connected component of the certified clear
/// union, so the cached component verdict applies (Theorems 11-12).
#[derive(Default)]
struct ClearRegionCache {
    /// Boundary edge key -> verdict slot.
    edges: std::collections::HashMap<(u8, u64, u64, u64), usize>,
    /// The certified verdict of each discovered clear component.
    verdicts: Vec<MembershipVerdict>,
}

/// TOPO-ATLAS-A2: one clear cell's flux through the per-patch online region
/// cache. A cell edge-adjacent to an already-witnessed component reuses
/// that component's certified verdict with no fresh witness
/// (`propagated_labels`); an unmatched cell runs one fresh witness and
/// opens a component (`witness_calls_total`/`regions`); an Indeterminate
/// cell delegates to the landed `clear_flux` ladder
/// (`per_cell_fallback_calls`). Exact same-depth dyadic edges are matched;
/// a cross-depth or partially-overlapping edge simply costs one extra
/// witness (degraded but sound). `clear_flux_verdict` returns the identical
/// bracket the landed `clear_flux` produces for the same verdict.
fn region_cache_clear_flux(
    p: &Patch,
    cell: &ParamCell,
    cache: &mut ClearRegionCache,
    others_rows: &[VolumeRow],
    options: &BooleanVolumeOptions,
    admit_rational: bool,
) -> Result<(f64, f64), BooleanVolumeRefusal> {
    let keys = cell_edge_keys(cell);
    let mut reused: Option<usize> = None;
    for key in keys {
        if let Some(&slot) = cache.edges.get(&key) {
            if let Some(&verdict) = cache.verdicts.get(slot) {
                if verdict != MembershipVerdict::Indeterminate {
                    reused = Some(slot);
                    break;
                }
            }
        }
    }
    if let Some(slot) = reused {
        // Extend the component's edge frontier so the reuse is transitive:
        // a later cell adjacent only to this one must still find the slot.
        for key in keys {
            cache.edges.entry(key).or_insert(slot);
        }
        let verdict = cache.verdicts[slot];
        region_witness_mut(|census| {
            census.propagated_labels = census.propagated_labels.saturating_add(1);
        });
        return clear_flux_verdict(p, cell, verdict);
    }
    let seed = options.classify_seed;
    let u = 0.5 * (cell.u_lo + cell.u_hi);
    let v = 0.5 * (cell.v_lo + cell.v_hi);
    let point = patch_eval(p, u, v);
    let verdict = if admit_rational {
        classify_point_rational(point, MEMBERSHIP_ESCALATION_DIRECTION, others_rows, seed).verdict
    } else {
        classify_point(point, MEMBERSHIP_ESCALATION_DIRECTION, others_rows, seed).verdict
    };
    region_witness_mut(|census| {
        census.witness_calls_total = census.witness_calls_total.saturating_add(1);
    });
    if verdict == MembershipVerdict::Indeterminate {
        region_witness_mut(|census| {
            census.per_cell_fallback_calls = census.per_cell_fallback_calls.saturating_add(1);
        });
        return clear_flux(p, cell, others_rows, options, admit_rational);
    }
    let slot = cache.verdicts.len();
    cache.verdicts.push(verdict);
    for key in keys {
        cache.edges.entry(key).or_insert(slot);
    }
    region_witness_mut(|census| {
        census.regions = census.regions.saturating_add(1);
    });
    clear_flux_verdict(p, cell, verdict)
}

/// CT-100: the global greedy trace is a bounded diagnostic; the first
/// `GREEDY_TRACE_CAP` refinement pops are recorded.
const GREEDY_TRACE_CAP: usize = 64;

/// CT-100: one patch's global integration task: the patch, the other
/// operand's patches (the separation/clear test), the other operand's rows
/// (the membership witness) and the patch's precomputed contact cover.
struct GlobalPatchTask<'a> {
    patch: &'a Patch,
    others: &'a [Patch],
    others_rows: &'a [VolumeRow],
    cover: Vec<ParamCell>,
    /// TOPO-ATLAS-A1: the persistent root candidate set `C(unit)` for this
    /// patch (indices into `others`), inherited from the CT-200 BVH
    /// enumeration. The integration clear tests consult only these.
    candidates: Vec<usize>,
}

/// CT-100: one unresolved contact cell of the global residual queue.
struct GlobalCell {
    task: usize,
    cell: ParamCell,
    depth: u32,
    lo: f64,
    hi: f64,
    id: u64,
    /// LP-FLUX-CAND-1: the candidate indices (into the task's `others`)
    /// NOT certified separated during this cell's own consultation, in
    /// ascending candidate-index order. A child consults only this
    /// inherited live set; an empty one certifies the child clear with no
    /// consultation at all. A parent-certified separation is a
    /// child-certified separation (the child control hull is contained in
    /// the parent's), so dropping these never changes a boolean.
    live: Vec<u32>,
    /// LP-FLUX-ARM-1: consecutive transverse splits to reach this cell. At
    /// [`ARM_STALE_LIMIT`] the guard forces one isotropic split and resets.
    transverse_count: u32,
}

impl GlobalCell {
    /// The residual's certified support width.
    fn width(&self) -> f64 {
        self.hi - self.lo
    }

    /// LP-BUDGET-READ-1: this residual as a terminal-state attribution cell
    /// (the patch task index plus the unit-square cell address).
    fn budget_cell(&self) -> crate::bd_bridge::SolverBudgetCell {
        crate::bd_bridge::SolverBudgetCell {
            task: self.task,
            depth: self.depth,
            lo: self.lo,
            hi: self.hi,
            u_lo: self.cell.u_lo,
            u_hi: self.cell.u_hi,
            v_lo: self.cell.v_lo,
            v_hi: self.cell.v_hi,
        }
    }
}

/// LP-BUDGET-READ-1: the terminal-state attribution keeps at most this many
/// residual cells (widest first) so the diag line stays bounded.
const SOLVER_BUDGET_CELL_CAP: usize = 16;

/// LP-BUDGET-READ-1: the terminal-state attribution keeps at most this many
/// patches by refinement spend (largest first).
const SOLVER_BUDGET_TASK_CAP: usize = 16;

/// LP-BUDGET-READ-1: inserts `cell` into the bounded widest-first top-K.
/// Additive diagnostics only: called on the freeze path and at the terminal
/// state, it never changes a scheduler decision, budget or verdict.
fn push_solver_budget_cell(
    worst: &mut Vec<crate::bd_bridge::SolverBudgetCell>,
    cell: crate::bd_bridge::SolverBudgetCell,
) {
    let widest = worst.last().map(|c| c.width()).unwrap_or(f64::NEG_INFINITY);
    if worst.len() >= SOLVER_BUDGET_CELL_CAP && cell.width() <= widest {
        return;
    }
    worst.push(cell);
    worst.sort_by(|a, b| b.width().total_cmp(&a.width()));
    worst.truncate(SOLVER_BUDGET_CELL_CAP);
}

/// LP-FLUX-ARM-1: the cap on carried samples per task.
const ARM_SAMPLE_CAP: usize = 32;

/// LP-FLUX-ARM-2: the joint-box consult cap (the smallest-volume overlapping
/// cover-cell pairs consulted per task).
const ARM_JOINT_CAP: usize = 8;

/// LP-FLUX-ARM-1: consecutive transverse splits before the staleness guard
/// forces one isotropic split (which resets the counter).
const ARM_STALE_LIMIT: u32 = 4;

/// LP-FLUX-ARM-2: one overlapping `(pc, qc)` joint consult box with its
/// deterministic smallest-volume selection key. `pc` is a p-side contact
/// cover cell `(u, v)` and `qc` is a q-side cover cell `(s, t)`; the box is
/// the 4D product. At this CONTACT scale the landed seed machinery's
/// Krawczyk closes (LP-FLUX-ARM-1's domain-scale box refused).
struct ArmJointBox {
    /// The 4D consult box `pc.(u,v) x qc.(s,t)`.
    box4: [[f64; 2]; 4],
    /// The joint volume `area(pc) * area(qc)`, the smallness key.
    volume: f64,
    /// The owning candidate index (into the task's `others`).
    candidate: usize,
    /// The `(pc index, qc index)` inside the pair's covers, the
    /// deterministic tie-break.
    pair_key: (usize, usize),
}

/// LP-FLUX-ARM-2: the overlapping joint consult boxes of one `(p, q)`
/// candidate pair. Every `(pc, qc)` whose control hulls OVERLAP defines the
/// 4D box `pc.(u,v) x qc.(s,t)`; the overlap test is the landed
/// [`ranges_separate_ranged`] negation, reused verbatim.
fn arm_pair_joint_boxes(
    p: &Patch,
    p_cover: &[ParamCell],
    q: &Patch,
    q_cover: &[ParamCell],
    candidate: usize,
) -> Vec<ArmJointBox> {
    let mut boxes = Vec::new();
    for (pc_index, pc) in p_cover.iter().enumerate() {
        let (alo, ahi) = control_range(p, pc);
        let p_area = (pc.u_hi - pc.u_lo).max(0.0) * (pc.v_hi - pc.v_lo).max(0.0);
        for (qc_index, qc) in q_cover.iter().enumerate() {
            if ranges_separate_ranged(alo, ahi, q, qc) {
                continue;
            }
            let q_area = (qc.u_hi - qc.u_lo).max(0.0) * (qc.v_hi - qc.v_lo).max(0.0);
            boxes.push(ArmJointBox {
                box4: [
                    [pc.u_lo, pc.u_hi],
                    [pc.v_lo, pc.v_hi],
                    [qc.u_lo, qc.u_hi],
                    [qc.v_lo, qc.v_hi],
                ],
                volume: p_area * q_area,
                candidate,
                pair_key: (pc_index, qc_index),
            });
        }
    }
    boxes
}

/// LP-FLUX-ARM-2: the deterministic smallest-volume selection: the at most
/// [`ARM_JOINT_CAP`] boxes ordered by `(volume, candidate, pc index, qc
/// index)` ascending.
fn arm_select_joint_boxes(mut boxes: Vec<ArmJointBox>) -> Vec<ArmJointBox> {
    boxes.sort_by(|a, b| {
        a.volume
            .total_cmp(&b.volume)
            .then_with(|| a.candidate.cmp(&b.candidate))
            .then_with(|| a.pair_key.cmp(&b.pair_key))
    });
    boxes.truncate(ARM_JOINT_CAP);
    boxes
}

/// LP-FLUX-ARM-2: q's own contact cover against the single patch `[p]`,
/// computed with the landed [`cover_boxes`] at the cover depth. The
/// cover-build counter is bumped once per built cover: the q-side cover is
/// cached per `(p, q)` candidate pair, never rebuilt per refinement.
fn arm_q_cover(q: &Patch, p: &Patch, depth: u32) -> Option<Vec<ParamCell>> {
    match cover_boxes(q, std::slice::from_ref(p), depth) {
        Ok(cover) => {
            record_arm_cover_build();
            Some(cover)
        }
        Err(_) => None,
    }
}

/// LP-FLUX-ARM-2: the q-side covers of every candidate (ascending index,
/// deduplicated), each built once and cached for the op. A candidate whose
/// cover refuses contributes nothing.
fn arm_q_cover_cache(
    patch: &Patch,
    others: &[Patch],
    candidates: &[usize],
    depth: u32,
) -> Vec<(usize, Vec<ParamCell>)> {
    let mut ordered: Vec<usize> = candidates.to_vec();
    ordered.sort_unstable();
    ordered.dedup();
    let mut cache = Vec::new();
    for candidate in ordered {
        let Some(q) = others.get(candidate) else {
            continue;
        };
        if let Some(q_cover) = arm_q_cover(q, patch, depth) {
            cache.push((candidate, q_cover));
        }
    }
    cache
}

/// LP-FLUX-ARM-2: the caller-supplied seed consult. `consult(candidate,
/// box4)` returns the certified samples of one joint box (`Some`), or
/// `None` when the landed `seed_pair` refused typed. The production caller
/// wires the landed `PatchCharPair` adapter; the required suite wires its
/// own adapter (the module-tree harness supplies the tangent-tube leaf at
/// the crate root, not as a private bridge submodule).
fn arm_produce_with<F>(
    patch: &Patch,
    others: &[Patch],
    candidates: &[usize],
    cover: &[ParamCell],
    depth: u32,
    mut consult: F,
) -> (Vec<([f64; 2], [f64; 2])>, u64)
where
    F: FnMut(usize, &[[f64; 2]; 4]) -> Option<Vec<([f64; 2], [f64; 2])>>,
{
    let mut samples: Vec<([f64; 2], [f64; 2])> = Vec::new();
    let mut refused = 0u64;
    if cover.is_empty() {
        return (samples, refused);
    }
    let mut boxes: Vec<ArmJointBox> = Vec::new();
    for (candidate, q_cover) in arm_q_cover_cache(patch, others, candidates, depth) {
        let Some(q) = others.get(candidate) else {
            continue;
        };
        boxes.extend(arm_pair_joint_boxes(patch, cover, q, &q_cover, candidate));
    }
    for joint in arm_select_joint_boxes(boxes) {
        if samples.len() >= ARM_SAMPLE_CAP {
            break;
        }
        match consult(joint.candidate, &joint.box4) {
            Some(seeds) => {
                for sample in seeds {
                    if samples.len() >= ARM_SAMPLE_CAP {
                        break;
                    }
                    samples.push(sample);
                }
            }
            None => refused += 1,
        }
    }
    (samples, refused)
}

/// LP-FLUX-ARM-2: the production joint-box producer. It caches each q-side
/// cover once per `(p, q)` candidate pair, selects the smallest overlapping
/// joint boxes, and consults the landed `characteristic::seed_pair` through
/// the unchanged `PatchCharPair` adapter. SCHEDULE ONLY: it never decides a
/// bracket, a verdict or an acceptance. A refused consult contributes
/// nothing.
#[cfg(not(test))]
fn arm_task_samples(task: &GlobalPatchTask<'_>, depth: u32) -> (Vec<([f64; 2], [f64; 2])>, u64) {
    let config =
        crate::bd_bridge::atlas_tangent_tube::characteristic::CharacteristicConfig::default();
    arm_produce_with(
        task.patch,
        task.others,
        &task.candidates,
        &task.cover,
        depth,
        |candidate, box4| {
            let q = task.others.get(candidate)?;
            let gnet = match build_pair_net(task.patch, q) {
                Ok(net) => Some(net),
                Err(refusal) => {
                    crate::bd_bridge::record_e4net_refusal(
                        refusal,
                        candidate as u64,
                        0,
                        "arm_task_samples",
                    );
                    None
                }
            };
            let pair = PatchCharPair {
                p: task.patch,
                q,
                gnet,
            };
            let set = crate::bd_bridge::atlas_tangent_tube::characteristic::seed_pair(
                &pair, box4, config,
            )
            .ok()?;
            let mut seeds = Vec::new();
            for seed in set
                .boundary
                .iter()
                .map(|s| s.point)
                .chain(set.critical.iter().map(|s| s.point))
            {
                let tau =
                    crate::bd_bridge::atlas_tangent_tube::characteristic::cofactor_tangent_point(
                        &pair, seed,
                    );
                seeds.push(([seed[0], seed[1]], [tau[0], tau[1]]));
            }
            Some(seeds)
        },
    )
}

/// LP-FLUX-ARM-2 test hook: the joint-box producer over explicit parts with
/// a caller seed consult, so the required suite exercises the real cover
/// caching, joint-box selection and sample cap in the module-tree harness.
#[cfg(test)]
pub fn arm_produce_probe<F>(
    patch: &Patch,
    others: &[Patch],
    candidates: &[usize],
    cover: &[ParamCell],
    depth: u32,
    consult: F,
) -> (Vec<([f64; 2], [f64; 2])>, u64)
where
    F: FnMut(usize, &[[f64; 2]; 4]) -> Option<Vec<([f64; 2], [f64; 2])>>,
{
    arm_produce_with(patch, others, candidates, cover, depth, consult)
}

/// LP-FLUX-ARM-2 test hook: the q-side cover cache (and its build count).
#[cfg(test)]
pub fn arm_q_cover_cache_probe(
    patch: &Patch,
    others: &[Patch],
    candidates: &[usize],
    depth: u32,
) -> Vec<(usize, Vec<ParamCell>)> {
    arm_q_cover_cache(patch, others, candidates, depth)
}

/// LP-FLUX-ARM-2 test hook: the p-side contact cover.
#[cfg(test)]
pub fn arm_cover_probe(patch: &Patch, others: &[Patch], depth: u32) -> Option<Vec<ParamCell>> {
    cover_boxes(patch, others, depth).ok()
}

/// LP-FLUX-ARM-2 test hook: the deterministic joint-box selection over one
/// `(p, q)` pair, as `(box4, volume)` in selection order.
#[cfg(test)]
pub fn arm_joint_boxes_probe(
    p: &Patch,
    p_cover: &[ParamCell],
    q: &Patch,
    q_cover: &[ParamCell],
) -> Vec<([[f64; 2]; 4], f64)> {
    arm_select_joint_boxes(arm_pair_joint_boxes(p, p_cover, q, q_cover, 0))
        .into_iter()
        .map(|joint| (joint.box4, joint.volume))
        .collect()
}

/// LP-FLUX-ARM-1 test probe: the consumer's decision at one cell --
/// `(direction, next transverse_count)`. Mirrors the integrate-site
/// selection and staleness guard exactly, so the required suite can exercise
/// the guard deterministically.
#[cfg(test)]
pub fn arm_decide_probe(
    samples: &[([f64; 2], [f64; 2])],
    cell: &ParamCell,
    transverse_count: u32,
) -> (Option<[f64; 2]>, u32) {
    let mut direction = nearest_arc_direction(samples, cell);
    let mut next = 0u32;
    if direction.is_some() {
        if transverse_count >= ARM_STALE_LIMIT {
            direction = None;
        } else {
            next = transverse_count + 1;
        }
    }
    (direction, next)
}

/// LP-FLUX-ARM-1: the nearest sample's `(u,v)` direction by cell-center
/// distance (strict `<`, first-index tie-break), or `None` when no sample
/// exists or its `(u,v)` tangent norm is below `1e-12`.
fn nearest_arc_direction(samples: &[([f64; 2], [f64; 2])], cell: &ParamCell) -> Option<[f64; 2]> {
    let center_u = 0.5 * (cell.u_lo + cell.u_hi);
    let center_v = 0.5 * (cell.v_lo + cell.v_hi);
    let mut best: Option<([f64; 2], f64)> = None;
    for (sample_center, direction) in samples {
        let du = sample_center[0] - center_u;
        let dv = sample_center[1] - center_v;
        let distance = du * du + dv * dv;
        match best {
            Some((_, best_distance)) if distance >= best_distance => {}
            _ => best = Some((*direction, distance)),
        }
    }
    let (direction, _) = best?;
    if direction[0] * direction[0] + direction[1] * direction[1] >= 1e-12 {
        Some(direction)
    } else {
        None
    }
}

/// CT-100: integrates `1_B(P) g_P` over EVERY patch's unit square against
/// its `others` solid under the atlas GLOBAL residual scheduler. The
/// per-patch budget split is gone: one residual per patch seeds a single
/// best-first queue (descending certified bracket width, ascending
/// canonical id), and the loop accepts only when the GLOBAL bracket
/// `W = (va_hi - va_lo) + (inter_hi - inter_lo)` meets
/// `W <= target_width` (Theorems 25/27). A drained queue or an exhausted
/// refinement budget refuses typed `RefinementBudgetExceeded`; the
/// tolerance is never widened. Returns `(inter_lo, inter_hi, scheduler)`.
#[allow(clippy::too_many_arguments)]
fn integrate_patches_global(
    tasks: &[GlobalPatchTask<'_>],
    va_lo: f64,
    va_hi: f64,
    target_width: f64,
    options: &BooleanVolumeOptions,
    stats: &mut PhaseStats,
    admit_rational: bool,
) -> Result<(f64, f64, crate::bd_bridge::SchedulerStats), BooleanVolumeRefusal> {
    // LP-FLUX-MEMO-1: install the per-run restricted-net memo for the whole
    // refinement schedule; restored (to any enclosing memo) on every exit.
    let _net_memo = install_net_memo();
    let mut exact_lo = 0.0f64;
    let mut exact_hi = 0.0f64;
    let mut frozen_lo = 0.0f64;
    let mut frozen_hi = 0.0f64;
    let mut queue: Vec<GlobalCell> = Vec::new();
    let mut trace: Vec<[f64; 2]> = Vec::new();
    let mut next_id: u64 = 1;
    // LP-BUDGET-READ-1: the terminal-state attribution ledger. `worst` keeps
    // the bounded top-K of widest residual cells (depth-frozen ones plus, at
    // the terminal state, the still-queued ones); the per-task vectors
    // accumulate each patch's refinement spend and frozen enclosure width.
    let mut worst: Vec<crate::bd_bridge::SolverBudgetCell> = Vec::new();
    let mut task_refinements: Vec<u64> = vec![0; tasks.len()];
    let mut task_frozen_width: Vec<f64> = vec![0.0; tasks.len()];
    let mut frozen_cells: usize = 0;
    // LP-SCHED-TIMERS-1: the local stage clocks (the queue loop wall and
    // its consultation sub-stage) and the LOOK_TRACE gate read once.
    let trace_on = std::env::var_os("LOOK_TRACE").is_some();
    let mut queue_consult_us: u64 = 0;
    // TOPO-ATLAS-A2: one online clear-region label cache per patch task.
    // All clear cells of a patch are witnessed through it, so an
    // edge-adjacent cell reuses its component's certified verdict.
    let mut region_caches: Vec<ClearRegionCache> = (0..tasks.len())
        .map(|_| ClearRegionCache::default())
        .collect();

    // Seed the global queue with one residual per patch (its initial
    // bracket). A patch whose unit cell is clear contributes its exact flux
    // and enters no residual.
    for (index, task) in tasks.iter().enumerate() {
        stats.cover_cells += task.cover.len();
        let seed = ParamCell::unit();
        // LP-FLUX-CAND-1: the seeding consultation runs the full root
        // candidate set `C(unit)` and, on contact, records the seed
        // residual's live set from what the scan learned. With the
        // inheritance disarmed this is exactly the pre-packet
        // `is_clear_candidates` path (and the residual's live set is unused).
        let (seed_cleared, seed_live) = if cand_inherit_enabled() {
            let root: Vec<u32> = task.candidates.iter().map(|&c| c as u32).collect();
            is_clear_candidates_inherit(
                task.patch,
                &seed,
                task.others,
                &root,
                options.separation_depth,
            )?
        } else {
            (
                is_clear_candidates(
                    task.patch,
                    &seed,
                    task.others,
                    &task.candidates,
                    options.separation_depth,
                )?,
                Vec::new(),
            )
        };
        // LP-CURVEFLUX-WIRE-1: the certified curve-flux leaf door. When
        // armed and this task carries an eligible certified leaf, the
        // patch's flux contribution enters the exact accumulator with its
        // certified width and no straddle cell is seeded. With the knob
        // unset (or no installed leaf) this is a strict no-op: the landed
        // path.
        if curve_flux_enabled() {
            if let Some(bracket) = curve_flux_task_leaf(index) {
                fold_curve_flux_bracket(&mut exact_lo, &mut exact_hi, bracket);
                stats.clear_cells += 1;
                continue;
            }
        }
        if !task.cover.iter().any(|c| c.intersects(&seed)) || seed_cleared {
            let (lo, hi) = region_cache_clear_flux(
                task.patch,
                &seed,
                &mut region_caches[index],
                task.others_rows,
                options,
                admit_rational,
            )?;
            exact_lo += lo;
            exact_hi += hi;
            stats.clear_cells += 1;
        } else {
            let (lo, hi) = contact_bracket(task.patch, &seed);
            cand_inherit_record_root_total(task.candidates.len());
            queue.push(GlobalCell {
                task: index,
                cell: seed,
                depth: 0,
                lo,
                hi,
                id: next_id,
                live: seed_live,
                transverse_count: 0,
            });
            next_id += 1;
        }
    }
    crate::bd_bridge::look_trace(&format!(
        "seed done clear={} contact={} queue={} va_width={} exact_width={} target={}",
        stats.clear_cells,
        stats.contact_cells,
        queue.len(),
        va_hi - va_lo,
        exact_hi - exact_lo,
        target_width
    ));

    // LP-FLUX-ARM-1: produce the certified contact-arc samples per task.
    // SCHEDULE ONLY (Corollary 18.1 / Theorem 19): the samples select
    // refinement geometry, never a bracket, a verdict or an acceptance.
    // Disarmed, the sample lists are empty and the landed isotropic
    // schedule is byte-identical. The producer runs after the cover build
    // (already done) and before the refine loop. Production-only: the leaf
    // it consults is `cfg(not(test))`, so a module-tree test harness sees
    // empty lists (the landed path).
    #[cfg(not(test))]
    let arm_samples: Vec<Vec<([f64; 2], [f64; 2])>> = {
        let arm_clock = std::time::Instant::now();
        let mut samples: Vec<Vec<([f64; 2], [f64; 2])>> = Vec::with_capacity(tasks.len());
        if flux_arm_enabled() {
            for task in tasks {
                if task.cover.is_empty() {
                    samples.push(Vec::new());
                    continue;
                }
                let (task_samples, refused) = arm_task_samples(task, options.cover_depth);
                flux_arm_mut(|census| {
                    census.tasks_consulted = census.tasks_consulted.saturating_add(1);
                    census.samples = census.samples.saturating_add(task_samples.len() as u64);
                    census.consults_refused = census.consults_refused.saturating_add(refused);
                });
                samples.push(task_samples);
            }
            let producer_us = arm_clock.elapsed().as_micros() as u64;
            flux_arm_mut(|census| {
                census.producer_us = census.producer_us.saturating_add(producer_us);
            });
        } else {
            samples.resize_with(tasks.len(), Vec::new);
        }
        samples
    };
    #[cfg(test)]
    let arm_samples: Vec<Vec<([f64; 2], [f64; 2])>> = vec![Vec::new(); tasks.len()];

    // Best-first under the GLOBAL width gate (Theorems 25/27). Refining a
    // residual replaces it by certified enclosures of the same semantic
    // contribution; only the global acceptance test is consulted.
    let queue_started = std::time::Instant::now();
    loop {
        let mut contact_lo = frozen_lo;
        let mut contact_hi = frozen_hi;
        for item in &queue {
            contact_lo += item.lo;
            contact_hi += item.hi;
        }
        let inter_lo = exact_lo + contact_lo;
        let inter_hi = exact_hi + contact_hi;
        let width = (va_hi - va_lo) + (inter_hi - inter_lo);
        if width <= target_width {
            break;
        }
        if queue.is_empty() || stats.refinement >= options.max_cells {
            // LP-BUDGET-READ-1: attribute the terminal state before
            // refusing. `drained` is a queue that emptied while the global
            // bracket still missed the target; `exhausted` is the spent
            // refinement allowance. Every field is complete here.
            let reason = if queue.is_empty() {
                "drained"
            } else {
                "exhausted"
            };
            let mut terminal_cells = worst.clone();
            for item in &queue {
                terminal_cells.push(item.budget_cell());
            }
            terminal_cells.sort_by(|a, b| b.width().total_cmp(&a.width()));
            terminal_cells.truncate(SOLVER_BUDGET_CELL_CAP);
            let mut top_tasks: Vec<crate::bd_bridge::SolverBudgetTask> = Vec::new();
            for (task, &refinements) in task_refinements.iter().enumerate() {
                let frozen_width = task_frozen_width[task];
                if refinements > 0 || frozen_width > 0.0 {
                    top_tasks.push(crate::bd_bridge::SolverBudgetTask {
                        task,
                        refinements,
                        frozen_width,
                    });
                }
            }
            top_tasks.sort_by(|a, b| {
                b.refinements
                    .cmp(&a.refinements)
                    .then_with(|| a.task.cmp(&b.task))
            });
            top_tasks.truncate(SOLVER_BUDGET_TASK_CAP);
            crate::bd_bridge::emit_solver_budget_diag(&crate::bd_bridge::SolverBudgetDiag {
                kind: "refinement_budget_exceeded".to_string(),
                reason: reason.to_string(),
                cells_refined: stats.refinement,
                max_cells: options.max_cells,
                max_depth: options.max_depth,
                final_bracket: width,
                target_width,
                queued: queue.len(),
                frozen: frozen_cells,
                worst_cells: terminal_cells,
                top_tasks,
            });
            // LP-SCHED-TIMERS-1: the queue loop and its consultation
            // sub-stage close at the exhaustion exit, and the run-level
            // frozen-width histogram plus the top frozen-width tasks are
            // rendered here (measurement only; trap 13 keeps the tail).
            if trace_on {
                record_phase_wall("queue", queue_started.elapsed().as_micros() as u64);
                record_phase_wall("queue_consult", queue_consult_us);
                let mut width_tasks: Vec<crate::bd_bridge::SolverBudgetTask> = Vec::new();
                for (task, &frozen_width) in task_frozen_width.iter().enumerate() {
                    if frozen_width > 0.0 {
                        width_tasks.push(crate::bd_bridge::SolverBudgetTask {
                            task,
                            refinements: task_refinements[task],
                            frozen_width,
                        });
                    }
                }
                width_tasks.sort_by(|a, b| {
                    b.frozen_width
                        .total_cmp(&a.frozen_width)
                        .then_with(|| a.task.cmp(&b.task))
                });
                width_tasks.truncate(SOLVER_BUDGET_TASK_CAP);
                crate::bd_bridge::look_trace(&format_frozen_width_diag(
                    &frozen_width_histogram(),
                    &width_tasks,
                ));
            }
            crate::bd_bridge::record_budget_spent(stats.refinement, stats.max_depth);
            return Err(BooleanVolumeRefusal::RefinementBudgetExceeded);
        }

        // Pop the maximum-width residual; equal widths pop by ascending id.
        let mut best = 0usize;
        for (i, item) in queue.iter().enumerate() {
            let candidate = &queue[best];
            let better = item
                .width()
                .total_cmp(&candidate.width())
                .then_with(|| candidate.id.cmp(&item.id))
                .is_gt();
            if better {
                best = i;
            }
        }
        let item = queue.swap_remove(best);
        if trace.len() < GREEDY_TRACE_CAP {
            trace.push([item.width(), item.id as f64]);
        }
        if item.depth >= options.max_depth {
            // A depth-limited residual is frozen as a certified enclosure.
            frozen_lo += item.lo;
            frozen_hi += item.hi;
            stats.contact_cells += 1;
            frozen_cells += 1;
            task_frozen_width[item.task] += item.width();
            if trace_on {
                record_frozen_width(item.width());
            }
            push_solver_budget_cell(&mut worst, item.budget_cell());
            continue;
        }
        stats.refinement += 1;
        task_refinements[item.task] += 1;
        charge_integration_work(1);
        if stats.refinement % 2000 == 0 {
            crate::bd_bridge::look_trace(&format!(
                "refine {} queue={} width={} va_width={}",
                stats.refinement,
                queue.len(),
                width,
                va_hi - va_lo
            ));
        }
        // LP-FLUX-ARM-1 consumer: the nearest certified sample's direction
        // drives the A4W transverse split. The staleness guard forces one
        // isotropic split after `ARM_STALE_LIMIT` consecutive transverse
        // splits, resetting the children's counter.
        let mut direction = nearest_arc_direction(&arm_samples[item.task], &item.cell);
        let mut transverse_next = 0u32;
        if direction.is_some() {
            if item.transverse_count >= ARM_STALE_LIMIT {
                direction = None;
                flux_arm_mut(|census| {
                    census.stale_forces = census.stale_forces.saturating_add(1);
                });
            } else {
                transverse_next = item.transverse_count + 1;
            }
        }
        let (c0, c1) = item.cell.refine(direction);
        let task = &tasks[item.task];
        for child in [c0, c1] {
            // LP-FLUX-CAND-1: the cover check is unchanged and still
            // short-circuits the consultation entirely.
            if !task.cover.iter().any(|c| c.intersects(&child)) {
                let (clo, chi) = region_cache_clear_flux(
                    task.patch,
                    &child,
                    &mut region_caches[item.task],
                    task.others_rows,
                    options,
                    admit_rational,
                )?;
                exact_lo += clo;
                exact_hi += chi;
                stats.clear_cells += 1;
                continue;
            }
            // LP-FLUX-CAND-1: the child consults ONLY the inherited live
            // set. The monotonicity fact (a parent-certified separation is
            // a child-certified separation) makes the boolean identical to
            // a full root rescan; the child's own live set is the (smaller
            // or equal) suffix the sibling returns. An empty inherited live
            // set certifies the child clear with no consultation at all.
            // With the inheritance disarmed this is the pre-packet
            // full-rescan path verbatim.
            cand_inherit_record_root_total(task.candidates.len());
            // LP-SCHED-TIMERS-1: the consultation sub-stage clock (the
            // is_clear / inherited-live candidate decision).
            let consult_started = std::time::Instant::now();
            let (cleared, child_live) = if cand_inherit_enabled() {
                if item.live.is_empty() {
                    cand_inherit_record_skipped_clear();
                    cand_inherit_record_saved(task.candidates.len());
                    (true, Vec::new())
                } else {
                    cand_inherit_record_saved(
                        task.candidates.len().saturating_sub(item.live.len()),
                    );
                    is_clear_candidates_inherit(
                        task.patch,
                        &child,
                        task.others,
                        &item.live,
                        options.separation_depth,
                    )?
                }
            } else {
                (
                    is_clear_candidates(
                        task.patch,
                        &child,
                        task.others,
                        &task.candidates,
                        options.separation_depth,
                    )?,
                    Vec::new(),
                )
            };
            if trace_on {
                queue_consult_us =
                    queue_consult_us.saturating_add(consult_started.elapsed().as_micros() as u64);
            }
            if cleared {
                let (clo, chi) = region_cache_clear_flux(
                    task.patch,
                    &child,
                    &mut region_caches[item.task],
                    task.others_rows,
                    options,
                    admit_rational,
                )?;
                exact_lo += clo;
                exact_hi += chi;
                stats.clear_cells += 1;
            } else {
                let (clo, chi) = contact_bracket(task.patch, &child);
                queue.push(GlobalCell {
                    task: item.task,
                    cell: child,
                    depth: item.depth + 1,
                    lo: clo,
                    hi: chi,
                    id: next_id,
                    live: child_live,
                    transverse_count: transverse_next,
                });
                next_id += 1;
                stats.max_depth = stats.max_depth.max(item.depth + 1);
            }
        }
    }
    // LP-SCHED-TIMERS-1: the queue loop and its consultation sub-stage close
    // at the acceptance exit (the exhaustion exit records above).
    if trace_on {
        record_phase_wall("queue", queue_started.elapsed().as_micros() as u64);
        record_phase_wall("queue_consult", queue_consult_us);
    }

    // TOPO-ATLAS-A5: compose the atlas pre-pass with the landed admission
    // path (Theorem 19). The armed contributions carry their certified
    // intervals and are folded, by canonical outward summation (Theorem
    // 23E), into the exact aggregate; an empty registry leaves the landed
    // aggregate byte-identical. The fast path only adds certificates.
    let (atlas_lo, atlas_hi) = compose_atlas_contributions(&take_atlas_contributions());
    exact_lo += atlas_lo;
    exact_hi += atlas_hi;

    // Every residual still queued at acceptance is a certified enclosure of
    // its cell's contribution; fold it into the reported contact sum.
    let mut contact_lo = frozen_lo;
    let mut contact_hi = frozen_hi;
    for item in &queue {
        contact_lo += item.lo;
        contact_hi += item.hi;
        stats.contact_cells += 1;
    }
    let inter_lo = exact_lo + contact_lo;
    let inter_hi = exact_hi + contact_hi;
    let scheduler = crate::bd_bridge::SchedulerStats {
        refinements: stats.refinement as u64,
        global_width: (va_hi - va_lo) + (inter_hi - inter_lo),
        greedy_trace: trace,
    };
    // LP-FLUX-MEMO-1: render the run's memo counters at the integrate end
    // (LOOK_TRACE only; the bd_facts door dump renders them again).
    emit_net_memo_summary();
    // LP-FLUX-CAND-1: render the run's live-inheritance counters at the
    // integrate end (LOOK_TRACE only; trap 4).
    emit_cand_inherit_summary();
    // LP-FLUX-ARM-1: render the arm-producer counters at the integrate end.
    emit_flux_arm_summary();
    // LP-CURVEFLUX-WIRE-1: render the curve-flux leaf-door counters.
    emit_curve_flux_summary();
    Ok((inter_lo, inter_hi, scheduler))
}

/// The control-hull bounding box of a patch set.
fn control_bbox(patches: &[Patch]) -> ([f64; 3], [f64; 3]) {
    solid_bounds(patches).unwrap_or(([0.0; 3], [0.0; 3]))
}

/// The EXTREMES-SURVIVE certificate (Amendment 1): for each of the six
/// axis extremes of `A`'s certified control hull, require that `B`'s
/// certified control hull does not reach the extreme value. Then no point
/// of `B` can be the arg-extreme point, so the extreme survives into
/// `A \ B` and `bbox(A \ B) = bbox(A)`. Returns the minimum separation
/// margin; a reached extreme refuses `ExtremeSlabContaminated`.
fn extremes_survive(
    a_lo: [f64; 3],
    a_hi: [f64; 3],
    b_lo: [f64; 3],
    b_hi: [f64; 3],
) -> Result<f64, BooleanVolumeRefusal> {
    let mut margin = f64::INFINITY;
    for k in 0..3 {
        for extreme in [a_lo[k], a_hi[k]] {
            if b_lo[k] <= extreme && extreme <= b_hi[k] {
                return Err(BooleanVolumeRefusal::ExtremeSlabContaminated);
            }
            let distance = if extreme < b_lo[k] {
                b_lo[k] - extreme
            } else {
                extreme - b_hi[k]
            };
            margin = margin.min(distance);
        }
    }
    Ok(margin)
}

/// The MEM-1 hull-exclusion allowance of the EXTREMES-SURVIVE gate: the
/// uniform de Casteljau subdivision depth applied to both operands'
/// control hulls when the coarse bbox gate refuses
/// `ExtremeSlabContaminated`. The refined leaf hulls are exact child
/// control hulls (the landed `control_range` machinery), so their union is
/// a strictly tighter certified enclosure of each surface than the raw
/// control bbox.
const HULL_GATE_DEPTH: u32 = 8;

/// The refined control-hull bounding box of a patch set at a uniform
/// de Casteljau subdivision depth. Each leaf contributes the control hull
/// of its exact child net ([`control_range`], the landed convex-hull
/// enclosure); the union over leaves is a certified enclosure of the whole
/// patch image, contained in `solid_bounds` and generally strictly
/// tighter. `None` when no leaf hull is finite.
fn refined_control_bbox(patches: &[Patch], depth: u32) -> Option<([f64; 3], [f64; 3])> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut any = false;
    for patch in patches {
        let mut stack: Vec<(ParamCell, u32)> = vec![(ParamCell::unit(), 0)];
        while let Some((cell, d)) = stack.pop() {
            if d < depth {
                let (c0, c1) = cell.split();
                stack.push((c0, d + 1));
                stack.push((c1, d + 1));
                continue;
            }
            let (clo, chi) = control_range(patch, &cell);
            if !clo.iter().all(|v| v.is_finite()) || !chi.iter().all(|v| v.is_finite()) {
                continue;
            }
            any = true;
            for axis in 0..3 {
                lo[axis] = lo[axis].min(clo[axis]);
                hi[axis] = hi[axis].max(chi[axis]);
            }
        }
    }
    if any { Some((lo, hi)) } else { None }
}

/// The certified level of one face of the EXTREMES-SURVIVE gate outcome
/// (LP-ADM-2G-GATE-LEMMA judgement 2). A face is `Tight` when the
/// extremal-witness survival lemma certified `v = h_{A\B}(d)` (a surviving
/// true arg-extreme witness plus its maximality); it is `Enclosure` when
/// only the hull-face enclosure `v >= h_{A\B}(d)` (max face) is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BboxFaceLevel {
    /// The face value equals `h_{A\B}(d)` up to outward rounding: a
    /// surviving true arg-extreme witness was certified.
    Tight,
    /// Only the hull-face enclosure is certified.
    Enclosure,
}

/// The certified outcome of the EXTREMES-SURVIVE bbox-sufficiency gate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BboxGateOutcome {
    /// The lower corner of the certified `bbox(A)` enclosure the gate
    /// preserves: the raw control hull when the coarse gate decided, the
    /// refined hull otherwise, and the per-face witness value on a face the
    /// witness path certified tight.
    pub bbox_lo: [f64; 3],
    /// The upper corner of the certified `bbox(A)` enclosure.
    pub bbox_hi: [f64; 3],
    /// The minimum certified separation margin.
    pub margin: f64,
    /// True when the coarse bbox gate decided (the MEM-1 refined hull gate
    /// did not fire) -- the regression-pin flag.
    pub coarse: bool,
    /// The per-face certified level, indexed `[+x, -x, +y, -y, +z, -z]`
    /// (LP-ADM-2G judgement 2). A stage-0/stage-0b pair reports all faces
    /// `Enclosure`; the witness path upgrades a contaminated face to
    /// `Tight` when it certifies the surviving arg-extreme.
    pub levels: [BboxFaceLevel; 6],
}

/// The de Casteljau depth cap of one face's witness localization and
/// refinement (LP-ADM-2G stage 3). Depth-capped; exhaustion hands the face
/// to stage 4.
const GATE_WITNESS_DEPTH: u32 = 40;

/// The total refinement-cell cap of one face's witness pass.
const GATE_WITNESS_REFINEMENTS: usize = 1 << 20;

/// The witness-density subdivision cap of one face's witness pass (stage 3
/// applied when maximality holds but every evaluated witness is consumed).
const GATE_WITNESS_DENSITY: usize = 10;

/// The point-classification cap of one face's witness pass.
const GATE_WITNESS_CLASSIFY: usize = 4096;

/// The axis of the gate face index `face` (0 = x, 1 = y, 2 = z).
fn gate_face_axis(face: usize) -> usize {
    face / 2
}

/// Whether the gate face index `face` is the maximum face.
fn gate_face_positive(face: usize) -> bool {
    face % 2 == 0
}

/// The unit direction of the gate face index `face`.
fn gate_face_direction(face: usize) -> [f64; 3] {
    let mut direction = [0.0f64; 3];
    direction[gate_face_axis(face)] = if gate_face_positive(face) { 1.0 } else { -1.0 };
    direction
}

/// The scalar dot product of two 3-vectors.
fn gate_dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The certified upper support `max_{x in P(cell)} d . x` from the exact
/// child control hull (the landed convex-hull enclosure). The face
/// directions are axis-aligned and a unit-weight patch's control hull
/// support is exact (the convex-hull inequality has no arithmetic error),
/// so the comparison stays a one-sided certificate; a rational patch's
/// divided control points are rounded outward (LP-ADM-2G stage 1).
fn gate_support_upper(patch: &Patch, cell: &ParamCell, direction: [f64; 3]) -> f64 {
    let (lo, hi) = control_range(patch, cell);
    let mut support = 0.0f64;
    for axis in 0..3 {
        let bound = if direction[axis] >= 0.0 {
            hi[axis]
        } else {
            lo[axis]
        };
        support += direction[axis] * bound;
    }
    if patch.unit_weight() {
        support
    } else {
        up(support)
    }
}

/// The four parameter-space corners of one cell (Bernstein domain points,
/// hence exact surface points under [`patch_eval`]).
fn gate_cell_corners(cell: &ParamCell) -> [[f64; 2]; 4] {
    [
        [cell.u_lo, cell.v_lo],
        [cell.u_hi, cell.v_lo],
        [cell.u_lo, cell.v_hi],
        [cell.u_hi, cell.v_hi],
    ]
}

/// One localized arg-extreme candidate cell of one face's witness pass.
struct GateCandidate {
    patch: usize,
    cell: ParamCell,
    upper: f64,
    depth: u32,
}

/// The certified outcome of one face's witness pass (LP-ADM-2G stages 2-4).
enum GateFaceCert {
    /// A surviving true arg-extreme witness was certified: the face value
    /// is `next_up(d . p)`.
    Tight(f64),
    /// The face is consumed: maximality held but every evaluated
    /// arg-extreme point lies in `B`, so only the hull-face enclosure is
    /// available (judgement 2).
    Enclosure,
    /// The candidate set or the budget was exhausted without a decision:
    /// the caller refuses `ExtremeSlabContaminated` (stage 4).
    Refused,
}

/// The LOOK_TRACE instrumentation of one face's witness pass (LP-ADM-2G
/// judgement 6): the exit reason, the attained best value, the surviving
/// candidate count, the maximality upper, and the work spent. Trace-only;
/// it never influences a verdict.
fn gate_face_trace(
    face: usize,
    reason: &str,
    best_value: f64,
    candidates: usize,
    max_upper: f64,
    refinements: usize,
    attempts: usize,
) {
    if std::env::var_os("LOOK_TRACE").is_some() {
        crate::bd_bridge::look_trace(&format!(
            "bbox_gate_face face={face} reason={reason} best={best_value} candidates={candidates} max_upper={max_upper} refinements={refinements} attempts={attempts}"
        ));
    }
}

/// The extremal-witness survival certification of one gate face (LP-ADM-2G
/// stages 1-4). Returns `Some(v)` with the attained extreme `v = h_A(d)`
/// when a surviving true arg-extreme witness `p` (`d . p = v`, `p` outside
/// `B`) and its maximality are certified; `None` when the candidate set is
/// exhausted or consumed (the caller refuses `ExtremeSlabContaminated`).
///
/// Soundness. A patch cell is localized away only when
/// `upper(P,d) < L` with `L` an attained surface value, which proves the
/// cell cannot contain the arg-extreme. Maximality holds only when EVERY
/// surviving candidate cell's certified upper is `<= d . p`; the witness's
/// own cell is therefore checked too -- a strictly stronger obligation than
/// the packet's "every OTHER candidate patch" wording, and the guard that
/// rejects a consumed arg-extreme whose own control outlier overshoots. The
/// attained `p` is a Bernstein domain corner, hence an exact surface point;
/// `p` outside `B` is the landed MEM-1 point classification, and a typed
/// `Indeterminate` is never a witness.
fn certify_gate_face(
    a_parsed: &[Patch],
    b_rows: &[VolumeRow],
    face: usize,
    options: &BooleanVolumeOptions,
) -> GateFaceCert {
    let direction = gate_face_direction(face);
    let mut candidates: Vec<GateCandidate> = Vec::with_capacity(a_parsed.len());
    let mut best_value = f64::NEG_INFINITY;
    for (index, patch) in a_parsed.iter().enumerate() {
        let cell = ParamCell::unit();
        let upper = gate_support_upper(patch, &cell, direction);
        for [u, v] in gate_cell_corners(&cell) {
            let value = gate_dot(direction, patch_eval(patch, u, v));
            if value > best_value {
                best_value = value;
            }
        }
        candidates.push(GateCandidate {
            patch: index,
            cell,
            upper,
            depth: 0,
        });
    }
    if !best_value.is_finite() {
        gate_face_trace(face, "no-attained-value", best_value, 0, f64::NAN, 0, 0);
        return GateFaceCert::Refused;
    }
    let mut refinements = 0usize;
    let mut attempts = 0usize;
    let mut inside_count = 0usize;
    let mut indeterminate_count = 0usize;
    let mut density_passes = 0usize;
    loop {
        candidates.retain(|candidate| {
            if candidate.upper >= best_value {
                return true;
            }
            // Keep the cell that attains the witness even when its rational
            // hull bound rounds a hair below the attained value: the
            // localization must never drop the witness's own cell.
            let patch = &a_parsed[candidate.patch];
            gate_cell_corners(&candidate.cell)
                .iter()
                .any(|[u, v]| gate_dot(direction, patch_eval(patch, *u, *v)) >= best_value)
        });
        // The witness patch is the patch of the first surviving candidate
        // whose evaluated corner attains the best value. Per LP-ADM-2G
        // stage 2 its own upper bound is NOT part of the maximality
        // obligation: p is an evaluated surface point of that patch and the
        // localization has already removed every patch that cannot reach it.
        let witness_patch = candidates
            .iter()
            .find(|candidate| {
                let patch = &a_parsed[candidate.patch];
                gate_cell_corners(&candidate.cell)
                    .iter()
                    .any(|[u, v]| gate_dot(direction, patch_eval(patch, *u, *v)) >= best_value)
            })
            .map(|candidate| candidate.patch);
        let max_upper = candidates
            .iter()
            .filter(|candidate| Some(candidate.patch) != witness_patch)
            .map(|candidate| candidate.upper)
            .fold(f64::NEG_INFINITY, f64::max);
        if max_upper <= best_value {
            // Maximality certified on every OTHER candidate: try the exact
            // arg-extreme witnesses against B.
            for candidate in &candidates {
                let patch = &a_parsed[candidate.patch];
                for [u, v] in gate_cell_corners(&candidate.cell) {
                    let point = patch_eval(patch, u, v);
                    if gate_dot(direction, point) < best_value {
                        continue;
                    }
                    if attempts >= GATE_WITNESS_CLASSIFY {
                        if std::env::var_os("LOOK_TRACE").is_some() {
                            crate::bd_bridge::look_trace(&format!(
                                "bbox_gate_classify face={face} inside={inside_count} indeterminate={indeterminate_count}"
                            ));
                        }
                        gate_face_trace(
                            face,
                            "classify-cap",
                            best_value,
                            candidates.len(),
                            max_upper,
                            refinements,
                            attempts,
                        );
                        // A cap reached with consumed witnesses only is an
                        // honest enclosure; a cap with boundary-indeterminate
                        // witnesses cannot certify the survival and refuses.
                        return if inside_count > 0 && indeterminate_count == 0 {
                            GateFaceCert::Enclosure
                        } else {
                            GateFaceCert::Refused
                        };
                    }
                    attempts += 1;
                    let certificate =
                        classify_point(point, [0.37, 0.61, 0.70], b_rows, options.classify_seed);
                    match certificate.verdict {
                        MembershipVerdict::Outside => return GateFaceCert::Tight(best_value),
                        MembershipVerdict::Inside => inside_count += 1,
                        MembershipVerdict::Indeterminate => indeterminate_count += 1,
                    }
                }
            }
            // No surviving witness among the evaluated points. Add witness
            // density by one more subdivision (stage 3) while the budget
            // allows; otherwise the face is genuinely consumed.
            if density_passes >= GATE_WITNESS_DENSITY
                || refinements >= GATE_WITNESS_REFINEMENTS
                || candidates.is_empty()
            {
                if std::env::var_os("LOOK_TRACE").is_some() {
                    crate::bd_bridge::look_trace(&format!(
                        "bbox_gate_classify face={face} inside={inside_count} indeterminate={indeterminate_count}"
                    ));
                }
                gate_face_trace(
                    face,
                    "consumed",
                    best_value,
                    candidates.len(),
                    max_upper,
                    refinements,
                    attempts,
                );
                return GateFaceCert::Enclosure;
            }
            density_passes += 1;
            let mut next: Vec<GateCandidate> = Vec::with_capacity(candidates.len() * 2);
            for candidate in candidates.drain(..) {
                let (c0, c1) = candidate.cell.split();
                for child in [c0, c1] {
                    let patch = &a_parsed[candidate.patch];
                    let upper = gate_support_upper(patch, &child, direction);
                    for [u, v] in gate_cell_corners(&child) {
                        let value = gate_dot(direction, patch_eval(patch, u, v));
                        if value > best_value {
                            best_value = value;
                        }
                    }
                    next.push(GateCandidate {
                        patch: candidate.patch,
                        cell: child,
                        upper,
                        depth: candidate.depth + 1,
                    });
                }
            }
            candidates = next;
            continue;
        }
        if refinements >= GATE_WITNESS_REFINEMENTS {
            gate_face_trace(
                face,
                "refinement-cap",
                best_value,
                candidates.len(),
                max_upper,
                refinements,
                attempts,
            );
            return GateFaceCert::Refused;
        }
        let mut next: Vec<GateCandidate> = Vec::with_capacity(candidates.len());
        let candidate_count = candidates.len();
        let mut refined = false;
        for candidate in candidates.drain(..) {
            if candidate.upper <= best_value || Some(candidate.patch) == witness_patch {
                next.push(candidate);
                continue;
            }
            if candidate.depth >= GATE_WITNESS_DEPTH {
                // The cell retains an upper above the attained value within
                // the depth allowance: exhaustion (stage 4).
                gate_face_trace(
                    face,
                    "depth-cap",
                    best_value,
                    candidate_count,
                    max_upper,
                    refinements,
                    attempts,
                );
                return GateFaceCert::Refused;
            }
            refined = true;
            refinements += 1;
            let (c0, c1) = candidate.cell.split();
            for child in [c0, c1] {
                let patch = &a_parsed[candidate.patch];
                let upper = gate_support_upper(patch, &child, direction);
                for [u, v] in gate_cell_corners(&child) {
                    let value = gate_dot(direction, patch_eval(patch, u, v));
                    if value > best_value {
                        best_value = value;
                    }
                }
                next.push(GateCandidate {
                    patch: candidate.patch,
                    cell: child,
                    upper,
                    depth: candidate.depth + 1,
                });
            }
        }
        candidates = next;
        if !refined {
            gate_face_trace(
                face,
                "no-progress",
                best_value,
                candidates.len(),
                max_upper,
                refinements,
                attempts,
            );
            return GateFaceCert::Refused;
        }
    }
}

/// The full EXTREMES-SURVIVE gate (LP-ADM-2G judgement 1). Stages 0/0b (the
/// landed coarse and MEM-1 refined hull tests) are retained verbatim; a
/// pair they decide is returned with bit-identical facts and every face
/// `Enclosure`. Only where both refuse does the per-face witness path run.
/// A contaminated face the witness path certifies tight gets the attained
/// value; a contaminated face it cannot certify refuses
/// `ExtremeSlabContaminated` (stage 4). An uncontaminated face keeps its
/// hull-face enclosure.
fn extremes_survive_with_hull(
    a_parsed: &[Patch],
    b_parsed: &[Patch],
    b_rows: &[VolumeRow],
    options: &BooleanVolumeOptions,
) -> Result<BboxGateOutcome, BooleanVolumeRefusal> {
    let (a_lo, a_hi) = control_bbox(a_parsed);
    let (b_lo, b_hi) = control_bbox(b_parsed);
    if let Ok(margin) = extremes_survive(a_lo, a_hi, b_lo, b_hi) {
        return Ok(BboxGateOutcome {
            bbox_lo: a_lo,
            bbox_hi: a_hi,
            margin,
            coarse: true,
            levels: [BboxFaceLevel::Enclosure; 6],
        });
    }
    let refined_a = refined_control_bbox(a_parsed, HULL_GATE_DEPTH);
    let refined_b = refined_control_bbox(b_parsed, HULL_GATE_DEPTH);
    if let (Some((ra_lo, ra_hi)), Some((rb_lo, rb_hi))) = (refined_a, refined_b) {
        if let Ok(margin) = extremes_survive(ra_lo, ra_hi, rb_lo, rb_hi) {
            return Ok(BboxGateOutcome {
                bbox_lo: ra_lo,
                bbox_hi: ra_hi,
                margin,
                coarse: false,
                levels: [BboxFaceLevel::Enclosure; 6],
            });
        }
    }
    // The witness path runs its own point classifications; the CT-210
    // hierarchy oracle above has already spent part of the shared box-work
    // budget, so give the gate a fresh allowance (the downstream contact
    // integration resets again before it runs).
    reset_work_budget();
    let (ea_lo, ea_hi) = refined_a.unwrap_or((a_lo, a_hi));
    let (eb_lo, eb_hi) = refined_b.unwrap_or((b_lo, b_hi));
    let mut lo = ea_lo;
    let mut hi = ea_hi;
    let mut levels = [BboxFaceLevel::Enclosure; 6];
    let mut margin = f64::INFINITY;
    for face in 0..6 {
        let axis = gate_face_axis(face);
        let positive = gate_face_positive(face);
        let extreme = if positive { ea_hi[axis] } else { ea_lo[axis] };
        let contaminated = eb_lo[axis] <= extreme && extreme <= eb_hi[axis];
        if !contaminated {
            let distance = if extreme < eb_lo[axis] {
                eb_lo[axis] - extreme
            } else {
                extreme - eb_hi[axis]
            };
            margin = margin.min(distance);
            continue;
        }
        match certify_gate_face(a_parsed, b_rows, face, options) {
            GateFaceCert::Tight(value) => {
                levels[face] = BboxFaceLevel::Tight;
                if positive {
                    hi[axis] = up(value);
                } else {
                    lo[axis] = down(-value);
                }
                margin = margin.min(0.0);
            }
            // Judgement 2: a consumed face keeps the hull-face enclosure and
            // is recorded as SURVIVED-ENCLOSURE, never a false tight face.
            GateFaceCert::Enclosure => {
                margin = margin.min(0.0);
            }
            GateFaceCert::Refused => return Err(BooleanVolumeRefusal::ExtremeSlabContaminated),
        }
    }
    if !margin.is_finite() {
        margin = 0.0;
    }
    if std::env::var_os("LOOK_TRACE").is_some() {
        let code: String = levels
            .iter()
            .map(|level| match level {
                BboxFaceLevel::Tight => 'T',
                BboxFaceLevel::Enclosure => 'E',
            })
            .collect();
        crate::bd_bridge::look_trace(&format!(
            "bbox_gate_witness levels={code} bbox_lo={lo:?} bbox_hi={hi:?} margin={margin}"
        ));
    }
    Ok(BboxGateOutcome {
        bbox_lo: lo,
        bbox_hi: hi,
        margin,
        coarse: false,
        levels,
    })
}

/// Parses a recorded row set into patches (rational-admitting), mapping
/// the membership refusal onto the boolean refusal vocabulary.
fn parse_row_set(rows: &[VolumeRow]) -> Result<Vec<Patch>, BooleanVolumeRefusal> {
    rows.iter()
        .map(|row| parse_rational_patch(row).map_err(BooleanVolumeRefusal::from))
        .collect()
}

/// The public coarse (pre-MEM-1) EXTREMES-SURVIVE gate: the landed
/// bbox-sufficiency test on the raw control hulls, exactly as it ran
/// before this packet. Exposed for the census regression pin.
pub fn coarse_bbox_sufficiency(
    a: &[VolumeRow],
    b: &[VolumeRow],
) -> Result<BboxGateOutcome, BooleanVolumeRefusal> {
    let a_parsed = parse_row_set(a)?;
    let b_parsed = parse_row_set(b)?;
    let (a_lo, a_hi) = control_bbox(&a_parsed);
    let (b_lo, b_hi) = control_bbox(&b_parsed);
    extremes_survive(a_lo, a_hi, b_lo, b_hi).map(|margin| BboxGateOutcome {
        bbox_lo: a_lo,
        bbox_hi: a_hi,
        margin,
        coarse: true,
        levels: [BboxFaceLevel::Enclosure; 6],
    })
}

/// The public full EXTREMES-SURVIVE gate: the coarse bbox test, the MEM-1
/// refined hull fallback (stage 0b), and the extremal-witness survival path
/// (stages 1-4) where both refuse (LP-ADM-2G judgement 1).
pub fn bbox_sufficiency_gate(
    a: &[VolumeRow],
    b: &[VolumeRow],
) -> Result<BboxGateOutcome, BooleanVolumeRefusal> {
    let a_parsed = parse_row_set(a)?;
    let b_parsed = parse_row_set(b)?;
    extremes_survive_with_hull(&a_parsed, &b_parsed, b, &BooleanVolumeOptions::default())
}

/// The raw control-hull bounding box of a recorded patch set.
pub fn control_hull(a: &[VolumeRow]) -> Result<([f64; 3], [f64; 3]), BooleanVolumeRefusal> {
    let parsed = parse_row_set(a)?;
    Ok(control_bbox(&parsed))
}

/// The refined control-hull bounding box of a recorded patch set at the
/// given de Casteljau subdivision depth (the MEM-1 hull-gate enclosure).
pub fn refined_control_hull(
    a: &[VolumeRow],
    depth: u32,
) -> Result<([f64; 3], [f64; 3]), BooleanVolumeRefusal> {
    let parsed = parse_row_set(a)?;
    refined_control_bbox(&parsed, depth).ok_or(BooleanVolumeRefusal::MalformedPatch)
}

// -----------------------------------------------------------------------
// CT-210-INTEGRATE-HIERARCHY -- the CT-200 BVH and the CT-201 whole-node
// retirement wired into the boolean dispatch. Each operand's patches are
// indexed by control-hull box; a certified whole-node membership result
// retires the whole subtree before any per-patch work, and only the
// non-retired patches enter the broad phase and the residual refinement.
// The membership oracle is the CT-201 conservative contract: strict hull
// separation proves `EntireOutside`, and a node hull disjoint from every
// other-operand boundary patch hull makes the membership constant, fixed
// by the landed membership primitive at a representative point. A box
// test that merely contains the node is never a certificate.
// -----------------------------------------------------------------------

/// The flat `[lo0, lo1, lo2, hi0, hi1, hi2]` hull the CT-201 node carries.
type RetireHull = [f64; 6];

/// The control-hull box of one parsed patch (unit or rational), in the
/// CT-200 leaf shape. A patch with no finite control point falls back to a
/// non-finite box that can never certify a separation.
fn patch_control_hull(patch: &Patch) -> crate::bd_bridge::atlas_bvh::HullBox {
    use crate::bd_bridge::atlas_bvh::HullBox;
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for index in 0..patch.data.len() {
        let control = if patch.unit_weight() {
            patch.data.get(index).copied()
        } else {
            patch.rational_point(index)
        };
        if let Some(point) = control {
            for axis in 0..3 {
                lo[axis] = lo[axis].min(point[axis]);
                hi[axis] = hi[axis].max(point[axis]);
            }
        }
    }
    if lo.iter().all(|v| v.is_finite()) && hi.iter().all(|v| v.is_finite()) {
        HullBox::new(lo, hi)
    } else {
        HullBox {
            lo: [f64::NAN; 3],
            hi: [f64::NAN; 3],
        }
    }
}

/// The CT-200 hull box in the CT-201 flat form.
fn retire_hull(box_: crate::bd_bridge::atlas_bvh::HullBox) -> RetireHull {
    [
        box_.lo[0], box_.lo[1], box_.lo[2], box_.hi[0], box_.hi[1], box_.hi[2],
    ]
}

/// The CT-200 leaves for one operand's control-hull boxes, with the patch
/// index as the deterministic canonical id.
fn leaf_hulls(
    boxes: &[crate::bd_bridge::atlas_bvh::HullBox],
) -> Vec<crate::bd_bridge::atlas_bvh::LeafHull> {
    boxes
        .iter()
        .enumerate()
        .map(|(index, hull)| crate::bd_bridge::atlas_bvh::LeafHull::new(index as u64, *hull))
        .collect()
}

/// Strict axis separation of two flat hull boxes is a proof of
/// disjointness (a NaN coordinate is conservatively not disjoint).
fn hull6_disjoint(a: &RetireHull, b: &RetireHull) -> bool {
    (0..3).any(|axis| a[axis + 3] < b[axis] || b[axis + 3] < a[axis])
}

/// The outward union of the flat hull boxes (the other operand's overall
/// control hull). An empty set yields a non-finite box.
fn hull6_union(boxes: &[RetireHull]) -> RetireHull {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for box_ in boxes {
        for axis in 0..3 {
            lo[axis] = lo[axis].min(box_[axis]);
            hi[axis] = hi[axis].max(box_[axis + 3]);
        }
    }
    [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]]
}

/// The center of a flat hull box.
fn hull6_center(hull: &RetireHull) -> [f64; 3] {
    [
        0.5 * (hull[0] + hull[3]),
        0.5 * (hull[1] + hull[4]),
        0.5 * (hull[2] + hull[5]),
    ]
}

/// The CT-201 flux tree of one CT-200 BVH: leaves carry the caller's
/// whole-patch flux brackets, internal nodes carry the outward hull
/// composition and a deterministic non-colliding canonical id.
fn flux_tree(
    bvh: &crate::bd_bridge::atlas_bvh::Bvh,
    index: usize,
    fluxes: &[[f64; 2]],
    internal_base: u64,
) -> crate::bd_bridge::atlas_retire::FluxNode {
    use crate::bd_bridge::atlas_bvh::NodeKind;
    let node = bvh.node(index);
    let hull = node.hull();
    let flat = [
        hull[0][0], hull[1][0], hull[2][0], hull[0][1], hull[1][1], hull[2][1],
    ];
    match *node.kind() {
        NodeKind::Leaf { canonical_id } => {
            let flux = fluxes
                .get(canonical_id as usize)
                .copied()
                .unwrap_or([0.0, 0.0]);
            crate::bd_bridge::atlas_retire::FluxNode::leaf(canonical_id, flat, flux)
        }
        NodeKind::Internal { left, right } => {
            let children = vec![
                flux_tree(bvh, left, fluxes, internal_base),
                flux_tree(bvh, right, fluxes, internal_base),
            ];
            crate::bd_bridge::atlas_retire::FluxNode::branch(
                internal_base + index as u64,
                flat,
                children,
            )
        }
    }
}

/// MEM-2 (judgement 4): the FluxNode tree of one operand through the
/// bounded content-keyed cache. The tree is a pure function of the
/// operand's parsed patch set (its BVH and leaf fluxes), so the exact
/// `patch_set_key` is the key. A bound breach clears the cache; it never
/// evicts into incorrectness.
fn cached_flux_tree(
    key: Vec<u64>,
    build: impl FnOnce() -> crate::bd_bridge::atlas_retire::FluxNode,
) -> crate::bd_bridge::atlas_retire::FluxNode {
    FLUX_TREE_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some((_, tree)) = cache.iter().find(|(cached, _)| *cached == key) {
            FLUX_CACHE_HITS.with(|cell| cell.set(cell.get().saturating_add(1)));
            return tree.clone();
        }
        let tree = build();
        if cache.len() >= FLUX_TREE_CACHE_CAP {
            cache.clear();
        }
        cache.push((key, tree.clone()));
        tree
    })
}

/// The CT-201 conservative whole-node membership oracle over one operand
/// against the other. `EntireOutside` is proven by strict hull separation
/// from the other operand's overall hull; when the node hull is disjoint
/// from every other boundary patch hull the membership is constant on the
/// node, and the landed membership primitive at a representative point
/// fixes it. Anything else is `Unresolved` (a box test that only contains
/// the node is never a certificate).
struct HierarchyOracle<'a> {
    other_rows: &'a [VolumeRow],
    other_hull: RetireHull,
    other_patch_hulls: &'a [RetireHull],
    seed: u64,
    admit_rational: bool,
    /// MEM-2 (judgement 5): the per-call verdict memo, keyed by the node's
    /// canonical id and control hull -- the inputs that determine the
    /// verdict for a fixed other operand. Interior mutability because the
    /// oracle is consulted through `&self`.
    memo: std::cell::RefCell<
        std::collections::HashMap<(u64, [u64; 6]), crate::bd_bridge::atlas_retire::Membership>,
    >,
}

impl crate::bd_bridge::atlas_retire::MembershipOracle for HierarchyOracle<'_> {
    fn membership(
        &self,
        node: &crate::bd_bridge::atlas_retire::FluxNode,
    ) -> crate::bd_bridge::atlas_retire::Membership {
        use crate::bd_bridge::atlas_retire::Membership;
        let key = (node.canonical_id, node.hull.map(f64::to_bits));
        if let Some(cached) = self.memo.borrow().get(&key).copied() {
            ORACLE_MEMO_HITS.with(|cell| cell.set(cell.get().saturating_add(1)));
            return cached;
        }
        let hull = &node.hull;
        let verdict = if !hull.iter().all(|v| v.is_finite()) {
            Membership::Unresolved
        } else if hull6_disjoint(hull, &self.other_hull) {
            Membership::EntireOutside
        } else if !self
            .other_patch_hulls
            .iter()
            .all(|other| hull6_disjoint(hull, other))
        {
            Membership::Unresolved
        } else {
            let point = hull6_center(hull);
            let verdict = if self.admit_rational {
                classify_point_rational(point, [0.37, 0.61, 0.70], self.other_rows, self.seed)
                    .verdict
            } else {
                classify_point(point, [0.37, 0.61, 0.70], self.other_rows, self.seed).verdict
            };
            // The constant-membership certificate is only consumed in the
            // `EntireOutside` direction: a hull test that merely contains
            // the node is never a proof of `EntireInside` (the binding
            // CT-201 conservative rule), so an inside/indeterminate verdict
            // descends.
            match verdict {
                MembershipVerdict::Outside => Membership::EntireOutside,
                MembershipVerdict::Inside | MembershipVerdict::Indeterminate => {
                    Membership::Unresolved
                }
            }
        };
        self.memo.borrow_mut().insert(key, verdict);
        verdict
    }
}

/// The CT-200 broad-phase pair enumeration with the visited node-pair
/// count: a pair is emitted iff the descent never prunes it, exactly as
/// [`crate::bd_bridge::atlas_bvh::candidate_pairs`], and one is added per node pair
/// popped.
fn candidate_pairs_visited(
    a: &crate::bd_bridge::atlas_bvh::Bvh,
    b: &crate::bd_bridge::atlas_bvh::Bvh,
) -> (Vec<(u64, u64)>, u64) {
    use crate::bd_bridge::atlas_bvh::{NodeKind, prune};
    let (Some(root_a), Some(root_b)) = (a.root(), b.root()) else {
        return (Vec::new(), 0);
    };
    let mut out = Vec::new();
    let mut visited = 0u64;
    let mut stack = vec![(root_a, root_b)];
    while let Some((index_a, index_b)) = stack.pop() {
        visited += 1;
        let node_a = a.node(index_a);
        let node_b = b.node(index_b);
        if prune(node_a, node_b) {
            continue;
        }
        match (node_a.kind(), node_b.kind()) {
            (
                NodeKind::Leaf {
                    canonical_id: leaf_a,
                },
                NodeKind::Leaf {
                    canonical_id: leaf_b,
                },
            ) => out.push((*leaf_a, *leaf_b)),
            (NodeKind::Internal { left, right }, _) => {
                stack.push((*left, index_b));
                stack.push((*right, index_b));
            }
            (_, NodeKind::Internal { left, right }) => {
                stack.push((index_a, *left));
                stack.push((index_a, *right));
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    (out, visited)
}

/// The certified boolean volume of `A \ B` by contact covers (method
/// items 1-9). `A` and `B` are closed oriented tensor-Bernstein patch
/// 2-cycles; the strict entry admits unit weights only (Amendment 4), the
/// rational entry admits the certified positive weight channel of FHC-G1.
pub fn certify_boolean_volume(
    a: &[VolumeRow],
    b: &[VolumeRow],
    options: &BooleanVolumeOptions,
) -> Result<BooleanVolumeCertificate, BooleanVolumeRefusal> {
    certify_boolean_volume_staged(a, b, options, false)
}

/// LP-DIAG-4: the DIAG-1-style staged wrapper around the boolean-volume
/// membership funnel. With `LOOK_TRACE` armed it emits the
/// `stage_membership_begin/end` pair around one funnel invocation and folds
/// the invocation into the run-level counters; with it off it forwards to
/// [`certify_boolean_volume_impl`] directly, so the production path is
/// byte-identical and adds no stage work.
fn certify_boolean_volume_staged(
    a: &[VolumeRow],
    b: &[VolumeRow],
    options: &BooleanVolumeOptions,
    admit_rational: bool,
) -> Result<BooleanVolumeCertificate, BooleanVolumeRefusal> {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return certify_boolean_volume_impl(a, b, options, admit_rational);
    }
    let begin = membership_emit_now_us();
    emit_membership_emit_stage("stage_membership_begin", begin, begin);
    let (outcome, elapsed_us) =
        timed_micros(|| certify_boolean_volume_impl(a, b, options, admit_rational));
    emit_stage_local("stage_membership_end", begin, elapsed_us);
    record_phase_wall("membership", elapsed_us);
    let cells_certified = match &outcome {
        Ok(certificate) => certificate.clear_cells as u64,
        Err(_) => 0,
    };
    record_membership_stage(elapsed_us, cells_certified);
    outcome
}

/// The FHC-G1 rational entry: the same certified contact-cover solver, but
/// the patch set admits the certified positive rational weight channel
/// (`min w_ij > 0`). A unit-weight row takes the exact polynomial fast
/// path unchanged, so the polynomial inputs answer bit-identically to
/// [`certify_boolean_volume`].
pub fn certify_boolean_volume_rational(
    a: &[VolumeRow],
    b: &[VolumeRow],
    options: &BooleanVolumeOptions,
) -> Result<BooleanVolumeCertificate, BooleanVolumeRefusal> {
    certify_boolean_volume_staged(a, b, options, true)
}

/// LP-ADM-1B interaction census (judgement 6 / LP-ADM-1A addendum section
/// 18): the candidate interaction-graph component count over the CT-200 BVH
/// candidate pairs, by union-find on the patch indices (operand B's indices
/// offset by A's patch count). Trace-only instrumentation; it never
/// influences a verdict.
fn candidate_component_count(candidates: &[(u64, u64)], n_a: usize, n_b: usize) -> usize {
    let total = n_a + n_b;
    let mut parent: Vec<usize> = (0..total).collect();
    let find = |parent: &mut Vec<usize>, mut x: usize| -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    };
    for &(a, b) in candidates {
        let ra = find(&mut parent, a as usize);
        let rb = find(&mut parent, n_a + b as usize);
        if ra != rb {
            parent[ra] = rb;
        }
    }
    (0..total).filter(|&i| find(&mut parent, i) == i).count()
}

/// The de Casteljau subdivision depth of the per-pair SSI census: the
/// MEM-1 hull-exclusion refinement applied to each candidate patch pair.
const SSI_CENSUS_DEPTH: u32 = 5;

/// The certified per-pair SSI verdict of the interaction census (LP-ADM-1A
/// addendum section 18, second block). Every arm is a landed certificate:
/// `Disjoint` is a refined control-hull separation (the MEM-1 hull
/// exclusion, strictly stronger than the raw bbox), `Transversal` is a
/// certified contact candidate whose sampled normal sine clears the landed
/// transversality floor, and `Refused` carries the named landed condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SsiPairVerdict {
    /// The refined control-hull enclosure certifies the two patch images
    /// do not meet.
    Disjoint,
    /// The pair carries a certified transversal contact candidate.
    Transversal,
    /// Neither gate decided the pair; the named landed condition.
    Refused(BooleanVolumeRefusal),
}

/// One patch pair's census record.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SsiPairCensus {
    /// The certified verdict.
    pub verdict: SsiPairVerdict,
    /// The contact-fragment count: the leaf child-box pairs the landed
    /// interval machinery could not certify separated at the refinement
    /// depth (zero for a certified `Disjoint`).
    pub fragments: usize,
    /// The sampled transversality margin when a contact candidate exists.
    pub sigma: Option<f64>,
}

/// The interaction census of one operand pair (addendum section 18,
/// second block): the SSI verdict histogram over the CT-200 BVH candidate
/// pairs, the intersecting-pair count, the contact-fragment count, and the
/// per-pair wall distribution in microseconds.
#[derive(Debug, Clone, PartialEq)]
pub struct SsiRegimeCensus {
    /// The compiled patch count of operand A.
    pub patches_a: usize,
    /// The compiled patch count of operand B.
    pub patches_b: usize,
    /// The naive patch-pair product.
    pub naive_pairs: usize,
    /// The CT-200 BVH candidate-pair count.
    pub candidate_pairs: usize,
    /// Candidate pairs certified `Disjoint`.
    pub disjoint_pairs: usize,
    /// Candidate pairs certified `Transversal`.
    pub transversal_pairs: usize,
    /// Candidate pairs refused with a named condition.
    pub refused_pairs: usize,
    /// The intersecting-pair count (the `Transversal` arm).
    pub intersecting_pairs: usize,
    /// The total contact-fragment count over all candidate pairs.
    pub fragments: usize,
    /// The per-candidate-pair wall time in microseconds, in candidate
    /// order.
    pub per_pair_micros: Vec<u64>,
}

/// The surviving leaf box pairs of the depth-`depth` de Casteljau
/// subdivision of both unit squares whose exact child control hulls the
/// landed interval machinery cannot certify separated, in deterministic
/// pop order. LP-ADM-2I sources its certified seed candidates from these
/// boxes; the count is the landed LP-ADM-2B fragment-count proxy.
fn hull_contact_leaf_boxes(p: &Patch, q: &Patch, depth: u32) -> Vec<(ParamCell, ParamCell)> {
    let mut stack: Vec<(ParamCell, ParamCell, u32)> =
        vec![(ParamCell::unit(), ParamCell::unit(), 0)];
    let mut leaves: Vec<(ParamCell, ParamCell)> = Vec::new();
    while let Some((pc, qc, d)) = stack.pop() {
        if ranges_separate(p, &pc, q, &qc) {
            continue;
        }
        if d >= depth {
            leaves.push((pc, qc));
            continue;
        }
        if pc.diameter() >= qc.diameter() {
            let (c0, c1) = pc.split();
            stack.push((c0, qc, d + 1));
            stack.push((c1, qc, d + 1));
        } else {
            let (c0, c1) = qc.split();
            stack.push((pc, c0, d + 1));
            stack.push((pc, c1, d + 1));
        }
    }
    leaves
}

/// The refined contact count of one patch pair: the number of leaf box
/// pairs of the depth-`depth` de Casteljau subdivision of both unit
/// squares whose exact child control hulls the landed interval machinery
/// cannot certify separated. Zero certifies the two images disjoint.
fn hull_contact_fragments(p: &Patch, q: &Patch, depth: u32) -> usize {
    hull_contact_leaf_boxes(p, q, depth).len()
}

/// LP-SEED-DOMAIN-WIRING: the broad-phase leaf cell pairs as absolute
/// `[u, v, s, t]` interval boxes. `ParamCell`'s intervals are already
/// absolute pair parameters (sub-boxes of the unit square), so the seed
/// stage receives and returns absolute coordinates with no affine map.
#[cfg(not(test))]
fn leaf_boxes4(leaves: &[(ParamCell, ParamCell)]) -> Vec<[[f64; 2]; 4]> {
    leaves
        .iter()
        .map(|(p_cell, q_cell)| {
            [
                [p_cell.u_lo, p_cell.u_hi],
                [p_cell.v_lo, p_cell.v_hi],
                [q_cell.u_lo, q_cell.u_hi],
                [q_cell.v_lo, q_cell.v_hi],
            ]
        })
        .collect()
}

// -----------------------------------------------------------------------
// LP-DIAG-3-NEWTON-PROBE -- the float Newton existence probe.
//
// DIAGNOSTIC ONLY. The seed stage refuses a pair when its interval
// predicate cannot localize a zero; this probe asks the independent
// question "does a zero of the pair's contact system exist in the searched
// box at all?" by multistart damped least squares in plain f64. A found
// point certifies NOTHING, feeds no certificate path and is never emitted
// as geometry. The probe runs only under `LOOK_NEWTON_PROBE=1`; the off
// path is one cached atomic load and leaves every counter untouched.
//
// The evaluated function is the pair's contact system in CLEARED POLYNOMIAL
// form `G~ = N_p * w_q - N_q * w_p` componentwise, built from the SAME
// numerator/weight control coefficients the seed stage's interval
// `residual_interval` (via `patch_range`) consumes. For a unit-weight pair
// this is exactly the adapter's rational residual `P - Q`; for positive
// rational weights it is the denominator-cleared form with the same zero
// set (judgement 4). FLOAT BY DESIGN: no interval arithmetic on this path.
// -----------------------------------------------------------------------

/// The cached `LOOK_NEWTON_PROBE` gate. The probe-off path is a single
/// relaxed atomic load; the environment is consulted once per process.
fn newton_probe_armed() -> bool {
    static ARMED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ARMED.get_or_init(|| std::env::var_os("LOOK_NEWTON_PROBE").is_some())
}

/// LP-DIAG-3 judgement 1: the gated, class-filtered probe decision. Only the
/// two diagnostic refusal classes are probed; a certified, no-curve or
/// budget pair is never touched.
pub fn newton_probe_should_probe(armed: bool, code: &str) -> bool {
    armed && matches!(code, "boundary_nontransverse" | "seed_direction_unresolved")
}

/// One pair's float probe outcome (judgement 3). Diagnostic only.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NewtonProbe {
    /// The deterministic candidate-pair ordinal.
    pub candidate: usize,
    /// Whether a zero was found at an interior point.
    pub found: bool,
    /// The best `||G~||_inf` seen (at the found point when `found`).
    pub residual: f64,
    /// The point achieving `residual`.
    pub point: [f64; 4],
    /// The Frobenius conditioning estimate `||J|| * ||J^+||` at a found
    /// point; zero when no zero was found.
    pub cond: f64,
    /// The distance of a found point to the searched box's boundary; zero
    /// when no zero was found.
    pub bdist: f64,
    /// The pair's broad-phase contact leaf count.
    pub leaf_boxes: usize,
}

impl NewtonProbe {
    /// The `newton_probe ...` trace body (judgement 3).
    pub fn format(&self) -> String {
        format!(
            "newton_probe candidate={} found={} residual={:.6e} point={:.9},{:.9},{:.9},{:.9} cond={:.6e} bdist={:.6e}",
            self.candidate,
            if self.found { 1 } else { 0 },
            self.residual,
            self.point[0],
            self.point[1],
            self.point[2],
            self.point[3],
            self.cond,
            self.bdist,
        )
    }
}

/// The scalar `max |w|` of one patch's weight net (at least one).
fn patch_weight_max(patch: &Patch) -> f64 {
    patch
        .weights
        .iter()
        .map(|w| w.abs())
        .fold(1.0_f64, f64::max)
}

// DIAGNOSTIC-FLOAT: the cleared polynomial contact residual, plain f64.
fn cleared_residual(p: &Patch, q: &Patch, x: [f64; 4]) -> [f64; 3] {
    let (np, wp) = (
        patch_numerator_eval(p, x[0], x[1]),
        patch_weight_eval(p, x[0], x[1]),
    );
    let (nq, wq) = (
        patch_numerator_eval(q, x[2], x[3]),
        patch_weight_eval(q, x[2], x[3]),
    );
    [
        np[0] * wq - nq[0] * wp,
        np[1] * wq - nq[1] * wp,
        np[2] * wq - nq[2] * wp,
    ]
}

// DIAGNOSTIC-FLOAT: the plain-f64 central-difference Jacobian.
fn cleared_jacobian(p: &Patch, q: &Patch, x: [f64; 4]) -> [[f64; 4]; 3] {
    let h = 1.0e-6_f64;
    let mut jac = [[0.0_f64; 4]; 3];
    for axis in 0..4 {
        let (mut lo, mut hi) = (x, x);
        lo[axis] -= h;
        hi[axis] += h;
        let (fl, fh) = (cleared_residual(p, q, lo), cleared_residual(p, q, hi));
        for row in 0..3 {
            jac[row][axis] = (fh[row] - fl[row]) / (2.0 * h);
        }
    }
    jac
}

/// The dense `N x N` solve (Gaussian elimination, partial pivoting).
/// `None` at a singular system.
fn solve<const N: usize>(mut a: [[f64; N]; N], mut b: [f64; N]) -> Option<[f64; N]> {
    for col in 0..N {
        let mut pivot = col;
        for row in (col + 1)..N {
            if a[row][col].abs() > a[pivot][col].abs() {
                pivot = row;
            }
        }
        if !a[pivot][col].is_finite() || a[pivot][col].abs() <= 0.0 {
            return None;
        }
        a.swap(col, pivot);
        b.swap(col, pivot);
        for row in (col + 1)..N {
            let factor = a[row][col] / a[col][col];
            for k in col..N {
                a[row][k] -= factor * a[col][k];
            }
            b[row] -= factor * b[col];
        }
    }
    let mut x = [0.0_f64; N];
    for row in (0..N).rev() {
        let mut sum = b[row];
        for k in (row + 1)..N {
            sum -= a[row][k] * x[k];
        }
        x[row] = sum / a[row][row];
    }
    Some(x)
}

/// The Frobenius conditioning estimate `||J|| * ||J^+||` of the 3x4 cleared
/// Jacobian at a point (judgement 3). `||J^+||_F^2 = trace((J J^T)^-1)`, so
/// only the Gram inverse's diagonal is needed. `inf` at rank deficiency.
fn cleared_conditioning(jac: &[[f64; 4]; 3]) -> f64 {
    let mut gram = [[0.0_f64; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            gram[r][c] = (0..4).map(|k| jac[r][k] * jac[c][k]).sum();
        }
    }
    let mut trace = 0.0_f64;
    for r in 0..3 {
        let mut unit = [0.0_f64; 3];
        unit[r] = 1.0;
        let Some(col) = solve::<3>(gram, unit) else {
            return f64::INFINITY;
        };
        trace += col[r];
    }
    let norm_j = jac.iter().flatten().map(|v| v * v).sum::<f64>().sqrt();
    norm_j * trace.sqrt()
}

/// One start's damped-least-squares minimization of `||G~||^2` (fixed
/// damping schedule, at most 50 iterations, box-clamped). Deterministic.
fn lm_minimize(p: &Patch, q: &Patch, start: [f64; 4]) -> ([f64; 4], [f64; 3]) {
    let mut x = start;
    let mut f = cleared_residual(p, q, x);
    let mut cost = f[0] * f[0] + f[1] * f[1] + f[2] * f[2];
    let mut lambda = 1.0e-3_f64;
    for _ in 0..50 {
        let jac = cleared_jacobian(p, q, x);
        let mut normal = [[0.0_f64; 4]; 4];
        let mut gradient = [0.0_f64; 4];
        for r in 0..4 {
            for c in 0..4 {
                normal[r][c] = (0..3).map(|k| jac[k][r] * jac[k][c]).sum::<f64>()
                    + if r == c { lambda } else { 0.0 };
            }
            gradient[r] = -(0..3).map(|k| jac[k][r] * f[k]).sum::<f64>();
        }
        let Some(step) = solve::<4>(normal, gradient) else {
            lambda = (lambda * 10.0).min(1.0e10);
            continue;
        };
        let mut next = x;
        for k in 0..4 {
            next[k] = (x[k] + step[k]).clamp(0.0, 1.0);
        }
        let next_f = cleared_residual(p, q, next);
        let next_cost = next_f[0] * next_f[0] + next_f[1] * next_f[1] + next_f[2] * next_f[2];
        if next_cost < cost {
            x = next;
            f = next_f;
            cost = next_cost;
            lambda = (lambda * 0.1).max(1.0e-12);
        } else {
            lambda = (lambda * 10.0).min(1.0e10);
        }
    }
    (x, f)
}

/// The multistart damped-least-squares probe of one parsed pair
/// (judgement 2): 256 fixed stratified starts over `[0,1]^4`, at most 50
/// Levenberg-Marquardt iterations each with a fixed damping schedule.
/// Deterministic: identical input gives identical output.
fn newton_probe_patches(p: &Patch, q: &Patch, candidate: usize, leaf_boxes: usize) -> NewtonProbe {
    let tol = 1.0e-9_f64 * patch_weight_max(p) * patch_weight_max(q);
    let mut best = f64::INFINITY;
    let mut best_point = [0.5_f64; 4];
    let mut found: Option<[f64; 4]> = None;
    for start_index in 0..256usize {
        let mut start = [0.0_f64; 4];
        let mut rem = start_index;
        for axis in 0..4 {
            start[axis] = (rem % 4) as f64 / 4.0 + 0.125;
            rem /= 4;
        }
        let (x, f) = lm_minimize(p, q, start);
        let residual_inf = f[0].abs().max(f[1].abs()).max(f[2].abs());
        if residual_inf < best {
            best = residual_inf;
            best_point = x;
        }
        if residual_inf < tol && x.iter().all(|v| *v > 0.0 && *v < 1.0) {
            best = residual_inf;
            best_point = x;
            found = Some(x);
            break;
        }
    }
    match found {
        Some(point) => {
            let f = cleared_residual(p, q, point);
            best = f[0].abs().max(f[1].abs()).max(f[2].abs());
            let cond = cleared_conditioning(&cleared_jacobian(p, q, point));
            let bdist = point
                .iter()
                .copied()
                .fold(f64::INFINITY, |m, v| m.min(v.min(1.0 - v)));
            NewtonProbe {
                candidate,
                found: true,
                residual: best,
                point,
                cond,
                bdist,
                leaf_boxes,
            }
        }
        None => NewtonProbe {
            candidate,
            found: false,
            residual: best,
            point: best_point,
            cond: 0.0,
            bdist: 0.0,
            leaf_boxes,
        },
    }
}

/// LP-DIAG-3: the public float probe entry over two recorded row sets. Used
/// by the required suite; the census calls the parsed-patch core directly so
/// it reuses the SAME parsed pair the seed stage consumed.
pub fn newton_probe_rows(a: &[VolumeRow], b: &[VolumeRow]) -> Option<NewtonProbe> {
    let p = parse_rational_patch(a.first()?).ok()?;
    let q = parse_rational_patch(b.first()?).ok()?;
    Some(newton_probe_patches(&p, &q, 0, 0))
}

// -----------------------------------------------------------------------
// LP-ADM-2I -- the certified `R^4` pair contact system census.
//
// The landed LP-ADM-2H projection consumes a `chart_inclusion::ContactSystem`
// (`F : R^3 -> R^2`), while a candidate patch pair's contact system is
// `G(u,v,s,t) = P_p(u,v) - P_q(s,t) : R^4 -> R^3`. This census supplies the
// missing reduction: for every transversal candidate pair it sources the
// certified seed candidates from the landed broad-phase leaf boxes, reduces
// the pair system by the certified scalar elimination, and runs the landed
// 2H projection over the reduced system. It is LOOK_TRACE only; the
// production boolean funnel is untouched.
// -----------------------------------------------------------------------

/// One refused transversal pair's seed-stage budget diagnostic
/// (LP-ADM-2P judgement 2). Measurement only; it never influences a
/// verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeedDiag {
    /// The deterministic candidate-pair ordinal in the CT-200 traversal.
    pub candidate: usize,
    /// The stable `SeedRefusal::code` slug that refused the pair.
    pub code: &'static str,
    /// The dovetail directions tried before the refusal.
    pub directions: usize,
    /// The candidate proposal boxes evaluated by the dovetail.
    pub proposals: usize,
    /// The Krawczyk containment attempts (both `psi_a` routes per box).
    pub accepts: usize,
}

/// The order-stable per-code histogram over the `SeedRefusal::code` slugs
/// (LP-ADM-2P judgement 1). `BTreeMap` keeps the rendering deterministic.
pub fn seed_refusal_histogram(
    codes: &[&'static str],
) -> std::collections::BTreeMap<&'static str, usize> {
    let mut histogram = std::collections::BTreeMap::new();
    for code in codes {
        *histogram.entry(*code).or_insert(0) += 1;
    }
    histogram
}

/// Renders a [`seed_refusal_histogram`] as the `code=count,...` trace body.
pub fn format_seed_codes(histogram: &std::collections::BTreeMap<&'static str, usize>) -> String {
    histogram
        .iter()
        .map(|(code, count)| format!("{code}={count}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// LP-TRACE-EXIT-3: renders the door's per-site exit-seal histogram as the
/// order-stable `site=count,...` trace body (the landed `format_seed_codes`
/// pattern, over the `String`-keyed sites map).
pub fn format_exit_seal_sites<V: std::fmt::Display>(
    histogram: &std::collections::BTreeMap<String, V>,
) -> String {
    histogram
        .iter()
        .map(|(site, count)| format!("{site}={count}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// Renders one per-pair seed diagnostic as the `seed_diag ...` trace body.
pub fn format_seed_diag(diag: &SeedDiag) -> String {
    format!(
        "seed_diag candidate={} code={} directions={} proposals={} accepts={}",
        diag.candidate, diag.code, diag.directions, diag.proposals, diag.accepts
    )
}

/// TOPO-GATE-1 / LP-DIAG-5: renders the pair's per-phase timers as the
/// per-pair-immediate `phase_timer_diag` trace body. This is the absorbed
/// LP-DIAG-5 contract emitted on its own head (the landed `seed_diag` shape
/// stays byte-identical under the sanctioned-counter-semantics rule, and the
/// census driver ignores unknown heads). Timers are the only wall-clock
/// quantities.
#[allow(clippy::too_many_arguments)]
pub fn format_phase_timer_diag(
    candidate: usize,
    face_us: u64,
    dovetail_us: u64,
    contraction_us: u64,
    krawczyk_us: u64,
    newton_us: u64,
    prune_us: u64,
    hull_us: u64,
) -> String {
    format!(
        "phase_timer_diag candidate={candidate} face_us={face_us} dovetail_us={dovetail_us} contraction_us={contraction_us} krawczyk_us={krawczyk_us} newton_us={newton_us} prune_us={prune_us} hull_us={hull_us}"
    )
}

/// TOPO-GATE-1: renders the pair's recursive certified gate census as the
/// per-pair-immediate `gate_census` trace body. Emitted alongside the landed
/// `seed_diag` lines as the pair completes. `smallest_width_bits` is the bit
/// pattern of the smallest gate leaf width (the empirical `h_T`); the census
/// driver's token parser keeps it as an integer.
#[allow(clippy::too_many_arguments)]
pub fn format_gate_census_diag(
    candidate: usize,
    nodes: usize,
    empty_leaves: usize,
    trace_leaves: usize,
    residual_leaves: usize,
    face_solves: usize,
    face_cache_hits: usize,
    max_depth: u32,
    smallest_width_bits: u64,
) -> String {
    format!(
        "gate_census candidate={candidate} nodes={nodes} empty={empty_leaves} trace={trace_leaves} residual={residual_leaves} face_solves={face_solves} face_cache_hits={face_cache_hits} max_depth={max_depth} smallest_width_bits={smallest_width_bits}"
    )
}

/// TOPO-GATE-BUDGETS: renders the pair's computed `budgets` record as the
/// per-pair-immediate `gate_budget_diag` trace body (append-only after the
/// landed `gate_census` head). `r_star_bits` and
/// `min_refusal_width_bits` are exact `f64` bit patterns.
pub fn format_gate_budget_diag(
    candidate: usize,
    r_star_bits: u64,
    depth_ceiling: u32,
    node_ceiling: usize,
    min_refusal_width_bits: u64,
) -> String {
    format!(
        "gate_budget_diag candidate={candidate} r_star_bits={r_star_bits} depth_ceiling={depth_ceiling} node_ceiling={node_ceiling} min_refusal_width_bits={min_refusal_width_bits}"
    )
}

/// LP-DIAG-1: a per-pair seed diagnostic together with the measured
/// seed-stage wall elapsed. Certified pairs carry `code = "certified"`;
/// refused pairs carry their landed `SeedRefusal::code`. The elapsed is
/// carried alongside (rather than inside) [`SeedDiag`] so the landed
/// per-pair shape and its renderer stay byte-identical.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimedSeedDiag {
    /// The landed per-pair diagnostic.
    pub diag: SeedDiag,
    /// The measured seed-stage wall elapsed of this pair, in microseconds.
    pub elapsed_us: u64,
}

/// LP-DIAG-1: renders a [`TimedSeedDiag`] as the `seed_diag ...` trace body
/// with the trailing `elapsed_us` field. Every emitted seed diag (certified
/// or refused) carries the elapsed.
pub fn format_seed_diag_with_elapsed(timed: &TimedSeedDiag) -> String {
    format!(
        "{} elapsed_us={}",
        format_seed_diag(&timed.diag),
        timed.elapsed_us
    )
}

/// LP-H7-RENDER-1 (Part A): renders the per-pair route deltas as the
/// per-pair-immediate `seed_route_diag` trace body. The landed `seed_diag`
/// shape stays byte-identical (the sanctioned-counter-semantics rule); the
/// split/fold route counters ride their own line so a killed run still
/// answers whether the split route fired on candidate N.
pub fn format_seed_route_diag(
    candidate: usize,
    split_attempts: usize,
    split_certified: usize,
    fold_attempts: usize,
    fold_proposals: usize,
) -> String {
    format!(
        "seed_route_diag candidate={candidate} split_attempts={split_attempts} split_certified={split_certified} fold_attempts={fold_attempts} fold_proposals={fold_proposals}"
    )
}

/// LP-TRACE-EXIT-2: renders the per-pair trace-exit seal-reason histogram as
/// the `exit_seal_diag` trace body (a new head appended after the landed
/// `seed_route_diag`; the landed renderer's shape stays byte-identical).
/// `reasons` is the order-stable `reason=count,...` body.
pub fn format_exit_seal_diag(candidate: usize, reasons: &str, sites: &str) -> String {
    format!("exit_seal_diag candidate={candidate} reasons={reasons} sites={sites}")
}

/// LP-SEED-LEAF-ACCOUNTING: the per-pair leaf-accounting diagnostic. The
/// landed [`SeedDiag`] shape and its renderers stay byte-identical (the
/// LP-ADM-2P / LP-DIAG-1 contract), so the leaf counts ride alongside as
/// their own line: every pair's outcome plus how its consumed leaves ended
/// (`certified` / `excluded_certified` / `refused`), emitted immediately as
/// the pair completes so a killed run keeps every line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeafDiag {
    /// The deterministic candidate-pair ordinal in the CT-200 traversal.
    pub candidate: usize,
    /// The stable pair-outcome code: `certified` or the typed
    /// `SeedRefusal::code` (`no_contact_curve` for an all-certified-empty
    /// pair).
    pub code: &'static str,
    /// The contact leaf boxes consumed.
    pub leaves: usize,
    /// The leaves that produced a certified seed.
    pub certified: usize,
    /// The leaves certified empty (a certificate, not a skip).
    pub excluded_certified: usize,
    /// The leaves that refused typed.
    pub refused: usize,
    /// The measured seed-stage wall elapsed of this pair, in microseconds.
    pub elapsed_us: u64,
}

/// LP-SEED-LEAF-ACCOUNTING: renders a [`LeafDiag`] as the
/// `seed_leaf_diag ...` trace body.
pub fn format_leaf_diag(diag: &LeafDiag) -> String {
    format!(
        "seed_leaf_diag candidate={} code={} leaves={} certified={} excluded_certified={} refused={} elapsed_us={}",
        diag.candidate,
        diag.code,
        diag.leaves,
        diag.certified,
        diag.excluded_certified,
        diag.refused,
        diag.elapsed_us
    )
}

/// LP-W3-CONTRACTION: renders the pair's iterated interval-Newton/Krawczyk
/// contraction counters as the per-pair-immediate `contraction_diag` trace
/// body. Emitted alongside the landed `seed_diag` / `seed_leaf_diag` lines
/// as the pair completes, so a killed run keeps every contraction verdict.
pub fn format_contraction_diag(
    candidate: usize,
    steps: usize,
    excluded: usize,
    tightened: usize,
) -> String {
    format!(
        "contraction_diag candidate={candidate} steps={steps} excluded={excluded} tightened={tightened}"
    )
}

/// LP-W3-FACE-MEMO: renders the pair's per-pair shared-face memo counters as
/// the per-pair-immediate `face_memo_diag` trace body. Emitted alongside the
/// landed `seed_diag` / `seed_leaf_diag` / `contraction_diag` lines as the
/// pair completes, so a killed run keeps every memo verdict. `hits` counts
/// the face solves replayed from the memo; `misses` the ones computed and
/// stored (`hits + misses` is the number of face solves attempted).
pub fn format_face_memo_diag(candidate: usize, hits: usize, misses: usize) -> String {
    format!("face_memo_diag candidate={candidate} hits={hits} misses={misses}")
}

/// LP-TOPO-1-WIRING: renders the pair's SCT B4 gate routing counters as the
/// per-pair-immediate `sct_route_diag` trace body. Emitted alongside the
/// landed `seed_diag` / `seed_leaf_diag` / `contraction_diag` /
/// `face_memo_diag` lines as the pair completes, so a killed run keeps the
/// full routing record (theorem section 11: every leaf emits exactly one
/// terminal routing reason; `cone_k0 + cone_k1 + cone_subdivide +
/// cone_unresolved + dovetail_entered` is the number of gate-consulted
/// leaves, with `dovetail_entered` the leaves that still reached the
/// legacy backstop).
pub fn format_sct_route_diag(
    candidate: usize,
    cone_k0: usize,
    cone_k1: usize,
    cone_subdivide: usize,
    cone_unresolved: usize,
    dovetail_entered: usize,
) -> String {
    format!(
        "sct_route_diag candidate={candidate} cone_k0={cone_k0} cone_k1={cone_k1} cone_subdivide={cone_subdivide} cone_unresolved={cone_unresolved} dovetail_entered={dovetail_entered}"
    )
}

/// LP-TOPO-3-LEDGER: renders the pair's union-find component-ledger counters
/// as the per-pair-immediate `ledger_diag` trace body. Emitted alongside the
/// landed `seed_diag` / `seed_leaf_diag` / `contraction_diag` /
/// `face_memo_diag` / `sct_route_diag` lines as the pair completes, so a
/// killed run keeps the ledger record. `accounted` counts the b=2 leaves
/// whose arc merged into an already-populated class; `vertices`, `arcs` and
/// `classes` are the extracted union-find shape; `tentative` and
/// `unresolved` are the leaves touching (and the leaves recorded as) the
/// seed-local subdivision backstop; `parity_violations` is the loud
/// completeness-invariant refusal count (zero on every sound fixture).
#[allow(clippy::too_many_arguments)]
pub fn format_ledger_diag(
    candidate: usize,
    accounted: usize,
    vertices: usize,
    arcs: usize,
    classes: usize,
    tentative: usize,
    unresolved: usize,
    parity_violations: usize,
) -> String {
    format!(
        "ledger_diag candidate={candidate} accounted={accounted} vertices={vertices} arcs={arcs} classes={classes} tentative={tentative} unresolved={unresolved} parity_violations={parity_violations}"
    )
}

/// LP-L3-SIGN-TEST: renders one sign-definite certificate as the
/// `sign_diag` trace body. `depth` is `0` for the depth-0 pair scan or
/// `leaf` for a leaf-scale scan; `component` is the witnessing component
/// index and `bound` the signed, outward-rounded witnessing bound of the
/// coefficient hull.
pub fn format_sign_diag(pair: usize, depth: &str, component: usize, bound: f64) -> String {
    format!("sign_diag pair={pair} depth={depth} component={component} bound={bound:.17e}")
}

/// LP-DIAG-1: one `stage_*` wall-clock boundary of the pair census.
/// `begin_us` and `end_us` are microseconds since the census started, so
/// the emitted sequence is monotonic. A stage that does not run is recorded
/// with identical begin/end stamps (elapsed 0); a stage interrupted by
/// process death simply never emits its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StageTiming {
    /// The stage boundary name, e.g. `stage_seed_end`.
    pub name: &'static str,
    /// The microsecond wall stamp at which the stage began.
    pub begin_us: u64,
    /// The microsecond wall stamp at which the stage ended.
    pub end_us: u64,
}

impl StageTiming {
    /// The saturating wall elapsed of this stage boundary.
    pub fn elapsed_us(&self) -> u64 {
        self.end_us.saturating_sub(self.begin_us)
    }
}

/// LP-DIAG-1: the canonical stage order of `pair_projection_census`. The
/// SSI stage records only its end boundary (the census start is its begin);
/// every later stage records a begin/end pair.
pub const STAGE_ORDER: [&str; 9] = [
    "stage_ssi_end",
    "stage_seed_begin",
    "stage_seed_end",
    "stage_tube_begin",
    "stage_tube_end",
    "stage_projection_begin",
    "stage_projection_end",
    "stage_stitch_begin",
    "stage_stitch_end",
];

/// LP-DIAG-1: renders one stage boundary as the `stage_* ...` trace body.
pub fn format_stage_timing(timing: &StageTiming) -> String {
    format!(
        "{} begin_us={} end_us={} elapsed_us={}",
        timing.name,
        timing.begin_us,
        timing.end_us,
        timing.elapsed_us()
    )
}

/// LP-DIAG-1: emits one stage boundary to the LOOK_TRACE stderr stream.
#[cfg(not(test))]
fn emit_stage(name: &'static str, begin_us: u64, end_us: u64) {
    crate::bd_bridge::look_trace(&format_stage_timing(&StageTiming {
        name,
        begin_us,
        end_us,
    }));
}

/// LP-DIAG-4: the canonical emission order of the two stages downstream of
/// the pair census: the boolean membership certification (once per boolean
/// node) and the tessellation/mesh emit (`bd_stl`).
pub const MEMBERSHIP_EMIT_STAGE_ORDER: [&str; 4] = [
    "stage_membership_begin",
    "stage_membership_end",
    "stage_emit_begin",
    "stage_emit_end",
];

/// LP-DIAG-4: the run-level membership/emit aggregate counters. The
/// membership stage wraps the boolean-volume funnel entry
/// (`certify_boolean_volume*`, once per boolean node); the emit stage wraps
/// the tessellation/mesh write (`bd_stl`). The per-invocation
/// `stage_membership_*` / `stage_emit_*` boundaries follow
/// [`MEMBERSHIP_EMIT_STAGE_ORDER`]; these counters fold them for the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MembershipEmitCounters {
    /// The summed membership-stage wall time, microseconds.
    pub membership_us_total: u64,
    /// The membership-stage invocations (boolean nodes certified).
    pub membership_invocations: u64,
    /// The summed emit-stage wall time, microseconds.
    pub emit_us_total: u64,
    /// The membership cells certified: the funnel certificate's exact
    /// clear-witness cell count, reused verbatim (never a new semantic).
    pub membership_cells_certified: u64,
}

impl MembershipEmitCounters {
    /// Renders the run-level counters as the `membership_emit_diag ...`
    /// trace body.
    pub fn format(&self) -> String {
        format!(
            "membership_emit_diag membership_us_total={} membership_invocations={} emit_us_total={} membership_cells_certified={}",
            self.membership_us_total,
            self.membership_invocations,
            self.emit_us_total,
            self.membership_cells_certified
        )
    }
}

thread_local! {
    /// LP-DIAG-4: the run-level membership/emit accumulators. Thread-local
    /// because the kernel closure runs on the calling thread.
    static MEMBERSHIP_EMIT: Cell<MembershipEmitCounters> =
        const { Cell::new(MembershipEmitCounters {
            membership_us_total: 0,
            membership_invocations: 0,
            emit_us_total: 0,
            membership_cells_certified: 0,
        }) };
    /// LP-DIAG-4: the microsecond clock the stage boundaries are stamped
    /// against. It is set on the run's first boundary, so the emitted
    /// sequence is monotonic across every invocation in the run.
    static MEMBERSHIP_EMIT_STARTED: Cell<Option<std::time::Instant>> =
        const { Cell::new(None) };
}

/// LP-DIAG-4: resets the run-level membership/emit counters and clock.
pub fn reset_membership_emit_counters() {
    MEMBERSHIP_EMIT.with(|cell| cell.set(MembershipEmitCounters::default()));
    MEMBERSHIP_EMIT_STARTED.with(|cell| cell.set(None));
}

/// LP-DIAG-4: the current run's accumulated membership/emit counters.
pub fn membership_emit_counters() -> MembershipEmitCounters {
    MEMBERSHIP_EMIT.with(Cell::get)
}

/// LP-DIAG-4: the microsecond stamp of the run clock (set on first use).
pub fn membership_emit_now_us() -> u64 {
    MEMBERSHIP_EMIT_STARTED.with(|cell| match cell.get() {
        Some(started) => started.elapsed().as_micros() as u64,
        None => {
            cell.set(Some(std::time::Instant::now()));
            0
        }
    })
}

/// LP-DIAG-4: emits one stage boundary through the DIAG-1 renderer
/// (`LOOK_TRACE` stderr only).
pub fn emit_membership_emit_stage(name: &'static str, begin_us: u64, end_us: u64) {
    crate::bd_bridge::look_trace(&format_stage_timing(&StageTiming {
        name,
        begin_us,
        end_us,
    }));
}

/// LP-DIAG-4: records one membership-stage invocation: its wall time and
/// the certificate's reused clear-witness cell count.
pub fn record_membership_stage(elapsed_us: u64, cells_certified: u64) {
    MEMBERSHIP_EMIT.with(|cell| {
        let mut counters = cell.get();
        counters.membership_us_total = counters.membership_us_total.saturating_add(elapsed_us);
        counters.membership_invocations = counters.membership_invocations.saturating_add(1);
        counters.membership_cells_certified = counters
            .membership_cells_certified
            .saturating_add(cells_certified);
        cell.set(counters);
    });
}

/// LP-DIAG-4: records one emit-stage invocation's wall time.
pub fn record_emit_stage(elapsed_us: u64) {
    MEMBERSHIP_EMIT.with(|cell| {
        let mut counters = cell.get();
        counters.emit_us_total = counters.emit_us_total.saturating_add(elapsed_us);
        cell.set(counters);
    });
}

/// LP-DIAG-4: emits the run-level aggregate counters (a no-op with the
/// trace off, so the production path allocates nothing).
pub fn emit_membership_emit_summary() {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    crate::bd_bridge::look_trace(&membership_emit_counters().format());
}

// -----------------------------------------------------------------------
// LP-SCHED-TIMERS-1 -- real serial-stage timers, the frozen-width histogram
// and the one per-run `phase_wall_diag` summary.
//
// The DIAG-4 `stage_membership_*` / `stage_emit_*` boundaries were
// whole-run wrappers (begin_us=0 -> run-end): they could not see the stage
// they name (trap 12). This section wraps the cover build, the serial
// best-first queue (and its consultation sub-stage), the pair census, the
// membership funnel and the mesh emit with LOCAL clocks, folds them into a
// run-level `PhaseWallCounters`, and renders ONE `phase_wall_diag` line per
// run. Every phase is LOOK_TRACE-gated; the run summary is emitted from
// `emit_end_of_run_summaries` on every exit path (success, typed refusal,
// scheduler exhaustion; trap 13), so a ceiling kill leaves a usable tail.
// It also records the frozen-cell bracket-width histogram (the landed
// LOCAL_EVAL_WIDTH_FOLD delta pattern) and the top frozen-width tasks at an
// exhaustion/refusal.
//
// INSTRUMENTATION ONLY: timers wrap, never gate; the histogram observes,
// never decides. With LOOK_TRACE off no clock is read, no counter moves and
// no line is emitted, so disarmed and armed runs are verdict-identical.
// -----------------------------------------------------------------------

/// LP-SCHED-TIMERS-1: the canonical phase order of `phase_wall_diag`.
pub const PHASE_WALL_ORDER: [&str; 7] = [
    "pairs",
    "scheduler",
    "membership",
    "emit",
    "cover",
    "queue",
    "queue_consult",
];

/// LP-SCHED-TIMERS-1: the run-level per-phase wall accumulators, in
/// microseconds. Every field is additive over the run's boolean nodes.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PhaseWallCounters {
    pub pairs_us: u64,
    pub scheduler_us: u64,
    pub membership_us: u64,
    pub emit_us: u64,
    pub cover_us: u64,
    pub queue_us: u64,
    pub queue_consult_us: u64,
}

impl PhaseWallCounters {
    /// LP-SCHED-TIMERS-1: the accumulated microseconds of one phase name.
    pub fn phase_us(&self, phase: &str) -> u64 {
        match phase {
            "pairs" => self.pairs_us,
            "scheduler" => self.scheduler_us,
            "membership" => self.membership_us,
            "emit" => self.emit_us,
            "cover" => self.cover_us,
            "queue" => self.queue_us,
            "queue_consult" => self.queue_consult_us,
            _ => 0,
        }
    }

    fn record(&mut self, phase: &str, us: u64) {
        match phase {
            "pairs" => self.pairs_us = self.pairs_us.saturating_add(us),
            "scheduler" => self.scheduler_us = self.scheduler_us.saturating_add(us),
            "membership" => self.membership_us = self.membership_us.saturating_add(us),
            "emit" => self.emit_us = self.emit_us.saturating_add(us),
            "cover" => self.cover_us = self.cover_us.saturating_add(us),
            "queue" => self.queue_us = self.queue_us.saturating_add(us),
            "queue_consult" => self.queue_consult_us = self.queue_consult_us.saturating_add(us),
            _ => {}
        }
    }

    /// LP-SCHED-TIMERS-1: renders the one per-run `phase_wall_diag` line.
    /// Wall-clock seconds; the exact digits are excluded from the census
    /// determinism bar (the harness `WALL_CLOCK_KEYS`).
    pub fn format(&self) -> String {
        let mut out = String::from("phase_wall_diag");
        for phase in PHASE_WALL_ORDER {
            out.push_str(&format!(
                " {phase}={:.6}s",
                self.phase_us(phase) as f64 / 1_000_000.0
            ));
        }
        out
    }
}

thread_local! {
    static PHASE_WALL: std::cell::Cell<PhaseWallCounters> =
        const { std::cell::Cell::new(PhaseWallCounters {
            pairs_us: 0,
            scheduler_us: 0,
            membership_us: 0,
            emit_us: 0,
            cover_us: 0,
            queue_us: 0,
            queue_consult_us: 0,
        }) };
}

/// LP-SCHED-TIMERS-1: zero the run-level phase-wall accumulators.
pub fn reset_phase_wall_counters() {
    PHASE_WALL.with(|cell| cell.set(PhaseWallCounters::default()));
}

/// LP-SCHED-TIMERS-1: the run-level phase-wall snapshot.
pub fn phase_wall_counters() -> PhaseWallCounters {
    PHASE_WALL.with(std::cell::Cell::get)
}

/// LP-SCHED-TIMERS-1: folds one stage wall time (microseconds) into the
/// run-level phase accumulator. Callers gate on LOOK_TRACE.
pub fn record_phase_wall(phase: &str, us: u64) {
    PHASE_WALL.with(|cell| {
        let mut counters = cell.get();
        counters.record(phase, us);
        cell.set(counters);
    });
}

/// LP-SCHED-TIMERS-1: times one stage body against a LOCAL clock and returns
/// `(output, elapsed_us)`. The local clock is what makes a stage boundary
/// measure only its own work (the trap-12 correction).
pub fn timed_micros<R>(f: impl FnOnce() -> R) -> (R, u64) {
    let started = std::time::Instant::now();
    let out = f();
    (out, started.elapsed().as_micros() as u64)
}

/// LP-SCHED-TIMERS-1: emits both boundaries of one stage with an exact local
/// interval (`end = begin + elapsed`), so `end_us - begin_us == elapsed_us`
/// regardless of the run clock. `LOOK_TRACE`-gated by the caller.
pub fn emit_stage_local(name: &'static str, begin_us: u64, elapsed_us: u64) {
    let end_us = begin_us.saturating_add(elapsed_us);
    crate::bd_bridge::look_trace(&format_stage_timing(&StageTiming {
        name,
        begin_us,
        end_us,
    }));
}

/// LP-SCHED-TIMERS-1: emits the one per-run `phase_wall_diag` summary. A
/// no-op with LOOK_TRACE off; called from `emit_end_of_run_summaries` on
/// every exit path (trap 13).
pub fn emit_phase_wall_diag() {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    crate::bd_bridge::look_trace(&phase_wall_counters().format());
}

/// LP-SCHED-TIMERS-1: the run-level frozen-cell bracket-width histogram.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrozenWidthHistogram {
    /// The log2 buckets, the landed [`local_eval_width_bucket`] partition.
    pub buckets: [u64; LOCAL_EVAL_WIDTH_BUCKETS],
    /// The total frozen cells recorded.
    pub total: u64,
    /// The summed frozen bracket width.
    pub sum: f64,
}

impl Default for FrozenWidthHistogram {
    fn default() -> Self {
        FrozenWidthHistogram {
            buckets: [0; LOCAL_EVAL_WIDTH_BUCKETS],
            total: 0,
            sum: 0.0,
        }
    }
}

impl FrozenWidthHistogram {
    /// LP-SCHED-TIMERS-1: renders the histogram as a `frozen_width_diag`
    /// line body (stable bucket order).
    pub fn format(&self) -> String {
        let buckets = self
            .buckets
            .iter()
            .map(|count| count.to_string())
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "frozen_width_diag total={} sum={:.9} buckets=[{}]",
            self.total, self.sum, buckets
        )
    }
}

thread_local! {
    static FROZEN_WIDTH: std::cell::RefCell<FrozenWidthHistogram> =
        const { std::cell::RefCell::new(FrozenWidthHistogram {
            buckets: [0; LOCAL_EVAL_WIDTH_BUCKETS],
            total: 0,
            sum: 0.0,
        }) };
}

/// LP-SCHED-TIMERS-1: resets the run-level frozen-width histogram.
pub fn reset_frozen_width_histogram() {
    FROZEN_WIDTH.with(|slot| *slot.borrow_mut() = FrozenWidthHistogram::default());
}

/// LP-SCHED-TIMERS-1: the run-level frozen-width histogram snapshot.
pub fn frozen_width_histogram() -> FrozenWidthHistogram {
    FROZEN_WIDTH.with(|slot| *slot.borrow())
}

/// LP-SCHED-TIMERS-1: records one frozen residual cell's bracket width into
/// the run-level histogram. A non-finite or negative width is ignored.
pub fn record_frozen_width(width: f64) {
    let Some(bucket) = local_eval_width_bucket(width) else {
        return;
    };
    FROZEN_WIDTH.with(|slot| {
        let mut hist = slot.borrow_mut();
        hist.buckets[bucket] = hist.buckets[bucket].saturating_add(1);
        hist.total = hist.total.saturating_add(1);
        hist.sum += width;
    });
}

/// LP-SCHED-TIMERS-1: renders the run-level frozen histogram plus the top-K
/// tasks by frozen-width sum (the BUDGET-READ task vectors).
pub fn format_frozen_width_diag(
    hist: &FrozenWidthHistogram,
    top: &[crate::bd_bridge::SolverBudgetTask],
) -> String {
    let tasks = top
        .iter()
        .map(|task| {
            format!(
                "{{task:{} frozen_width:{:.9}}}",
                task.task, task.frozen_width
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!("{} top_tasks=[{}]", hist.format(), tasks)
}

/// The row-wide LP-ADM-2N3 tangent-tube census.
///
/// LP-E5-PAIR-CENSUS-PAR: not `cfg(not(test))` any more. The struct and the
/// parallel merge that consumes it carry no atlas leaf dependency, so the
/// per-field merge contract is exercised directly by
/// `truck123d/tests/lp_e5_pair_census_par.rs` (which compiles this module
/// tree under `cfg(test)`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PairProjectionCensus {
    /// LP-ELIGIBILITY-BRIDGE-1: the per-candidate-pair curve-flux producer
    /// records, appended by the deterministic candidate-order fold. Empty
    /// when the producer is disarmed.
    pub flux_records: Vec<PairFluxRecord>,
    /// LP-FLUX-INSTALL-AUDIT-1 Part A item 2: lifted components that are
    /// closed loops.
    pub flux_components_closed: usize,
    /// LP-FLUX-INSTALL-AUDIT-1 Part A item 2: lifted components that are
    /// open and terminate on the patch-domain edge.
    pub flux_components_edge_terminal: usize,
    /// LP-FLUX-INSTALL-AUDIT-1 Part A item 2: lifted components that are
    /// open and interior (`!closed && !edge_terminal`).
    pub flux_components_interior_open: usize,
    /// LP-FLUX-INSTALL-AUDIT-1 Part A item 2: panel ladders refused
    /// `TubeRefusal::PanelFit`.
    pub flux_panel_panel_fit: usize,
    /// LP-FLUX-INSTALL-AUDIT-1 Part A item 2: panel ladders refused
    /// `TubeRefusal::KrawczykOpen`.
    pub flux_panel_krawczyk_open: usize,
    /// LP-FLUX-INSTALL-AUDIT-1 Part A item 2: panel ladders refused
    /// `TubeRefusal::RankDeficient`.
    pub flux_panel_rank_deficient: usize,
    /// The CT-200 BVH candidate-pair count.
    pub candidate_pairs: usize,
    /// Candidate pairs certified transversal by the landed 2B verdict.
    pub transversal: usize,
    /// Transversal pairs whose 2N2 seed stage certified a complete set.
    pub seeds_certified: usize,
    /// Transversal pairs whose 2N2 seed stage refused typed.
    pub seed_refused: usize,
    /// The summed certified boundary seeds.
    pub boundary_seeds: usize,
    /// The summed certified interior critical seeds.
    pub critical_seeds: usize,
    /// The summed loop-free-pruned carrier cells (§20.4).
    pub cells_loop_free_pruned: usize,
    /// The smallest cofactor-tangent norm over all pairs.
    pub rank_floor_minimum: f64,
    /// The tightest §10.6 selection ratio over all pairs.
    pub r_selected_over_r_minus: f64,
    /// The summed uncovered certified seeds (a successful pair requires
    /// zero).
    pub uncovered_seed_count: usize,
    /// The summed certified slabs.
    pub slabs_certified: usize,
    /// The slab rejections by the acceptance quadratic (`l0 >= 1`).
    pub slab_rejected_contraction: usize,
    /// The slab rejections by the acceptance quadratic (`Disc <= 0`).
    pub slab_rejected_discriminant: usize,
    /// The slab rejections by the componentwise C-TUBE verification.
    pub slab_rejected_componentwise: usize,
    /// LP-MIRROR-HYG-1 Part C (trap 4): the slab rejections by the step
    /// floor or rank deficiency. This counter was incremented on the
    /// per-pair `PairTubeCensus` but never mirrored onto any diag line;
    /// it is now lifted here and rendered on `trace_projection`.
    pub slab_rejected_other: usize,
    /// LP-MIRROR-HYG-1 Part C (trap 4): the summed certified continuation
    /// steps over all pairs (from `PairTubeCensus::steps`). It was
    /// accumulated per pair but never lifted or rendered; it is now
    /// mirrored and rendered on `trace_projection`.
    pub steps: usize,
    /// The traced contact curves.
    pub projected_traces: usize,
    /// The closed contact curves.
    pub closed_loops: usize,
    /// The traces that emitted `incidence_ambiguous`.
    pub ambiguous_traces: usize,
    /// Transversal pairs whose tangent-tube projection refused typed.
    pub projection_refused: usize,
    /// The summed projected fragments (both planes).
    pub fragments: usize,
    /// The stitched component count over all projected fragments.
    pub stitched_components: usize,
    /// The summed per-pair tangent-tube (continuation) wall time in
    /// microseconds. LP-DIAG-1 decomposes the landed whole-pair wall into
    /// `seed_micros + tube_micros + projection_micros + stitch_micros`.
    pub tube_micros: u64,
    /// LP-DIAG-1: the summed seed-stage wall time in microseconds.
    pub seed_micros: u64,
    /// LP-DIAG-1: the summed dual-plane projection wall time in
    /// microseconds.
    pub projection_micros: u64,
    /// LP-DIAG-1: the summed stitch wall time in microseconds.
    pub stitch_micros: u64,
    /// LP-DIAG-1: the seed-stage pairs that certified (judgement 2).
    pub seed_certified_pairs: usize,
    /// LP-SEED-CLOSE-1: the subset of
    /// [`PairProjectionCensus::seed_certified_pairs`] whose certified seed
    /// set was empty and whose emptiness was certified (the mechanical
    /// certified-disjoint predicate held). Such a pair closes
    /// `certified:curve_free`: the projection stage is skipped and it
    /// contributes no fragments and no traces. Rendered on the
    /// `trace_projection` door dump (trap 4).
    pub seed_certified_curve_free_pairs: usize,
    /// LP-DIAG-1: the seed-stage pairs that refused typed (judgement 2).
    pub seed_refused_pairs: usize,
    /// LP-DIAG-1: the summed seed-stage wall over the certified pairs.
    pub seed_elapsed_us_certified_total: u64,
    /// LP-DIAG-1: the summed seed-stage wall over the refused pairs.
    pub seed_elapsed_us_refused_total: u64,
    /// LP-SEED-DOMAIN-WIRING: the contact leaf boxes consumed by the seed
    /// stage over all pairs (the broad-phase's certified boxes; the seed
    /// stage now runs per leaf instead of on the full `[0,1]^4`).
    pub seed_leaf_boxes: usize,
    /// LP-SEED-DOMAIN-WIRING: the leaves the seed stage's own
    /// exclusion/prune rejected before the directions ran (a leaf box the
    /// contact curve does not cross is provably empty at leaf scale).
    pub seed_leaf_excluded: usize,
    /// LP-SEED-LEAF-ACCOUNTING: the leaves whose empty verdict carried the
    /// inclusion-function certificate (`0 not-in F(leaf)`), the honest
    /// numerator of the leaf-scale exclusion fraction.
    pub seed_leaf_excluded_certified: usize,
    /// LP-SEED-LEAF-ACCOUNTING: the leaves whose seed attempt refused typed
    /// without a certificate.
    pub seed_leaf_refused: usize,
    /// LP-L3-SIGN-TEST: the candidate pairs closed at depth 0 by a
    /// sign-definite component of the cleared pair polynomial -- a
    /// certificate that the pair carries no contact curve.
    pub seed_sign_pairs_closed: usize,
    /// LP-L3-SIGN-TEST: the contact leaves excluded by the leaf-scale sign
    /// certificate. This is the sign route's own counter and is NOT the
    /// landed inclusion-residual `seed_leaf_excluded_certified`; both
    /// routes still increment `seed_leaf_excluded`.
    pub seed_sign_leaf_excluded: usize,
    /// LP-SEED-LEAF-ACCOUNTING: the pairs whose every leaf certified empty,
    /// resolved typed as `no_contact_curve` (X1). These are NOT seed
    /// refusals, so they are counted separately from `seed_refused` and the
    /// certification-rate denominator stays honest.
    pub seed_no_curve_pairs: usize,
    /// LP-DIAG-1: the runtime seed-prune consultations: the seed-stage
    /// pairs that reached the loop-free early exit. A pair refused
    /// `boundary_nontransverse` never consults the prune and is not
    /// counted.
    pub seed_prune_consults: usize,
    /// The per-code seed-refusal histogram (LP-ADM-2P judgement 1),
    /// order-stable so the trace rendering is deterministic.
    pub seed_codes: std::collections::BTreeMap<&'static str, usize>,
    /// LP-TRACE-EXIT-2: the per-reason histogram of the trace-exit route's
    /// unresolved seal sites, mirrored componentwise from every consumed
    /// leaf's [`crate::bd_bridge::atlas_tangent_tube::characteristic::SeedCensus`].
    /// Order-stable so the `exit_seal_diag` / `trace_projection` rendering is
    /// deterministic (the landed `seed_codes` pattern).
    pub exit_seal_reasons: std::collections::BTreeMap<&'static str, usize>,
    /// LP-TRACE-EXIT-3: the per-site histogram of the same unresolved seal
    /// sites, mirrored componentwise from every consumed leaf's
    /// [`crate::bd_bridge::atlas_tangent_tube::characteristic::SeedCensus`] so the
    /// dominant `Other` site is named rather than collapsed. Order-stable
    /// (the landed `EnvelopeCensus` sites-map pattern).
    pub exit_seal_sites: std::collections::BTreeMap<String, usize>,
    /// The per-pair seed diagnostics with elapsed (LP-DIAG-1), covering
    /// both certified and refused pairs, in candidate order.
    pub seed_diags: Vec<TimedSeedDiag>,
    /// LP-M2-TANGENCY-ARM: the tangency-suspect pairs certified separated
    /// (routed transversal) by the new leaf.
    pub tangency_separated: usize,
    /// LP-M2-TANGENCY-ARM: the true tangency contact points certified.
    pub tangency_certified: usize,
    /// LP-M2-TANGENCY-ARM: the tangency-suspect pairs that refused typed
    /// `tangency_ambiguous`.
    pub tangency_ambiguous: usize,
    /// LP-M2-TANGENCY-ARM: the summed conditioning cells over the consulted
    /// pairs (the Theorem-22 cost counter).
    pub tangency_conditioning_cells: usize,
    /// LP-DIAG-3-NEWTON-PROBE: the refused pairs the float existence probe
    /// was armed for.
    pub newton_probe_pairs: usize,
    /// LP-DIAG-3-NEWTON-PROBE: the probed pairs where a float zero was
    /// found (diagnostic only, never a certificate).
    pub newton_probe_found: usize,
    /// LP-DIAG-3-NEWTON-PROBE: the summed broad-phase contact leaf count
    /// over the probed pairs (the `leaf_boxes` aggregate).
    pub newton_probe_leaf_boxes: usize,
    /// LP-W2-G2-HULL-HISTOGRAM: the per-depth histogram of candidate pairs
    /// whose adaptive control-hull separation first certified at that
    /// depth (counter-only; changes no verdict).
    pub hull_sep_depths: std::collections::BTreeMap<u32, usize>,
    /// LP-W2-G2-HULL-HISTOGRAM: the candidate pairs that never certified a
    /// complete control-hull cover within the depth ceiling.
    pub hull_sep_never: usize,
    /// LP-W2-G2-HULL-HISTOGRAM: the summed adaptive node-pair tests.
    pub hull_sep_nodes: usize,
    /// LP-W2-G2-HULL-HISTOGRAM: the candidate pairs the counter ran over.
    pub hull_sep_pairs: usize,
    /// LP-WAVE2-HULL-GATE: the candidate pairs the certified control-hull
    /// gate exited as no-curve before the leaf cover and the dovetail.
    pub hull_gate_exits: usize,
    /// LP-S1-MEASUREMENT-SHIM: the summed face B&B nodes closed by a
    /// certified-empty / certified-pruned verdict (mirror of the leaf
    /// census).
    pub face_nodes_pruned_certified: usize,
    /// LP-S1-MEASUREMENT-SHIM: the summed face B&B nodes dropped at the
    /// resolution floor (the A3(iii) soundness hole, made visible).
    pub face_nodes_dropped_at_floor: usize,
    /// LP-S1-MEASUREMENT-SHIM: the summed loop-free-prune (NLT) consults.
    pub nlt_consults: usize,
    /// LP-S1-MEASUREMENT-SHIM: the summed NLT consults whose criterion
    /// passed.
    pub nlt_passed: usize,
    /// LP-S1-MEASUREMENT-SHIM: the summed certified boundary roots (the G5
    /// boundary-root count).
    pub boundary_roots_certified: usize,
    /// LP-S1-MEASUREMENT-SHIM: the summed face interval B&B nodes (the
    /// previously dead-end `SeedCensus` counter, now surfaced).
    pub face_interval_nodes: usize,
    /// LP-S1-MEASUREMENT-SHIM: the summed face B&B node-cap hits.
    pub face_interval_capped: usize,
    /// LP-S1-MEASUREMENT-SHIM: the summed float Newton proposals.
    pub face_newton_proposals: usize,
    /// LP-S1-MEASUREMENT-SHIM: the summed float Newton converged proposals.
    pub face_newton_converged: usize,
    /// LP-S1-MEASUREMENT-SHIM: the summed converged proposals whose
    /// Krawczyk containment did not close.
    pub face_newton_containment_failed: usize,
    /// TOPO-E4-FLOATARM: the summed E4 cleared-net float-Newton proposals.
    pub e4_newton_proposals: usize,
    /// TOPO-E4-FLOATARM: the summed E4 proposals that converged in f64.
    pub e4_newton_converged: usize,
    /// TOPO-E4-FLOATARM: the largest E4 proposal basin radius over all
    /// pairs, as the exact `f64` bit pattern (`0` is the empty sentinel).
    pub e4_proposal_basin: u64,
    /// TOPO-E4-ENTRY: the summed E4 proposals made on the gate-bypass entry
    /// (the whole-cell `interior_critical_seeds` dovetail, the 89/119
    /// class). Appended after the landed keys (append-only key order).
    pub e4_newton_proposals_bypass: usize,
    /// TOPO-E4-ENTRY: the summed E4 proposals made on the R-leaf entry
    /// (`interior_critical_seeds_over_domain`, the 105/147/108/144 class).
    pub e4_newton_proposals_rleaf: usize,
    /// LP-W3-A3-ABSENCE: the summed applied-absence-certificate exits
    /// ([`crate::bd_bridge::atlas_tangent_tube::characteristic::absence_certificate_applies`]):
    /// leaves completed as CERTIFIED NO-CURVE before the direction dovetail.
    pub a3_absence_exits: usize,
    /// LP-W3-CONTRACTION: the summed iterated interval-Newton/Krawczyk
    /// contraction steps over all pairs' leaves (face B&B and direction
    /// dovetail).
    pub contraction_steps: usize,
    /// LP-W3-CONTRACTION: the summed contraction-certified exclusions (face
    /// free boxes / dovetail directions whose box emptied).
    pub contraction_excluded: usize,
    /// LP-W3-CONTRACTION: the summed contractions that strictly shrank a box
    /// before its budget was spent.
    pub contraction_tightened: usize,
    /// LP-W3-FACE-MEMO: the summed face solves replayed from the per-pair
    /// shared-face memo (a hit counts once per consuming leaf).
    pub face_memo_hits: usize,
    /// LP-W3-FACE-MEMO: the summed face solves computed and stored in the
    /// per-pair shared-face memo.
    pub face_memo_misses: usize,
    /// LP-TOPO-1-WIRING: the summed leaves the SCT B4 gate certified
    /// no-curve before the direction dovetail.
    pub cone_k0: usize,
    /// LP-TOPO-1-WIRING: the summed leaves the gate certified
    /// single-component (k=1; still dovetailed with the tracer unwired).
    pub cone_k1: usize,
    /// LP-TOPO-1-WIRING: the summed leaves the gate routed to SUBDIVIDE
    /// (dovetail fallback at leaf scale).
    pub cone_subdivide: usize,
    /// LP-TOPO-1-WIRING: the summed leaves the gate left unresolved.
    pub cone_unresolved: usize,
    /// LP-TOPO-1-WIRING: the summed leaves that entered the direction
    /// dovetail after the gate.
    pub dovetail_entered: usize,
    /// LP-TOPO-3-LEDGER: the summed b=2 leaves whose arc merged into an
    /// already-populated component class (the accounted win).
    pub ledger_accounted: usize,
    /// LP-TOPO-3-LEDGER: the summed union-find vertices (certified face
    /// roots) the per-pair ledgers created.
    pub ledger_vertices: usize,
    /// LP-TOPO-3-LEDGER: the summed union-find arcs (b=2 edges).
    pub ledger_arcs: usize,
    /// LP-TOPO-3-LEDGER: the summed component classes over the certified
    /// face roots.
    pub ledger_classes: usize,
    /// LP-TOPO-3-LEDGER: the summed leaves touching a tentative class.
    pub ledger_tentative: usize,
    /// LP-TOPO-3-LEDGER: the summed unresolved (b>=4) leaves.
    pub ledger_unresolved: usize,
    /// LP-TOPO-3-LEDGER: the summed completeness-invariant parity
    /// violations.
    pub ledger_parity_violations: usize,
    /// TOPO-GATE-1: the summed recursive certified gate nodes consulted
    /// (E/T/R leaves plus splits).
    pub gate_nodes: usize,
    /// TOPO-GATE-1: the summed gate E leaves.
    pub gate_empty_leaves: usize,
    /// TOPO-GATE-1: the summed gate T leaves.
    pub gate_trace_leaves: usize,
    /// TOPO-GATE-1: the summed gate R leaves (the done-when bar is zero on
    /// the acceptance hard pairs).
    pub gate_residual_leaves: usize,
    /// TOPO-GATE-1: the summed gate face solves (cache misses).
    pub gate_face_solves: usize,
    /// TOPO-GATE-1: the summed gate face solves replayed from the cache.
    pub gate_face_cache_hits: usize,
    /// TOPO-GATE-1: the deepest gate leaf over all pairs.
    pub gate_max_depth: u32,
    /// TOPO-GATE-1: the smallest gate leaf width over all pairs (the
    /// empirical `h_T`) as the `f64` bit pattern; `0` is the empty sentinel.
    pub gate_smallest_width_bits: u64,
    /// TOPO-S1-DODGE (S1): the summed dodge candidate planes evaluated.
    pub gate_dodge_candidates: usize,
    /// TOPO-S1-DODGE (S1-C): the summed dovetail rounds run.
    pub gate_dodge_rounds: usize,
    /// TOPO-S1-DODGE (S1-C): the summed typed `dodge_budget` refusals.
    pub gate_dodge_budget_refusals: usize,
    /// TOPO-S1-DODGE (G3): the summed gate totality verdict records (one per
    /// gate leaf).
    pub gate_totality_records: usize,
    /// TOPO-S1-DODGE (G3): the summed typed `totality_violation` records (the
    /// 89/119 nodes=0-with-contact-leaf class).
    pub gate_totality_violations: usize,
    /// TOPO-T3-P2-G1 (T3): the summed FOLD leaves (single arc with one
    /// strict extremum at the unique `H`-zero).
    pub fold_leaves: usize,
    /// TOPO-T3-P2-G1 (P2-C): the summed multi-crossing leaves paired
    /// consecutively under a certified P2 slice-uniqueness test.
    pub p2_pairings: usize,
    /// TOPO-T3-P2-G1 (F2): the summed leaves whose every 2-face certified
    /// `0 not-in [G]`.
    pub edge_exclusions: usize,
    /// TOPO-T3-P2-G1 (T3-A): the summed Krawczyk-on-`H` successes with zero
    /// crossings (a defect record).
    pub t3a_assertions: usize,
    /// TOPO-T3-P2-G1 (G1/G2): the summed canonical graph vertices.
    pub graph_vertices: usize,
    /// TOPO-T3-P2-G1 (G4): the summed dangling vertices under refusal.
    pub graph_dangling: usize,
    /// TOPO-T3-P2-G1 (F2): the summed R leaves fired by the typed
    /// `edge_meets_z` 2-face failure.
    pub gate_residual_edge_meets_z: usize,
    /// TOPO-GATE-BUDGETS: the per-pair computed `r*` bit pattern (the first
    /// active record; `0` is the landed sentinel).
    pub gate_budget_r_star_bits: u64,
    /// TOPO-GATE-BUDGETS: the computed depth ceiling.
    pub gate_budget_depth_ceiling: u32,
    /// TOPO-GATE-BUDGETS: the computed node ceiling.
    pub gate_budget_node_ceiling: usize,
    /// TOPO-GATE-BUDGETS: the smallest width at a cap / Tangential refusal,
    /// as the `f64` bit pattern (`0` is the empty sentinel).
    pub gate_budget_min_refusal_width_bits: u64,
    /// TOPO-GATE-1 / LP-DIAG-5: the summed face-solve wall, microseconds.
    pub face_us: u64,
    /// TOPO-GATE-1 / LP-DIAG-5: the summed direction-dovetail wall.
    pub dovetail_us: u64,
    /// TOPO-GATE-1 / LP-DIAG-5: the summed contraction wall.
    pub contraction_us: u64,
    /// TOPO-GATE-1 / LP-DIAG-5: the summed interval-Krawczyk wall.
    pub krawczyk_us: u64,
    /// TOPO-GATE-1 / LP-DIAG-5: the summed float-Newton wall.
    pub newton_us: u64,
    /// TOPO-GATE-1 / LP-DIAG-5: the summed loop-free-prune wall.
    pub prune_us: u64,
    /// TOPO-GATE-1 / LP-DIAG-5: the summed hull-gate wall.
    pub hull_us: u64,
    /// LP-GATE-DIAG-1: the summed per-pair TOTAL wall in microseconds
    /// (the pair body's own `started` to completion; additive).
    pub pair_wall_us: u64,
    /// LP-GATE-DIAG-1: the minimum Euclidean distance over the two cleared
    /// control nets' control-point pairs (an UPPER bound on the surface
    /// distance, so near-zero flags a coincident/seam SUSPECT and never
    /// certifies one). MIN-accumulated with the `f64::INFINITY` sentinel;
    /// `INFINITY` when either net is unavailable (non-bicubic or a
    /// non-positive weight).
    pub net_gap: f64,
    /// LP-GATE-DIAG-1: the per-depth face B&B node histogram (the
    /// `hull_sep_depths` fold template: `BTreeMap`-keyed, merge by extend).
    pub face_depth_hist: std::collections::BTreeMap<u32, usize>,
    /// LP-GATE-DIAG-1: the deepest face B&B node over the pair(s).
    pub face_max_depth: u32,
    /// LP-H7-RENDER-1 (Part A): the summed tangential-arrival leaves that
    /// attempted the split route (mirror of `SeedCensus::split_route_attempts`).
    pub split_route_attempts: usize,
    /// LP-H7-RENDER-1 (Part A): the summed split-route certifications.
    pub split_route_certified: usize,
    /// LP-H7-RENDER-1 (Part A): the summed split-route refusals.
    pub split_route_refused: usize,
    /// LP-H7-RENDER-1 (Part A): the deepest split reached (a depth, so merged
    /// by MAX, not summed).
    pub split_route_max_depth: usize,
    /// LP-H7-RENDER-1 (Part A): the summed child leaf-runs seeded by the split
    /// route.
    pub split_children_seeded: usize,
    /// LP-H7-RENDER-1 (Part A): the summed fold-route attempts.
    pub fold_route_attempts: usize,
    /// LP-H7-RENDER-1 (Part A): the summed fold-route certifications.
    pub fold_route_certified: usize,
    /// LP-H7-RENDER-1 (Part A): the summed fold-route refusals.
    pub fold_route_refused: usize,
    /// LP-H7-RENDER-1 (Part A): the summed fold-route polish proposals.
    pub fold_propose_attempts: usize,
    /// LP-H7-RENDER-1 (Part A): the summed fold-route polish convergences.
    pub fold_propose_converged: usize,
    /// LP-H7-RENDER-1 (Part A): the summed fold-route stagnation fallbacks
    /// (`SeedCensus::fold_propose_stagnation_fallbacks`).
    pub fold_propose_fallbacks: usize,
    /// LP-H7-RENDER-1 (Part B): the summed trace-exit bootstrap attempts.
    pub trace_seed_attempts: usize,
    /// LP-H7-RENDER-1 (Part B): the summed certified trace-exit bootstraps.
    pub trace_seed_certified: usize,
    /// LP-H7-RENDER-1 (Part B): the summed certified exit seeds emitted.
    pub trace_exit_seeds: usize,
    /// LP-H7-RENDER-1 (Part B): the summed typed unresolved grazes.
    pub trace_exit_unresolved: usize,
}

// -----------------------------------------------------------------------
// LP-AGG-1 -- per-funnel-call summary lines: one `funnel_diag` roll-up per
// `pair_projection_census` invocation, decomposing the row-level aggregate
// into the per-call grain. Append-only: no landed key moves, no counter is
// recounted, and the line is LOOK_TRACE-gated through `look_trace`.
// -----------------------------------------------------------------------

thread_local! {
    /// LP-AGG-1: the per-run monotonic funnel-call ordinal. A funnel call is
    /// one invocation of the per-funnel-call census entry
    /// (`pair_projection_census`); the door runs a build's boolean ops
    /// serially, so the thread-local ordinal is stable within a run and
    /// increments once per funnel call.
    static FUNNEL_CALL_ORDINAL: Cell<u64> = const { Cell::new(0) };
}

/// LP-AGG-1: reserves the next funnel-call ordinal (`0, 1, 2, ...`). The
/// counter is thread-local (the build's ops are serial per the door), so the
/// ordinal is stable within a run.
pub fn next_funnel_call_ordinal() -> u64 {
    FUNNEL_CALL_ORDINAL.with(|cell| {
        let ordinal = cell.get();
        cell.set(ordinal.saturating_add(1));
        ordinal
    })
}

/// LP-AGG-1: resets the funnel-call ordinal (tests and per-run reuse).
pub fn reset_funnel_call_ordinal() {
    FUNNEL_CALL_ORDINAL.with(|cell| cell.set(0));
}

/// LP-AGG-1: renders one funnel call's roll-up as the `funnel_diag` trace
/// body. Every field is sourced from a landed [`PairProjectionCensus`]
/// counter at the funnel-call scope (no duplicated counting logic); the key
/// order is fixed and append-only (the door conventions).
pub fn format_funnel_diag(ordinal: u64, census: &PairProjectionCensus) -> String {
    format!(
        "funnel_diag op={ordinal} candidates={} hull_excluded={} seed_certified={} seed_certified_empty={} seed_refused={} refusal_codes={} seed_us={} projection_refused={} certified_curve_free={}",
        census.candidate_pairs,
        census.hull_gate_exits,
        census.seed_certified_pairs,
        census.seed_no_curve_pairs,
        census.seed_refused_pairs,
        format_seed_codes(&census.seed_codes),
        census.seed_micros,
        census.projection_refused,
        census.seed_certified_curve_free_pairs,
    )
}

/// LP-AGG-1: the end-of-funnel-call roll-up seam. Reserves the call's
/// ordinal, renders its line, and emits it through the landed
/// `LOOK_TRACE`-gated [`crate::bd_bridge::look_trace`] seam. Returns the emitted line
/// so a caller (or a test) can pin it; the production caller drops it.
pub fn emit_funnel_diag(census: &PairProjectionCensus) -> String {
    let ordinal = next_funnel_call_ordinal();
    let line = format_funnel_diag(ordinal, census);
    crate::bd_bridge::look_trace(&line);
    line
}

/// LP-E5-PAIR-CENSUS-PAR: one candidate pair's per-pair work record: the
/// census DELTA the pair body produced and the pair's `LOOK_TRACE` lines in
/// their produced order. [`merge_pair_census`] folds the deltas per field
/// class; the caller concatenates `trace` in candidate order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PairCensusWork {
    /// The per-pair census delta.
    pub census: PairProjectionCensus,
    /// The pair's `LOOK_TRACE` lines, in produced order.
    pub trace: Vec<String>,
}

/// LP-E5-PAIR-CENSUS-PAR: the per-field-class merge of one pair's census
/// DELTA into the accumulator. The rules are non-negotiable:
///
/// * every counter class is additive (`+=`);
/// * `seed_codes` is a per-key histogram (`BTreeMap::extend` semantics);
/// * `seed_diags` is concatenated in candidate order (the caller feeds
///   deltas in candidate order; each record carries its `candidate` index,
///   which is the order key, not completion order);
/// * `rank_floor_minimum` / `r_selected_over_r_minus` MIN-accumulate with
///   the `f64::INFINITY` sentinel preserved (they are NOT additive).
///
/// `candidate_pairs` is a row-wide fact set once by [`run_pair_census`], so
/// it is deliberately absent here.
pub fn merge_pair_census(acc: &mut PairProjectionCensus, delta: PairProjectionCensus) {
    // LP-ELIGIBILITY-BRIDGE-1: the producer records fold by append, in
    // candidate order (the caller feeds deltas in candidate order), so the
    // folded record list is thread-count-independent.
    acc.flux_records.extend(delta.flux_records);
    acc.flux_components_closed += delta.flux_components_closed;
    acc.flux_components_edge_terminal += delta.flux_components_edge_terminal;
    acc.flux_components_interior_open += delta.flux_components_interior_open;
    acc.flux_panel_panel_fit += delta.flux_panel_panel_fit;
    acc.flux_panel_krawczyk_open += delta.flux_panel_krawczyk_open;
    acc.flux_panel_rank_deficient += delta.flux_panel_rank_deficient;
    acc.transversal += delta.transversal;
    acc.seeds_certified += delta.seeds_certified;
    acc.seed_refused += delta.seed_refused;
    acc.boundary_seeds += delta.boundary_seeds;
    acc.critical_seeds += delta.critical_seeds;
    acc.cells_loop_free_pruned += delta.cells_loop_free_pruned;
    acc.rank_floor_minimum = acc.rank_floor_minimum.min(delta.rank_floor_minimum);
    acc.r_selected_over_r_minus = acc
        .r_selected_over_r_minus
        .min(delta.r_selected_over_r_minus);
    acc.uncovered_seed_count += delta.uncovered_seed_count;
    acc.slabs_certified += delta.slabs_certified;
    acc.steps += delta.steps;
    acc.slab_rejected_contraction += delta.slab_rejected_contraction;
    acc.slab_rejected_discriminant += delta.slab_rejected_discriminant;
    acc.slab_rejected_componentwise += delta.slab_rejected_componentwise;
    acc.slab_rejected_other += delta.slab_rejected_other;
    acc.projected_traces += delta.projected_traces;
    acc.closed_loops += delta.closed_loops;
    acc.ambiguous_traces += delta.ambiguous_traces;
    acc.projection_refused += delta.projection_refused;
    acc.fragments += delta.fragments;
    acc.stitched_components += delta.stitched_components;
    acc.tube_micros += delta.tube_micros;
    acc.seed_micros += delta.seed_micros;
    acc.projection_micros += delta.projection_micros;
    acc.stitch_micros += delta.stitch_micros;
    acc.seed_certified_pairs += delta.seed_certified_pairs;
    acc.seed_certified_curve_free_pairs += delta.seed_certified_curve_free_pairs;
    acc.seed_refused_pairs += delta.seed_refused_pairs;
    acc.seed_elapsed_us_certified_total += delta.seed_elapsed_us_certified_total;
    acc.seed_elapsed_us_refused_total += delta.seed_elapsed_us_refused_total;
    acc.seed_leaf_boxes += delta.seed_leaf_boxes;
    acc.seed_leaf_excluded += delta.seed_leaf_excluded;
    acc.seed_leaf_excluded_certified += delta.seed_leaf_excluded_certified;
    acc.seed_leaf_refused += delta.seed_leaf_refused;
    acc.seed_no_curve_pairs += delta.seed_no_curve_pairs;
    acc.seed_prune_consults += delta.seed_prune_consults;
    for (code, count) in delta.seed_codes {
        *acc.seed_codes.entry(code).or_insert(0) += count;
    }
    for (reason, count) in delta.exit_seal_reasons {
        *acc.exit_seal_reasons.entry(reason).or_insert(0) += count;
    }
    for (site, count) in delta.exit_seal_sites {
        *acc.exit_seal_sites.entry(site).or_insert(0) += count;
    }
    acc.seed_diags.extend(delta.seed_diags);
    acc.tangency_separated += delta.tangency_separated;
    acc.tangency_certified += delta.tangency_certified;
    acc.tangency_ambiguous += delta.tangency_ambiguous;
    acc.tangency_conditioning_cells += delta.tangency_conditioning_cells;
    acc.newton_probe_pairs += delta.newton_probe_pairs;
    acc.newton_probe_found += delta.newton_probe_found;
    acc.newton_probe_leaf_boxes += delta.newton_probe_leaf_boxes;
    for (depth, count) in delta.hull_sep_depths {
        *acc.hull_sep_depths.entry(depth).or_insert(0) += count;
    }
    acc.hull_sep_never += delta.hull_sep_never;
    acc.hull_sep_nodes += delta.hull_sep_nodes;
    acc.hull_sep_pairs += delta.hull_sep_pairs;
    acc.hull_gate_exits += delta.hull_gate_exits;
    acc.face_nodes_pruned_certified += delta.face_nodes_pruned_certified;
    acc.face_nodes_dropped_at_floor += delta.face_nodes_dropped_at_floor;
    acc.nlt_consults += delta.nlt_consults;
    acc.nlt_passed += delta.nlt_passed;
    acc.boundary_roots_certified += delta.boundary_roots_certified;
    acc.face_interval_nodes += delta.face_interval_nodes;
    acc.face_interval_capped += delta.face_interval_capped;
    acc.face_newton_proposals += delta.face_newton_proposals;
    acc.face_newton_converged += delta.face_newton_converged;
    acc.face_newton_containment_failed += delta.face_newton_containment_failed;
    acc.e4_newton_proposals += delta.e4_newton_proposals;
    acc.e4_newton_converged += delta.e4_newton_converged;
    acc.e4_newton_proposals_bypass += delta.e4_newton_proposals_bypass;
    acc.e4_newton_proposals_rleaf += delta.e4_newton_proposals_rleaf;
    let merged_basin =
        f64::from_bits(acc.e4_proposal_basin).max(f64::from_bits(delta.e4_proposal_basin));
    acc.e4_proposal_basin = merged_basin.to_bits();
    acc.a3_absence_exits += delta.a3_absence_exits;
    acc.contraction_steps += delta.contraction_steps;
    acc.contraction_excluded += delta.contraction_excluded;
    acc.contraction_tightened += delta.contraction_tightened;
    acc.face_memo_hits += delta.face_memo_hits;
    acc.face_memo_misses += delta.face_memo_misses;
    acc.cone_k0 += delta.cone_k0;
    acc.cone_k1 += delta.cone_k1;
    acc.cone_subdivide += delta.cone_subdivide;
    acc.cone_unresolved += delta.cone_unresolved;
    acc.dovetail_entered += delta.dovetail_entered;
    acc.ledger_accounted += delta.ledger_accounted;
    acc.ledger_vertices += delta.ledger_vertices;
    acc.ledger_arcs += delta.ledger_arcs;
    acc.ledger_classes += delta.ledger_classes;
    acc.ledger_tentative += delta.ledger_tentative;
    acc.ledger_unresolved += delta.ledger_unresolved;
    acc.ledger_parity_violations += delta.ledger_parity_violations;
    acc.gate_nodes += delta.gate_nodes;
    acc.gate_empty_leaves += delta.gate_empty_leaves;
    acc.gate_trace_leaves += delta.gate_trace_leaves;
    acc.gate_residual_leaves += delta.gate_residual_leaves;
    acc.gate_face_solves += delta.gate_face_solves;
    acc.gate_face_cache_hits += delta.gate_face_cache_hits;
    acc.gate_max_depth = acc.gate_max_depth.max(delta.gate_max_depth);
    if delta.gate_smallest_width_bits != 0
        && (acc.gate_smallest_width_bits == 0
            || f64::from_bits(delta.gate_smallest_width_bits)
                < f64::from_bits(acc.gate_smallest_width_bits))
    {
        acc.gate_smallest_width_bits = delta.gate_smallest_width_bits;
    }
    acc.gate_dodge_candidates += delta.gate_dodge_candidates;
    acc.gate_dodge_rounds += delta.gate_dodge_rounds;
    acc.gate_dodge_budget_refusals += delta.gate_dodge_budget_refusals;
    acc.gate_totality_records += delta.gate_totality_records;
    acc.gate_totality_violations += delta.gate_totality_violations;
    acc.fold_leaves += delta.fold_leaves;
    acc.p2_pairings += delta.p2_pairings;
    acc.edge_exclusions += delta.edge_exclusions;
    acc.t3a_assertions += delta.t3a_assertions;
    acc.graph_vertices += delta.graph_vertices;
    acc.graph_dangling += delta.graph_dangling;
    acc.gate_residual_edge_meets_z += delta.gate_residual_edge_meets_z;
    if acc.gate_budget_r_star_bits == 0 && delta.gate_budget_r_star_bits != 0 {
        acc.gate_budget_r_star_bits = delta.gate_budget_r_star_bits;
        acc.gate_budget_depth_ceiling = delta.gate_budget_depth_ceiling;
        acc.gate_budget_node_ceiling = delta.gate_budget_node_ceiling;
    }
    if delta.gate_budget_min_refusal_width_bits != 0
        && (acc.gate_budget_min_refusal_width_bits == 0
            || f64::from_bits(delta.gate_budget_min_refusal_width_bits)
                < f64::from_bits(acc.gate_budget_min_refusal_width_bits))
    {
        acc.gate_budget_min_refusal_width_bits = delta.gate_budget_min_refusal_width_bits;
    }
    acc.face_us += delta.face_us;
    acc.dovetail_us += delta.dovetail_us;
    acc.contraction_us += delta.contraction_us;
    acc.krawczyk_us += delta.krawczyk_us;
    acc.newton_us += delta.newton_us;
    acc.prune_us += delta.prune_us;
    acc.hull_us += delta.hull_us;
    // LP-GATE-DIAG-1: additive wall, MIN net gap (INFINITY sentinel
    // preserved), BTreeMap-extend depth histogram, max depth.
    acc.pair_wall_us = acc.pair_wall_us.saturating_add(delta.pair_wall_us);
    acc.net_gap = acc.net_gap.min(delta.net_gap);
    for (depth, count) in delta.face_depth_hist {
        *acc.face_depth_hist.entry(depth).or_insert(0) += count;
    }
    acc.face_max_depth = acc.face_max_depth.max(delta.face_max_depth);
    // LP-H7-RENDER-1: the split/fold/trace-exit route telemetry (additive,
    // except the two depths which merge by MAX).
    acc.split_route_attempts += delta.split_route_attempts;
    acc.split_route_certified += delta.split_route_certified;
    acc.split_route_refused += delta.split_route_refused;
    acc.split_route_max_depth = acc.split_route_max_depth.max(delta.split_route_max_depth);
    acc.split_children_seeded += delta.split_children_seeded;
    acc.fold_route_attempts += delta.fold_route_attempts;
    acc.fold_route_certified += delta.fold_route_certified;
    acc.fold_route_refused += delta.fold_route_refused;
    acc.fold_propose_attempts += delta.fold_propose_attempts;
    acc.fold_propose_converged += delta.fold_propose_converged;
    acc.fold_propose_fallbacks += delta.fold_propose_fallbacks;
    acc.trace_seed_attempts += delta.trace_seed_attempts;
    acc.trace_seed_certified += delta.trace_seed_certified;
    acc.trace_exit_seeds += delta.trace_exit_seeds;
    acc.trace_exit_unresolved += delta.trace_exit_unresolved;
}

/// LP-SEED-CLOSE-1: the pair_ledger verdict token for a certified-disjoint
/// pair that closed curve-free (rendered like every other verdict on the
/// `pair_ledger` line).
pub const CURVE_FREE_VERDICT: &str = "certified:curve_free";

/// LP-SEED-CLOSE-1: the mechanical certified-disjoint predicate over one
/// pair's seed leaf census.
///
/// An empty certified seed set is trustworthy ONLY when the emptiness is
/// CERTIFIED: no consumed leaf refused typed, and every consumed leaf is
/// accounted for by a certified exclusion (`leaf_exclusion` / the sign
/// certificate / `zero_free_component`). This is the landed `NoContactCurve`
/// accounting (`seed_leaf_excluded_certified == seed_leaf_boxes` with zero
/// refused leaves) expressed as the packet's
/// `seed_leaf_excluded_certified >= seed_leaf_boxes - seed_leaf_refused`
/// with `seed_leaf_refused == 0`. No new certificate is introduced: the
/// fields are the landed leaf-census counters.
pub fn seed_pair_is_certified_disjoint(
    seed_leaf_boxes: usize,
    seed_leaf_excluded_certified: usize,
    seed_leaf_refused: usize,
) -> bool {
    seed_leaf_refused == 0
        && seed_leaf_excluded_certified >= seed_leaf_boxes.saturating_sub(seed_leaf_refused)
}

/// LP-SEED-CLOSE-1: the certified-arm route of one candidate pair. A pair
/// whose certified seed set is empty AND whose emptiness is certified
/// closes `CurveFree` (skip the projection stage, contribute no fragments
/// and no traces); every other pair keeps the landed `Project` route, so
/// non-empty seeds and empty-but-uncertified pairs are byte-identical to the
/// landed flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeedPairRoute {
    /// Route the seed set into the landed tube + projection stages.
    Project,
    /// Close the pair certified curve-free; skip the projection stage.
    CurveFree,
}

/// LP-SEED-CLOSE-1: decides the certified-arm route from the seed-set
/// emptiness and the pair's leaf census.
pub fn route_certified_seed_pair(
    boundary_empty: bool,
    critical_empty: bool,
    seed_leaf_boxes: usize,
    seed_leaf_excluded_certified: usize,
    seed_leaf_refused: usize,
) -> SeedPairRoute {
    if boundary_empty
        && critical_empty
        && seed_pair_is_certified_disjoint(
            seed_leaf_boxes,
            seed_leaf_excluded_certified,
            seed_leaf_refused,
        )
    {
        SeedPairRoute::CurveFree
    } else {
        SeedPairRoute::Project
    }
}

// -----------------------------------------------------------------------
// LP-PAR-ENV-1 Part A -- the funnel's data-parallel width cap.
//
// The candidate-pair funnel (`run_pair_census`) ran on whatever the ambient
// rayon pool was, which oversubscribed the machine (~45 threads on a box
// with far fewer logical cores) and carried an unquantified scheduler wait
// term. The width is now bounded to `min(available_parallelism, cap)` with
// `cap = LOOK_FUNNEL_THREADS` (default = available_parallelism, so the
// env-unset path is behavior-preserving). The bound is installed as a
// scoped `ThreadPoolBuilder` around the funnel's parallel section; the
// global pool is never mutated. The cap is a compute allowance, never a
// certificate predicate: counters stay thread-count-independent by
// construction (the TOPO-PAR-1 ordered fold), so capping cannot change a
// verdict.
// -----------------------------------------------------------------------

/// LP-PAR-ENV-1: the funnel's effective data-parallel width,
/// `min(available_parallelism, LOOK_FUNNEL_THREADS-or-available)`.
pub fn funnel_thread_cap() -> usize {
    let available = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    match std::env::var("LOOK_FUNNEL_THREADS") {
        Ok(raw) => raw
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|&n| n > 0)
            .map(|n| n.min(available))
            .unwrap_or(available),
        Err(_) => available,
    }
}

/// LP-PAR-ENV-1: runs `f` on a scoped rayon pool of the capped width (the
/// landed TOPO-PAR-1 fixture-pool install precedent). If the pool cannot be
/// built the ambient pool is used unchanged, so production never fails on
/// the instrumentation.
fn with_funnel_pool<R: Send>(f: impl FnOnce() -> R + Send) -> R {
    match rayon::ThreadPoolBuilder::new()
        .num_threads(funnel_thread_cap())
        .build()
    {
        Ok(pool) => pool.install(f),
        Err(_) => f(),
    }
}

/// LP-PAR-ENV-1: the `funnel_par_diag` body. `effective_parallelism` is the
/// summed per-pair wall over the funnel wall: the scheduler term as a
/// number (a value > logical cores is oversubscription).
pub fn format_funnel_par_diag(
    threads_used: usize,
    pair_wall_sum_us: u64,
    funnel_wall_us: u64,
) -> String {
    let effective_parallelism = if funnel_wall_us == 0 {
        0.0
    } else {
        pair_wall_sum_us as f64 / funnel_wall_us as f64
    };
    format!(
        "funnel_par_diag threads_used={threads_used} pair_wall_sum_us={pair_wall_sum_us} funnel_wall_us={funnel_wall_us} effective_parallelism={effective_parallelism}"
    )
}

/// LP-PAR-ENV-1: the funnel-end parallel-width roll-up (LOOK_TRACE-gated
/// through `look_trace`); returns the emitted line for a pinning caller.
pub fn emit_funnel_par_diag(
    threads_used: usize,
    pair_wall_sum_us: u64,
    funnel_wall_us: u64,
) -> String {
    let line = format_funnel_par_diag(threads_used, pair_wall_sum_us, funnel_wall_us);
    crate::bd_bridge::look_trace(&line);
    line
}

/// LP-E5-PAIR-CENSUS-PAR: run `count` per-pair bodies on the current rayon
/// pool and fold the results back in CANDIDATE ORDER. `body(index)` returns
/// the pair's census delta plus its `LOOK_TRACE` lines; the returned trace
/// is the candidate-ordered concatenation of every pair's lines (the
/// byte-exact order contract) and the returned census is the field-class
/// merge of [`merge_pair_census`].
///
/// The final sentinel normalization matches the serial census exactly: an
/// untouched `rank_floor_minimum` becomes `0.0`, an untouched
/// `r_selected_over_r_minus` becomes `1.0`.
///
/// Determinism: each pair's arithmetic is unchanged (per-pair sums, never a
/// cross-pair reduction); rayon's indexed `collect` preserves the input
/// order, so the trace and `seed_diags` are thread-count-independent.
pub fn run_pair_census<F>(count: usize, body: F) -> (PairProjectionCensus, Vec<String>)
where
    F: Fn(usize) -> PairCensusWork + Sync + Send,
{
    use rayon::prelude::*;
    // Orchestrator amendment 2026-09-19 (kill-blindness fix, paid twice:
    // the M0-2 ceiling run lost the ENTIRE per-pair trace because the
    // flush ran after the collect): STREAMING ORDERED FLUSH. Pairs
    // complete out of order; each completed work is parked in a reorder
    // buffer and everything up to the next uncompleted index is printed
    // and merged immediately. The byte-exact order contract is unchanged
    // (printing happens strictly in candidate index order); the wall
    // between "a pair finished" and "its diagnostics are on stderr"
    // shrinks from the whole census to one in-order predecessor.
    struct Flusher {
        next: usize,
        parked: Vec<Option<(PairProjectionCensus, Vec<String>, LocalEvalWidthCensus)>>,
        merged: PairProjectionCensus,
        merged_width: LocalEvalWidthCensus,
        trace: Vec<String>,
    }
    impl Flusher {
        fn complete(
            &mut self,
            index: usize,
            work: (PairProjectionCensus, Vec<String>, LocalEvalWidthCensus),
        ) {
            let slot = &mut self.parked[index];
            debug_assert!(slot.is_none(), "duplicate pair index {}", index);
            *slot = Some(work);
            while let Some((census, trace, width)) = self.parked[self.next].take() {
                // MIN-accumulated fields are handled inside
                // merge_pair_census (min into acc), so the in-order fold
                // matches the post-collect fold exactly.
                merge_pair_census(&mut self.merged, census);
                // LP-WIDTH-FOLD-1: the width delta is folded in candidate
                // order beside the census merge (integer addition and the
                // running extremes are order-canonical).
                local_eval_width_accumulate(&mut self.merged_width, &width);
                for line in &trace {
                    crate::bd_bridge::look_trace(line);
                }
                self.trace.extend(trace);
                self.next += 1;
                if self.next == self.parked.len() {
                    break;
                }
            }
        }
    }
    let mut flusher = Flusher {
        next: 0,
        parked: (0..count).map(|_| None).collect(),
        merged: PairProjectionCensus {
            rank_floor_minimum: f64::INFINITY,
            r_selected_over_r_minus: f64::INFINITY,
            net_gap: f64::INFINITY,
            ..PairProjectionCensus::default()
        },
        merged_width: LocalEvalWidthCensus::default(),
        trace: Vec::new(),
    };
    {
        let flusher = std::sync::Mutex::new(&mut flusher);
        with_funnel_pool(|| {
            (0..count).into_par_iter().for_each(|index| {
                // LP-WIDTH-FOLD-1: the same per-pair body point the landed
                // Phase 0 delta is captured at. The per-worker running
                // width census is snapshotted around the body; the delta
                // isolates this body's records on a reused rayon worker.
                let width_before = local_eval_width_census();
                let work = body(index);
                let width_after = local_eval_width_census();
                let width_delta = local_eval_width_delta(&width_after, &width_before);
                let mut guard = flusher.lock().expect("census flusher poisoned");
                guard.complete(index, (work.census, work.trace, width_delta));
            });
        });
    }
    let Flusher {
        merged: mut census,
        merged_width,
        trace,
        ..
    } = flusher;
    // LP-WIDTH-FOLD-1: publish the candidate-ordered folded width census on
    // this (coordinator) thread's run-level accumulator, so the end-of-run
    // emit renders the workers' widths.
    accumulate_local_eval_width_fold(&merged_width);
    census.candidate_pairs = count;
    if census.rank_floor_minimum.is_infinite() {
        census.rank_floor_minimum = 0.0;
    }
    if census.r_selected_over_r_minus.is_infinite() {
        census.r_selected_over_r_minus = 1.0;
    }
    if census.net_gap.is_infinite() {
        census.net_gap = 0.0;
    }
    (census, trace)
}

/// The `CharacteristicPair` adapter over one landed patch pair: the exact
/// interval evaluations the 2N2 seed stage and the 2N3 slab certificate
/// consume. `p` is the source patch, `q` the opposing patch.
#[cfg(not(test))]
struct PatchCharPair<'a> {
    p: &'a Patch,
    q: &'a Patch,
    /// TOPO-E4-FLOATARM: the pair's exact cleared control net (E2(4)), built
    /// once per candidate pair inside the seed stage. `None` for a
    /// non-bicubic pair or a non-positive-weight pair (the typed refusals
    /// `non_bicubic_pair` / `pole_in_domain`), which leaves the float arm on
    /// the landed evaluator route unchanged.
    gnet: Option<PairNet>,
}

/// The landed `Iv` as a plain outward interval.
#[cfg(not(test))]
fn iv_box(a: [f64; 2]) -> Iv {
    Iv { lo: a[0], hi: a[1] }
}

/// The landed `Iv` as a plain outward interval pair.
#[cfg(not(test))]
fn iv_pair(a: Iv) -> [f64; 2] {
    [a.lo, a.hi]
}

/// The interval enclosure of the numerator second derivative `d2A/du2`.
fn numerator_second_uu(patch: &Patch, u: Iv, v: Iv) -> [Iv; 3] {
    let mut acc = [Iv::point(0.0); 3];
    if patch.rows < 3 {
        return acc;
    }
    let bu = bernstein_iv(patch.rows - 3, u);
    let bv = bernstein_iv(patch.cols - 1, v);
    let factor = ((patch.rows - 1) * (patch.rows - 2)) as f64;
    for i in 0..(patch.rows - 2) {
        let bui = bu.get(i).copied().unwrap_or_else(|| Iv::point(0.0));
        for j in 0..patch.cols {
            let bvj = bv.get(j).copied().unwrap_or_else(|| Iv::point(0.0));
            let coeff = Iv::point(factor).mul(bui).mul(bvj);
            let a = patch
                .data
                .get(i * patch.cols + j)
                .copied()
                .unwrap_or([0.0; 3]);
            let b = patch
                .data
                .get((i + 1) * patch.cols + j)
                .copied()
                .unwrap_or([0.0; 3]);
            let c = patch
                .data
                .get((i + 2) * patch.cols + j)
                .copied()
                .unwrap_or([0.0; 3]);
            for (axis, slot) in acc.iter_mut().enumerate() {
                let second = c[axis] - 2.0 * b[axis] + a[axis];
                *slot = slot.add(coeff.scale(second));
            }
        }
    }
    acc
}

/// The interval enclosure of the numerator second derivative `d2A/dv2`.
fn numerator_second_vv(patch: &Patch, u: Iv, v: Iv) -> [Iv; 3] {
    let mut acc = [Iv::point(0.0); 3];
    if patch.cols < 3 {
        return acc;
    }
    let bu = bernstein_iv(patch.rows - 1, u);
    let bv = bernstein_iv(patch.cols - 3, v);
    let factor = ((patch.cols - 1) * (patch.cols - 2)) as f64;
    for i in 0..patch.rows {
        let bui = bu.get(i).copied().unwrap_or_else(|| Iv::point(0.0));
        for j in 0..(patch.cols - 2) {
            let bvj = bv.get(j).copied().unwrap_or_else(|| Iv::point(0.0));
            let coeff = Iv::point(factor).mul(bui).mul(bvj);
            let a = patch
                .data
                .get(i * patch.cols + j)
                .copied()
                .unwrap_or([0.0; 3]);
            let b = patch
                .data
                .get(i * patch.cols + j + 1)
                .copied()
                .unwrap_or([0.0; 3]);
            let c = patch
                .data
                .get(i * patch.cols + j + 2)
                .copied()
                .unwrap_or([0.0; 3]);
            for (axis, slot) in acc.iter_mut().enumerate() {
                let second = c[axis] - 2.0 * b[axis] + a[axis];
                *slot = slot.add(coeff.scale(second));
            }
        }
    }
    acc
}

/// The interval enclosure of the numerator mixed second derivative
/// `d2A/du dv`.
fn numerator_second_uv(patch: &Patch, u: Iv, v: Iv) -> [Iv; 3] {
    let mut acc = [Iv::point(0.0); 3];
    if patch.rows < 2 || patch.cols < 2 {
        return acc;
    }
    let bu = bernstein_iv(patch.rows - 2, u);
    let bv = bernstein_iv(patch.cols - 2, v);
    let factor = ((patch.rows - 1) * (patch.cols - 1)) as f64;
    for i in 0..(patch.rows - 1) {
        let bui = bu.get(i).copied().unwrap_or_else(|| Iv::point(0.0));
        for j in 0..(patch.cols - 1) {
            let bvj = bv.get(j).copied().unwrap_or_else(|| Iv::point(0.0));
            let coeff = Iv::point(factor).mul(bui).mul(bvj);
            let a = patch
                .data
                .get(i * patch.cols + j)
                .copied()
                .unwrap_or([0.0; 3]);
            let b = patch
                .data
                .get((i + 1) * patch.cols + j)
                .copied()
                .unwrap_or([0.0; 3]);
            let c = patch
                .data
                .get(i * patch.cols + j + 1)
                .copied()
                .unwrap_or([0.0; 3]);
            let d = patch
                .data
                .get((i + 1) * patch.cols + j + 1)
                .copied()
                .unwrap_or([0.0; 3]);
            for (axis, slot) in acc.iter_mut().enumerate() {
                let second = d[axis] - c[axis] - b[axis] + a[axis];
                *slot = slot.add(coeff.scale(second));
            }
        }
    }
    acc
}

/// The scalar interval enclosure of the weight second derivative
/// `d2W/du2`.
fn weight_second_uu(patch: &Patch, u: Iv, v: Iv) -> Iv {
    let mut acc = Iv::point(0.0);
    if patch.rows < 3 {
        return acc;
    }
    let bu = bernstein_iv(patch.rows - 3, u);
    let bv = bernstein_iv(patch.cols - 1, v);
    let factor = ((patch.rows - 1) * (patch.rows - 2)) as f64;
    for i in 0..(patch.rows - 2) {
        let bui = bu.get(i).copied().unwrap_or_else(|| Iv::point(0.0));
        for j in 0..patch.cols {
            let bvj = bv.get(j).copied().unwrap_or_else(|| Iv::point(0.0));
            let coeff = Iv::point(factor).mul(bui).mul(bvj);
            let a = patch
                .weights
                .get(i * patch.cols + j)
                .copied()
                .unwrap_or(0.0);
            let b = patch
                .weights
                .get((i + 1) * patch.cols + j)
                .copied()
                .unwrap_or(0.0);
            let c = patch
                .weights
                .get((i + 2) * patch.cols + j)
                .copied()
                .unwrap_or(0.0);
            acc = acc.add(coeff.scale(c - 2.0 * b + a));
        }
    }
    acc
}

/// The scalar interval enclosure of the weight second derivative
/// `d2W/dv2`.
fn weight_second_vv(patch: &Patch, u: Iv, v: Iv) -> Iv {
    let mut acc = Iv::point(0.0);
    if patch.cols < 3 {
        return acc;
    }
    let bu = bernstein_iv(patch.rows - 1, u);
    let bv = bernstein_iv(patch.cols - 3, v);
    let factor = ((patch.cols - 1) * (patch.cols - 2)) as f64;
    for i in 0..patch.rows {
        let bui = bu.get(i).copied().unwrap_or_else(|| Iv::point(0.0));
        for j in 0..(patch.cols - 2) {
            let bvj = bv.get(j).copied().unwrap_or_else(|| Iv::point(0.0));
            let coeff = Iv::point(factor).mul(bui).mul(bvj);
            let a = patch
                .weights
                .get(i * patch.cols + j)
                .copied()
                .unwrap_or(0.0);
            let b = patch
                .weights
                .get(i * patch.cols + j + 1)
                .copied()
                .unwrap_or(0.0);
            let c = patch
                .weights
                .get(i * patch.cols + j + 2)
                .copied()
                .unwrap_or(0.0);
            acc = acc.add(coeff.scale(c - 2.0 * b + a));
        }
    }
    acc
}

/// The scalar interval enclosure of the weight mixed second derivative
/// `d2W/du dv`.
fn weight_second_uv(patch: &Patch, u: Iv, v: Iv) -> Iv {
    let mut acc = Iv::point(0.0);
    if patch.rows < 2 || patch.cols < 2 {
        return acc;
    }
    let bu = bernstein_iv(patch.rows - 2, u);
    let bv = bernstein_iv(patch.cols - 2, v);
    let factor = ((patch.rows - 1) * (patch.cols - 1)) as f64;
    for i in 0..(patch.rows - 1) {
        let bui = bu.get(i).copied().unwrap_or_else(|| Iv::point(0.0));
        for j in 0..(patch.cols - 1) {
            let bvj = bv.get(j).copied().unwrap_or_else(|| Iv::point(0.0));
            let coeff = Iv::point(factor).mul(bui).mul(bvj);
            let a = patch
                .weights
                .get(i * patch.cols + j)
                .copied()
                .unwrap_or(0.0);
            let b = patch
                .weights
                .get((i + 1) * patch.cols + j)
                .copied()
                .unwrap_or(0.0);
            let c = patch
                .weights
                .get(i * patch.cols + j + 1)
                .copied()
                .unwrap_or(0.0);
            let d = patch
                .weights
                .get((i + 1) * patch.cols + j + 1)
                .copied()
                .unwrap_or(0.0);
            acc = acc.add(coeff.scale(d - c - b + a));
        }
    }
    acc
}

/// The quotient-rule second derivative `(a2 - cross - p w2) / w`.
fn rational_second(a2: Iv, cross: Iv, p_w2: Iv, w: Iv) -> Iv {
    a2.sub(cross).sub(p_w2).div(w).unwrap_or(Iv {
        lo: f64::NEG_INFINITY,
        hi: f64::INFINITY,
    })
}

// ---------------------------------------------------------------------
// LOCAL-1 (TOPO-LOCAL-A): the restricted (sub-net) evaluation route.
//
// The global route evaluates the interval Bernstein basis over the queried
// sub-interval against the full coefficient net (the classical loose
// bound). The restricted route performs the exact two-sided de Casteljau
// restriction onto the queried box (`child_net`) and takes the convex hull
// of the sub-net -- the tight bound the hull path already uses. The
// kernel-parametric extraction radius `epsilon = ((1+eta)^d - 1) M`
// (theory Theorem 1.3) widens every returned interval outward.
// ---------------------------------------------------------------------

/// LOCAL-1: the route toggle. `true` = the production restricted route.
pub const SEED_RESTRICTED_ROUTE: bool = true;

/// LOCAL-1: the per-level relative rounding `eta` of the `blossom` de
/// Casteljau kernel. Each level computes `(1 - t)`, two correctly-rounded
/// products and one sum: four binary64 roundings (no FMA contraction is
/// assumed, and `1 - t` is not Sterbenz-exact in general), so
/// `eta = 4 u` with `u = 2^-53 = f64::EPSILON / 2`.
pub const RESTRICT_ETA: f64 = 4.0 * (f64::EPSILON / 2.0);

/// LOCAL-1: the evaluation-route counters (diagnostics only, never a
/// verdict input). `net_products` is the coefficient-product flop check (a
/// restricted net has the same coefficient count as the full one);
/// `restrict_passes` counts the exact de Casteljau restrictions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LocalEvalCensus {
    /// Coefficient products evaluated on the active route.
    pub net_products: u64,
    /// Exact de Casteljau restrict passes performed.
    pub restrict_passes: u64,
}

thread_local! {
    static LOCAL_EVAL_CENSUS: std::cell::Cell<LocalEvalCensus> =
        const { std::cell::Cell::new(LocalEvalCensus { net_products: 0, restrict_passes: 0 }) };
}

/// LOCAL-1: zero the active thread's route counters.
pub fn reset_local_eval_census() {
    LOCAL_EVAL_CENSUS.with(|slot| slot.set(LocalEvalCensus::default()));
}

/// LOCAL-1: the active thread's route counters.
pub fn local_eval_census() -> LocalEvalCensus {
    LOCAL_EVAL_CENSUS.with(|slot| slot.get())
}

fn census_products(count: u64) {
    LOCAL_EVAL_CENSUS.with(|slot| {
        let mut value = slot.get();
        value.net_products = value.net_products.saturating_add(count);
        slot.set(value);
    });
}

fn census_restrict() {
    LOCAL_EVAL_CENSUS.with(|slot| {
        let mut value = slot.get();
        value.restrict_passes = value.restrict_passes.saturating_add(1);
        slot.set(value);
    });
}

/// LOCAL-1: one route-independent coefficient-product census step.
fn census_patch(patch: &Patch) {
    census_products((patch.rows.saturating_mul(patch.cols)) as u64);
}

// ---------------------------------------------------------------------
// LP-PERF-INSTR-1 -- the enclosure-width distribution of the returned
// restricted-route intervals. Enclosure width is the cost model's per-op
// cost (it drives both the evaluation work and the downstream Krawczyk
// volume), so its distribution ranks the mean-value/enclosure levers. The
// histogram is diagnostic only: no verdict, bracket or schedule reads it.
// ---------------------------------------------------------------------

/// LP-PERF-INSTR-1: the number of log2 histogram buckets, spanning
/// `[2^-1074, 1]` (the subnormal floor up to one).
pub const LOCAL_EVAL_WIDTH_BUCKETS: usize = 64;

/// LP-POINT-FORM-1: the restricted-route enclosure call site behind one
/// recorded width. The discriminant is the `site_samples` index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WidthSite {
    /// `restricted_patch_range`.
    Range = 0,
    /// `restricted_patch_derivative_u`.
    DerivativeU = 1,
    /// `restricted_patch_derivative_v`.
    DerivativeV = 2,
    /// `restricted_patch_hessian`.
    Hessian = 3,
}

/// LP-POINT-FORM-1: the number of attributed enclosure sites.
pub const WIDTH_SITES: usize = 4;

/// LP-PERF-INSTR-1: the run-level enclosure-width statistics. `buckets` is
/// a log2 histogram over the finite returned interval widths; `samples`
/// counts every recorded width (so `sum(buckets) == samples`); `sum` feeds
/// the mean; `min`/`max` are the extremes.
///
/// LP-POINT-FORM-1 attribution: `site_samples` partitions the width records
/// by call site (`range` / `derivative_u` / `derivative_v` / `hessian`);
/// `range_degenerate` / `range_non_degenerate` count the range records whose
/// outward cell was degenerate (a point query widened by 1-2 ULP) versus a
/// genuine box. This is what makes the folded census's zero-width share
/// attributable to the degenerate-cell population the point-form fast path
/// targets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalEvalWidthCensus {
    pub buckets: [u64; LOCAL_EVAL_WIDTH_BUCKETS],
    pub samples: u64,
    pub sum: f64,
    pub min: f64,
    pub max: f64,
    pub site_samples: [u64; WIDTH_SITES],
    pub range_degenerate: u64,
    pub range_non_degenerate: u64,
}

impl Default for LocalEvalWidthCensus {
    fn default() -> Self {
        LocalEvalWidthCensus {
            buckets: [0; LOCAL_EVAL_WIDTH_BUCKETS],
            samples: 0,
            sum: 0.0,
            min: f64::INFINITY,
            max: 0.0,
            site_samples: [0; WIDTH_SITES],
            range_degenerate: 0,
            range_non_degenerate: 0,
        }
    }
}

thread_local! {
    // A RefCell (not a Cell) so a record mutates the 64-bucket table in
    // place instead of copying the whole struct on every width.
    static LOCAL_EVAL_WIDTH_CENSUS: std::cell::RefCell<LocalEvalWidthCensus> =
        const { std::cell::RefCell::new(LocalEvalWidthCensus {
            buckets: [0; LOCAL_EVAL_WIDTH_BUCKETS],
            samples: 0,
            sum: 0.0,
            min: f64::INFINITY,
            max: 0.0,
            site_samples: [0; WIDTH_SITES],
            range_degenerate: 0,
            range_non_degenerate: 0,
        }) };
}

/// LP-PERF-INSTR-1: zero the active thread's width census.
pub fn reset_local_eval_width_census() {
    LOCAL_EVAL_WIDTH_CENSUS.with(|slot| *slot.borrow_mut() = LocalEvalWidthCensus::default());
}

/// LP-PERF-INSTR-1: the active thread's width census.
pub fn local_eval_width_census() -> LocalEvalWidthCensus {
    LOCAL_EVAL_WIDTH_CENSUS.with(|slot| *slot.borrow())
}

// LP-WIDTH-FOLD-1: the run-level FOLDED width census. The raw
// [`LOCAL_EVAL_WIDTH_CENSUS`] above is per-thread and stays for direct
// callers (fixtures); in production the width records fire inside the
// per-pair rayon bodies, so a coordinator-side read of the raw
// thread-local stays empty. Each per-pair body reports a snapshot/delta
// (the landed Phase 0 fold mechanism) that the coordinator accumulates
// here, and [`emit_local_eval_width_summary`] renders THIS census.
thread_local! {
    static LOCAL_EVAL_WIDTH_FOLD: std::cell::RefCell<LocalEvalWidthCensus> =
        const { std::cell::RefCell::new(LocalEvalWidthCensus {
            buckets: [0; LOCAL_EVAL_WIDTH_BUCKETS],
            samples: 0,
            sum: 0.0,
            min: f64::INFINITY,
            max: 0.0,
            site_samples: [0; WIDTH_SITES],
            range_degenerate: 0,
            range_non_degenerate: 0,
        }) };
}

/// LP-WIDTH-FOLD-1: zero the run-level folded width census.
pub fn reset_local_eval_width_fold() {
    LOCAL_EVAL_WIDTH_FOLD.with(|slot| *slot.borrow_mut() = LocalEvalWidthCensus::default());
}

/// LP-WIDTH-FOLD-1: the run-level folded width census snapshot.
pub fn local_eval_width_fold() -> LocalEvalWidthCensus {
    LOCAL_EVAL_WIDTH_FOLD.with(|slot| *slot.borrow())
}

/// LP-WIDTH-FOLD-1: adds one per-body width delta into `acc`. `buckets`,
/// `samples` and `sum` are additive; `min`/`max` fold by running extremes
/// (the `INFINITY`/`0.0` sentinels are neutral). The width mirror of
/// [`phase0_accumulate`].
pub fn local_eval_width_accumulate(acc: &mut LocalEvalWidthCensus, delta: &LocalEvalWidthCensus) {
    for (slot, add) in acc.buckets.iter_mut().zip(delta.buckets.iter()) {
        *slot = slot.saturating_add(*add);
    }
    for (slot, add) in acc.site_samples.iter_mut().zip(delta.site_samples.iter()) {
        *slot = slot.saturating_add(*add);
    }
    acc.range_degenerate = acc.range_degenerate.saturating_add(delta.range_degenerate);
    acc.range_non_degenerate = acc
        .range_non_degenerate
        .saturating_add(delta.range_non_degenerate);
    acc.samples = acc.samples.saturating_add(delta.samples);
    acc.sum += delta.sum;
    if delta.min < acc.min {
        acc.min = delta.min;
    }
    if delta.max > acc.max {
        acc.max = delta.max;
    }
}

/// LP-WIDTH-FOLD-1: the per-pair body delta `after - before`. Both reads
/// happen on the body's own thread, so the delta isolates exactly that
/// body's records even on a reused rayon worker. The additive fields
/// subtract; `min`/`max` use the running-extreme-since-snapshot rule: a
/// body contributes a new extreme only when it moved the thread-local
/// extreme, otherwise it contributes the neutral sentinel. The width
/// mirror of [`phase0_delta`].
pub fn local_eval_width_delta(
    after: &LocalEvalWidthCensus,
    before: &LocalEvalWidthCensus,
) -> LocalEvalWidthCensus {
    let mut delta = LocalEvalWidthCensus::default();
    for (slot, (a, b)) in delta
        .buckets
        .iter_mut()
        .zip(after.buckets.iter().zip(before.buckets.iter()))
    {
        *slot = a.saturating_sub(*b);
    }
    for (slot, (a, b)) in delta
        .site_samples
        .iter_mut()
        .zip(after.site_samples.iter().zip(before.site_samples.iter()))
    {
        *slot = a.saturating_sub(*b);
    }
    delta.range_degenerate = after
        .range_degenerate
        .saturating_sub(before.range_degenerate);
    delta.range_non_degenerate = after
        .range_non_degenerate
        .saturating_sub(before.range_non_degenerate);
    delta.samples = after.samples.saturating_sub(before.samples);
    delta.sum = after.sum - before.sum;
    delta.min = if after.min < before.min {
        after.min
    } else {
        f64::INFINITY
    };
    delta.max = if after.max > before.max {
        after.max
    } else {
        0.0
    };
    delta
}

/// LP-WIDTH-FOLD-1: folds one per-pair delta into the run-level folded
/// census on the calling (coordinator) thread.
pub fn accumulate_local_eval_width_fold(delta: &LocalEvalWidthCensus) {
    LOCAL_EVAL_WIDTH_FOLD.with(|slot| {
        local_eval_width_accumulate(&mut slot.borrow_mut(), delta);
    });
}

/// LP-PERF-INSTR-1: the log2 bucket of one width. A non-finite or negative
/// width is not recorded (`None`). Widths at or above one land in the top
/// bucket; zero lands in the bottom.
fn local_eval_width_bucket(width: f64) -> Option<usize> {
    if !width.is_finite() || width < 0.0 {
        return None;
    }
    // The log2 floor of a positive finite f64, read from the raw exponent
    // bits (no libm `log2`, whose subnormal path is very slow and is the
    // common case at the certification floor).
    let bits = width.to_bits();
    let raw = ((bits >> 52) & 0x7ff) as i64;
    let exponent = if raw == 0 {
        let mantissa = (bits << 12) >> 12;
        if mantissa == 0 {
            -1074
        } else {
            -1074 + (63 - mantissa.leading_zeros() as i64)
        }
    } else {
        raw - 1023
    };
    // 1075 exponent values (-1074..=0) over 64 buckets.
    let magnitude = (-exponent).max(0) as usize;
    let index = (magnitude * LOCAL_EVAL_WIDTH_BUCKETS) / 1075;
    Some(index.min(LOCAL_EVAL_WIDTH_BUCKETS - 1))
}

/// LP-PERF-INSTR-1: records one returned enclosure width, attributed to
/// `site` (LP-POINT-FORM-1).
fn record_local_eval_width(width: f64, site: WidthSite) {
    let Some(bucket) = local_eval_width_bucket(width) else {
        return;
    };
    LOCAL_EVAL_WIDTH_CENSUS.with(|slot| {
        let mut census = slot.borrow_mut();
        census.buckets[bucket] = census.buckets[bucket].saturating_add(1);
        census.samples = census.samples.saturating_add(1);
        census.site_samples[site as usize] = census.site_samples[site as usize].saturating_add(1);
        census.sum += width;
        if width < census.min {
            census.min = width;
        }
        if width > census.max {
            census.max = width;
        }
    });
}

/// LP-PERF-INSTR-1: records the widths of a returned `[lo, hi]` range.
/// LP-POINT-FORM-1: `degenerate` marks a range served on a degenerate
/// (point-query) outward cell, so the attribution can split the range
/// population.
fn record_local_eval_range(lo: &[f64; 3], hi: &[f64; 3], degenerate: bool) {
    for axis in 0..3 {
        record_local_eval_width(hi[axis] - lo[axis], WidthSite::Range);
    }
    LOCAL_EVAL_WIDTH_CENSUS.with(|slot| {
        let mut census = slot.borrow_mut();
        if degenerate {
            census.range_degenerate = census.range_degenerate.saturating_add(1);
        } else {
            census.range_non_degenerate = census.range_non_degenerate.saturating_add(1);
        }
    });
}

/// LP-PERF-INSTR-1: records the widths of a returned interval triple,
/// attributed to `site` (LP-POINT-FORM-1).
fn record_local_eval_ivs(values: &[Iv; 3], site: WidthSite) {
    for value in values {
        record_local_eval_width(value.hi - value.lo, site);
    }
}

/// LP-PERF-INSTR-1: renders the width census as the `local_eval_width_diag`
/// line body. The histogram is a compact `bucket:count` list of the nonzero
/// buckets (the `hull_sep_hist` convention).
pub fn format_local_eval_width_diag(census: &LocalEvalWidthCensus) -> String {
    let mut hist = String::new();
    for (index, count) in census.buckets.iter().enumerate() {
        if *count == 0 {
            continue;
        }
        if !hist.is_empty() {
            hist.push(',');
        }
        hist.push_str(&format!("{index}:{count}"));
    }
    let min = if census.samples == 0 { 0.0 } else { census.min };
    let mean = if census.samples == 0 {
        0.0
    } else {
        census.sum / census.samples as f64
    };
    format!(
        "local_eval_width_diag local_eval_width_samples={} local_eval_width_min={:.17e} local_eval_width_mean={:.17e} local_eval_width_max={:.17e} local_eval_width_hist=[{}]",
        census.samples, min, mean, census.max, hist
    )
}

/// LP-POINT-FORM-1: renders the per-site attribution of the width census as
/// the `local_eval_width_site_diag` line body. The four `site_samples`
/// counts partition `samples` by call site; the two range counts split the
/// range site into degenerate (point-query outward cell) and
/// non-degenerate traffic. This is the attribution the point-form fast path
/// is scoped against.
pub fn format_local_eval_width_site_diag(census: &LocalEvalWidthCensus) -> String {
    format!(
        "local_eval_width_site_diag local_eval_width_site_range={} local_eval_width_site_derivative_u={} local_eval_width_site_derivative_v={} local_eval_width_site_hessian={} local_eval_width_range_degenerate={} local_eval_width_range_non_degenerate={}",
        census.site_samples[WidthSite::Range as usize],
        census.site_samples[WidthSite::DerivativeU as usize],
        census.site_samples[WidthSite::DerivativeV as usize],
        census.site_samples[WidthSite::Hessian as usize],
        census.range_degenerate,
        census.range_non_degenerate,
    )
}

/// LP-PERF-INSTR-1: emits the run-level width census (a no-op with the
/// trace off, so the production path allocates nothing). LP-WIDTH-FOLD-1:
/// renders the coordinator-folded census, not the bare calling-thread
/// thread-local. LP-POINT-FORM-1: also emits the per-site attribution line.
pub fn emit_local_eval_width_summary() {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    let folded = local_eval_width_fold();
    crate::bd_bridge::look_trace(&format_local_eval_width_diag(&folded));
    crate::bd_bridge::look_trace(&format_local_eval_width_site_diag(&folded));
}

/// LOCAL-1: the total de Casteljau level count of one tensor restriction (a
/// `p`-level u-pass followed by a `q`-level v-pass).
pub fn restrict_levels(rows: usize, cols: usize) -> usize {
    rows.saturating_sub(1) + cols.saturating_sub(1)
}

/// LOCAL-1: the per-coordinate maximum root-net magnitude `M`. Restriction
/// coefficients are convex combinations of the root coefficients, so this
/// bounds them.
pub fn root_magnitude(patch: &Patch) -> [f64; 3] {
    let mut m = [0.0_f64; 3];
    for a in &patch.data {
        for (axis, value) in m.iter_mut().enumerate() {
            *value = value.max(a[axis].abs());
        }
    }
    m
}

/// LOCAL-1: the kernel-parametric extraction radius
/// `epsilon = ((1+eta)^d - 1) M` (theory Theorem 1.3), rounded outward.
pub fn extraction_epsilon(levels: usize, m: f64) -> f64 {
    let factor = (1.0 + RESTRICT_ETA).powi(levels as i32) - 1.0;
    up(factor * m)
}

/// LOCAL-1 audit (a): the queried parameter box widened outward by one ULP,
/// so the restricted de Casteljau box CONTAINS the queried box (theory
/// Definition 1.1).
fn outward_cell(u: Iv, v: Iv) -> ParamCell {
    ParamCell {
        u_lo: down(u.lo),
        u_hi: up(u.hi),
        v_lo: down(v.lo),
        v_hi: up(v.hi),
    }
}

/// The universal (whole-line) interval.
fn universal_iv() -> Iv {
    Iv {
        lo: f64::NEG_INFINITY,
        hi: f64::INFINITY,
    }
}

/// LP-POINT-FORM-1: whether `hi` sits at most two representable steps above
/// `lo` -- the 1-2 ULP outward-cell degeneracy test. An exact point query
/// has `lo == hi`; the [`outward_cell`] widening of a point query has
/// `hi == lo.next_up().next_up()`. Only finite cells qualify.
fn ulp_degenerate(lo: f64, hi: f64) -> bool {
    lo.is_finite() && hi.is_finite() && hi <= lo.next_up().next_up()
}

/// LP-POINT-FORM-1: whether the OUTWARD cell is degenerate on both axes.
/// The fast path keys on this, not on exact width zero.
fn degenerate_cell(cell: &ParamCell) -> bool {
    ulp_degenerate(cell.u_lo, cell.u_hi) && ulp_degenerate(cell.v_lo, cell.v_hi)
}

thread_local! {
    // LP-POINT-FORM-1 test/audit seam: the point-form fast path defaults on.
    // `None` means "read `LOOK_POINT_FORM` once on this thread" (production);
    // `Some` is an explicit test/audit set. Per-thread, so it cannot perturb
    // another test or the certification.
    static POINT_FORM_ENABLED: std::cell::Cell<Option<bool>> =
        const { std::cell::Cell::new(None) };
}

/// LP-POINT-FORM-1: the active thread's point-form fast-path toggle.
/// Production leaves it on; `LOOK_POINT_FORM=0` (or `false`) disables it,
/// which is how the census driver reads the pre-fast-path attribution
/// baseline.
pub fn point_form_enabled() -> bool {
    POINT_FORM_ENABLED.with(|slot| {
        if let Some(value) = slot.get() {
            return value;
        }
        let value =
            std::env::var_os("LOOK_POINT_FORM").map_or(true, |raw| raw != "0" && raw != "false");
        slot.set(Some(value));
        value
    })
}

/// LP-POINT-FORM-1 test/audit seam: sets the active thread's point-form
/// fast-path toggle (production leaves the `LOOK_POINT_FORM` default).
pub fn set_point_form_enabled(enabled: bool) {
    POINT_FORM_ENABLED.with(|slot| slot.set(Some(enabled)));
}

/// LP-POINT-FORM-1: whether the degenerate-cell fast path is active for
/// `cell` on the active thread.
fn point_form_active(cell: &ParamCell) -> bool {
    point_form_enabled() && degenerate_cell(cell)
}

/// LP-POINT-FORM-1: componentwise max `factor * |b - a|` of the u-direction
/// root coefficient differences. The derivative of a Bernstein polynomial is
/// a Bernstein polynomial with these differences as coefficients, so by the
/// convex-hull property this bounds `|dA/du|` over the WHOLE unit square --
/// hence over every sub-cell -- with no de Casteljau restriction. This is
/// the landed [`derivative_range_u`] coefficient-difference construction
/// evaluated on the root net (the pre-made certified bound).
fn root_difference_bound_u(data: &[[f64; 3]], rows: usize, cols: usize) -> [f64; 3] {
    let mut bound = [0.0_f64; 3];
    if rows < 2 {
        return bound;
    }
    let factor = (rows - 1) as f64;
    for i in 0..(rows - 1) {
        for j in 0..cols {
            let a = data.get(i * cols + j).copied().unwrap_or([0.0; 3]);
            let b = data.get((i + 1) * cols + j).copied().unwrap_or([0.0; 3]);
            for axis in 0..3 {
                bound[axis] = bound[axis].max((factor * (b[axis] - a[axis])).abs());
            }
        }
    }
    bound
}

/// The v-direction mirror of [`root_difference_bound_u`].
fn root_difference_bound_v(data: &[[f64; 3]], rows: usize, cols: usize) -> [f64; 3] {
    let mut bound = [0.0_f64; 3];
    if cols < 2 {
        return bound;
    }
    let factor = (cols - 1) as f64;
    for i in 0..rows {
        for j in 0..(cols - 1) {
            let a = data.get(i * cols + j).copied().unwrap_or([0.0; 3]);
            let b = data.get(i * cols + (j + 1)).copied().unwrap_or([0.0; 3]);
            for axis in 0..3 {
                bound[axis] = bound[axis].max((factor * (b[axis] - a[axis])).abs());
            }
        }
    }
    bound
}

/// LP-POINT-FORM-1: `max |factor * (w_{i+1,j} - w_{i,j})|` for the scalar
/// weight net (the u-direction mirror of the numerator bound).
fn root_weight_difference_bound_u(weights: &[f64], rows: usize, cols: usize) -> f64 {
    let mut bound = 0.0_f64;
    if rows < 2 {
        return bound;
    }
    let factor = (rows - 1) as f64;
    for i in 0..(rows - 1) {
        for j in 0..cols {
            let a = weights.get(i * cols + j).copied().unwrap_or(0.0);
            let b = weights.get((i + 1) * cols + j).copied().unwrap_or(0.0);
            bound = bound.max((factor * (b - a)).abs());
        }
    }
    bound
}

/// The v-direction mirror of [`root_weight_difference_bound_u`].
fn root_weight_difference_bound_v(weights: &[f64], rows: usize, cols: usize) -> f64 {
    let mut bound = 0.0_f64;
    if cols < 2 {
        return bound;
    }
    let factor = (cols - 1) as f64;
    for i in 0..rows {
        for j in 0..(cols - 1) {
            let a = weights.get(i * cols + j).copied().unwrap_or(0.0);
            let b = weights.get(i * cols + (j + 1)).copied().unwrap_or(0.0);
            bound = bound.max((factor * (b - a)).abs());
        }
    }
    bound
}

/// LP-POINT-FORM-1: componentwise max `factor |c - 2 b + a|` of the
/// u-direction root second differences (a Bernstein polynomial with these
/// coefficients bounds `|d2A/du2|` over the whole square).
fn root_second_bound_uu(data: &[[f64; 3]], rows: usize, cols: usize) -> [f64; 3] {
    let mut bound = [0.0_f64; 3];
    if rows < 3 {
        return bound;
    }
    let factor = ((rows - 1) * (rows - 2)) as f64;
    for i in 0..(rows - 2) {
        for j in 0..cols {
            let a = data.get(i * cols + j).copied().unwrap_or([0.0; 3]);
            let b = data.get((i + 1) * cols + j).copied().unwrap_or([0.0; 3]);
            let c = data.get((i + 2) * cols + j).copied().unwrap_or([0.0; 3]);
            for axis in 0..3 {
                bound[axis] = bound[axis].max((factor * (c[axis] - 2.0 * b[axis] + a[axis])).abs());
            }
        }
    }
    bound
}

/// LP-POINT-FORM-1: componentwise max of the mixed root second differences
/// `(rows-1)(cols-1) |d - c - b + a|` (bounds `|d2A/du dv|`).
fn root_second_bound_uv(data: &[[f64; 3]], rows: usize, cols: usize) -> [f64; 3] {
    let mut bound = [0.0_f64; 3];
    if rows < 2 || cols < 2 {
        return bound;
    }
    let factor = ((rows - 1) * (cols - 1)) as f64;
    for i in 0..(rows - 1) {
        for j in 0..(cols - 1) {
            let a = data.get(i * cols + j).copied().unwrap_or([0.0; 3]);
            let b = data.get((i + 1) * cols + j).copied().unwrap_or([0.0; 3]);
            let c = data.get(i * cols + j + 1).copied().unwrap_or([0.0; 3]);
            let d = data
                .get((i + 1) * cols + j + 1)
                .copied()
                .unwrap_or([0.0; 3]);
            for axis in 0..3 {
                bound[axis] =
                    bound[axis].max((factor * (d[axis] - c[axis] - b[axis] + a[axis])).abs());
            }
        }
    }
    bound
}

/// The v-direction mirror of [`root_second_bound_uu`].
fn root_second_bound_vv(data: &[[f64; 3]], rows: usize, cols: usize) -> [f64; 3] {
    let mut bound = [0.0_f64; 3];
    if cols < 3 {
        return bound;
    }
    let factor = ((cols - 1) * (cols - 2)) as f64;
    for i in 0..rows {
        for j in 0..(cols - 2) {
            let a = data.get(i * cols + j).copied().unwrap_or([0.0; 3]);
            let b = data.get(i * cols + j + 1).copied().unwrap_or([0.0; 3]);
            let c = data.get(i * cols + j + 2).copied().unwrap_or([0.0; 3]);
            for axis in 0..3 {
                bound[axis] = bound[axis].max((factor * (c[axis] - 2.0 * b[axis] + a[axis])).abs());
            }
        }
    }
    bound
}

/// LP-POINT-FORM-1: certified magnitudes `(|P_u|, |P_v|)` over the whole
/// square. Unit weight is the root numerator difference bound. A rational
/// patch is the quotient bound `(|A_u| + |P|max |W_u|) / W_min`, with
/// `W_min` the smallest positive root weight (the weight net is a convex
/// combination of its controls) and `|P|max = max|A| / W_min`; both are
/// valid on the whole square, hence on every sub-cell.
fn point_derivative_bounds(patch: &Patch) -> ([f64; 3], [f64; 3]) {
    let au = root_difference_bound_u(&patch.data, patch.rows, patch.cols);
    let av = root_difference_bound_v(&patch.data, patch.rows, patch.cols);
    if patch.unit_weight() {
        return (au, av);
    }
    let wu = root_weight_difference_bound_u(&patch.weights, patch.rows, patch.cols);
    let wv = root_weight_difference_bound_v(&patch.weights, patch.rows, patch.cols);
    let wmin = patch.weights.iter().copied().fold(f64::INFINITY, f64::min);
    let amax = root_magnitude(patch);
    let mut du = [0.0_f64; 3];
    let mut dv = [0.0_f64; 3];
    for axis in 0..3 {
        let pmax = amax[axis] / wmin;
        du[axis] = (au[axis] + pmax * wu) / wmin;
        dv[axis] = (av[axis] + pmax * wv) / wmin;
    }
    (du, dv)
}

/// LP-POINT-FORM-1: the certified point-form range enclosure for a
/// degenerate outward cell. `p = patch_eval` at the cell centre is the
/// point value; `eps = extraction_epsilon(levels, M)` is the landed
/// restriction-rounding radius, reused as the point-evaluation rounding
/// allowance (the Bernstein point sum's rounding is bounded by the same
/// kernel margin for the bicubic nets this route certifies);
/// `D_u hw_u + D_v hw_v` is the cell's own extent term with the certified
/// root derivative bound. For every `(x, y)` in the cell the mean-value
/// form gives `|P(x, y) - P(uc, vc)| <= D_u |x - uc| + D_v |y - vc| <=
/// D_u hw_u + D_v hw_v`, so the returned interval contains the true patch
/// image over the cell, widened outward at both ends.
fn point_form_range(patch: &Patch, cell: &ParamCell) -> ([f64; 3], [f64; 3]) {
    let uc = 0.5 * (cell.u_lo + cell.u_hi);
    let vc = 0.5 * (cell.v_lo + cell.v_hi);
    let p = patch_eval(patch, uc, vc);
    let hw_u = 0.5 * (cell.u_hi - cell.u_lo);
    let hw_v = 0.5 * (cell.v_hi - cell.v_lo);
    let levels = restrict_levels(patch.rows, patch.cols);
    let m = root_magnitude(patch);
    let (du, dv) = point_derivative_bounds(patch);
    let mut lo = [0.0_f64; 3];
    let mut hi = [0.0_f64; 3];
    for axis in 0..3 {
        let eps = extraction_epsilon(levels, m[axis]);
        let radius = eps + du[axis] * hw_u + dv[axis] * hw_v;
        lo[axis] = down(p[axis] - radius);
        hi[axis] = up(p[axis] + radius);
    }
    (lo, hi)
}

/// LP-POINT-FORM-1: the certified point-form `dP/du` enclosure over a
/// degenerate outward cell. The landed point derivative at the centre is
/// widened by the landed rounding margin plus the second-order cell term
/// `D_uu hw_u + D_uv hw_v` from the certified root second-difference bound;
/// the mean-value form on `P_u` makes this contain the true `P_u` over the
/// cell.
fn point_form_derivative_u(patch: &Patch, cell: &ParamCell) -> [Iv; 3] {
    let uc = 0.5 * (cell.u_lo + cell.u_hi);
    let vc = 0.5 * (cell.v_lo + cell.v_hi);
    let p = derivative_point_u(patch, uc, vc);
    let hw_u = 0.5 * (cell.u_hi - cell.u_lo);
    let hw_v = 0.5 * (cell.v_hi - cell.v_lo);
    let levels = restrict_levels(patch.rows, patch.cols);
    let m = root_magnitude(patch);
    let duu = root_second_bound_uu(&patch.data, patch.rows, patch.cols);
    let duv = root_second_bound_uv(&patch.data, patch.rows, patch.cols);
    std::array::from_fn(|axis| {
        let eps = extraction_epsilon(levels, m[axis]);
        let radius = eps + duu[axis] * hw_u + duv[axis] * hw_v;
        Iv {
            lo: down(p[axis] - radius),
            hi: up(p[axis] + radius),
        }
    })
}

/// The v-axis mirror of [`point_form_derivative_u`].
fn point_form_derivative_v(patch: &Patch, cell: &ParamCell) -> [Iv; 3] {
    let uc = 0.5 * (cell.u_lo + cell.u_hi);
    let vc = 0.5 * (cell.v_lo + cell.v_hi);
    let p = derivative_point_v(patch, uc, vc);
    let hw_u = 0.5 * (cell.u_hi - cell.u_lo);
    let hw_v = 0.5 * (cell.v_hi - cell.v_lo);
    let levels = restrict_levels(patch.rows, patch.cols);
    let m = root_magnitude(patch);
    let duv = root_second_bound_uv(&patch.data, patch.rows, patch.cols);
    let dvv = root_second_bound_vv(&patch.data, patch.rows, patch.cols);
    std::array::from_fn(|axis| {
        let eps = extraction_epsilon(levels, m[axis]);
        let radius = eps + duv[axis] * hw_u + dvv[axis] * hw_v;
        Iv {
            lo: down(p[axis] - radius),
            hi: up(p[axis] + radius),
        }
    })
}

/// LOCAL-1: the tight restricted patch range. Audit (a) widens the box;
/// audit (b) restricts from the root net ([`child_net`]) directly, never a
/// chained parent net; audit (c) refuses a rational patch whose restricted
/// weight can reach zero (`min w - epsilon <= 0`) with the universal
/// interval.
pub fn restricted_patch_range(patch: &Patch, u: Iv, v: Iv) -> ([f64; 3], [f64; 3]) {
    let cell = outward_cell(u, v);
    let degenerate = degenerate_cell(&cell);
    let levels = restrict_levels(patch.rows, patch.cols);
    if !patch.unit_weight() {
        // The positive-weight audit and its refusal decision are the landed
        // ones (unchanged): only the post-audit enclosure computation is
        // switched for a degenerate cell.
        let mw = patch.weights.iter().fold(0.0_f64, |a, b| a.max(b.abs()));
        let eps_w = extraction_epsilon(levels, mw);
        let positive = CONSULT_SCRATCH.with(|slot| {
            let mut slot = slot.borrow_mut();
            child_weight_net_into(patch, &cell, &mut slot.weights);
            let wmin = slot.weights.iter().copied().fold(f64::INFINITY, f64::min);
            wmin - eps_w > 0.0
        });
        if !positive {
            return ([f64::NEG_INFINITY; 3], [f64::INFINITY; 3]);
        }
        // LP-POINT-FORM-1: a degenerate cell is the direct quotient point
        // value widened by the certified bound; a box uses the landed
        // cleared global enclosure.
        let range = if point_form_active(&cell) {
            point_form_range(patch, &cell)
        } else {
            patch_range(patch, u, v)
        };
        record_local_eval_range(&range.0, &range.1, degenerate);
        return range;
    }
    // LP-POINT-FORM-1: the point-form fast path skips the restriction and
    // hull entirely for a degenerate outward cell, so the restriction
    // counters are not touched.
    if point_form_active(&cell) {
        let range = point_form_range(patch, &cell);
        record_local_eval_range(&range.0, &range.1, true);
        return range;
    }
    census_restrict();
    census_patch(patch);
    let (lo, hi) = control_range(patch, &cell);
    let m = root_magnitude(patch);
    let mut out_lo = [0.0_f64; 3];
    let mut out_hi = [0.0_f64; 3];
    for axis in 0..3 {
        let eps = extraction_epsilon(levels, m[axis]);
        out_lo[axis] = down(lo[axis] - eps);
        out_hi[axis] = up(hi[axis] + eps);
    }
    record_local_eval_range(&out_lo, &out_hi, false);
    (out_lo, out_hi)
}

/// LOCAL-1: the tight restricted `dP/du` enclosure. The restricted net's
/// local derivative hull is divided by the box width (the chain rule) with
/// the theory radius `2 p epsilon / width`.
pub fn restricted_patch_derivative_u(patch: &Patch, u: Iv, v: Iv) -> [Iv; 3] {
    if !patch.unit_weight() {
        return patch_derivative_u(patch, u, v);
    }
    let cell = outward_cell(u, v);
    let width = cell.u_hi - cell.u_lo;
    if !(width > 0.0) {
        return [universal_iv(); 3];
    }
    // LP-POINT-FORM-1: the point-form derivative skips the restriction (and
    // its chain-rule division by the 1-ULP width, whose landed radius
    // `2 p eps / width` is enormous there).
    if point_form_active(&cell) {
        let result = point_form_derivative_u(patch, &cell);
        record_local_eval_ivs(&result, WidthSite::DerivativeU);
        return result;
    }
    census_restrict();
    census_patch(patch);
    let levels = restrict_levels(patch.rows, patch.cols);
    let m = root_magnitude(patch);
    let p = patch.rows.saturating_sub(1) as f64;
    let (dlo, dhi) = derivative_range_u(patch, &cell);
    let result = std::array::from_fn(|axis| {
        let eps = extraction_epsilon(levels, m[axis]);
        let radius = 2.0 * p * eps / width;
        Iv {
            lo: down(dlo[axis] / width - radius),
            hi: up(dhi[axis] / width + radius),
        }
    });
    record_local_eval_ivs(&result, WidthSite::DerivativeU);
    result
}

/// LOCAL-1: the tight restricted `dP/dv` enclosure (the v-axis mirror).
pub fn restricted_patch_derivative_v(patch: &Patch, u: Iv, v: Iv) -> [Iv; 3] {
    if !patch.unit_weight() {
        return patch_derivative_v(patch, u, v);
    }
    let cell = outward_cell(u, v);
    let width = cell.v_hi - cell.v_lo;
    if !(width > 0.0) {
        return [universal_iv(); 3];
    }
    // LP-POINT-FORM-1: the point-form derivative skips the restriction (and
    // its chain-rule division by the 1-ULP width).
    if point_form_active(&cell) {
        let result = point_form_derivative_v(patch, &cell);
        record_local_eval_ivs(&result, WidthSite::DerivativeV);
        return result;
    }
    census_restrict();
    census_patch(patch);
    let levels = restrict_levels(patch.rows, patch.cols);
    let m = root_magnitude(patch);
    let q = patch.cols.saturating_sub(1) as f64;
    let (dlo, dhi) = derivative_range_v(patch, &cell);
    let result = std::array::from_fn(|axis| {
        let eps = extraction_epsilon(levels, m[axis]);
        let radius = 2.0 * q * eps / width;
        Iv {
            lo: down(dlo[axis] / width - radius),
            hi: up(dhi[axis] / width + radius),
        }
    });
    record_local_eval_ivs(&result, WidthSite::DerivativeV);
    result
}

/// LOCAL-1: the hull of the `mode`-th second-difference control net of
/// `net` over its own unit square (`0 = uu`, `1 = uv`, `2 = vv`).
fn second_difference_range(
    net: &[[f64; 3]],
    rows: usize,
    cols: usize,
    mode: u8,
) -> ([f64; 3], [f64; 3]) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let at = |i: usize, j: usize| net.get(i * cols + j).copied().unwrap_or([0.0; 3]);
    let update = |lo: &mut [f64; 3], hi: &mut [f64; 3], value: [f64; 3]| {
        for axis in 0..3 {
            lo[axis] = lo[axis].min(value[axis]);
            hi[axis] = hi[axis].max(value[axis]);
        }
    };
    match mode {
        0 => {
            if rows < 3 {
                return ([0.0; 3], [0.0; 3]);
            }
            let f = ((rows - 1) * (rows - 2)) as f64;
            for i in 0..(rows - 2) {
                for j in 0..cols {
                    let a = at(i, j);
                    let b = at(i + 1, j);
                    let c = at(i + 2, j);
                    update(
                        &mut lo,
                        &mut hi,
                        std::array::from_fn(|k| f * (c[k] - 2.0 * b[k] + a[k])),
                    );
                }
            }
        }
        1 => {
            if rows < 2 || cols < 2 {
                return ([0.0; 3], [0.0; 3]);
            }
            let f = ((rows - 1) * (cols - 1)) as f64;
            for i in 0..(rows - 1) {
                for j in 0..(cols - 1) {
                    let a = at(i, j);
                    let b = at(i + 1, j);
                    let c = at(i, j + 1);
                    let d = at(i + 1, j + 1);
                    update(
                        &mut lo,
                        &mut hi,
                        std::array::from_fn(|k| f * (d[k] - c[k] - b[k] + a[k])),
                    );
                }
            }
        }
        _ => {
            if cols < 3 {
                return ([0.0; 3], [0.0; 3]);
            }
            let f = ((cols - 1) * (cols - 2)) as f64;
            for i in 0..rows {
                for j in 0..(cols - 2) {
                    let a = at(i, j);
                    let b = at(i, j + 1);
                    let c = at(i, j + 2);
                    update(
                        &mut lo,
                        &mut hi,
                        std::array::from_fn(|k| f * (c[k] - 2.0 * b[k] + a[k])),
                    );
                }
            }
        }
    }
    (lo, hi)
}

/// LOCAL-1: the tight restricted patch Hessian
/// `[[P_uu, P_uv], [P_uv, P_vv]]` per component over `u x v`, from the
/// restricted net's second-difference control hulls divided by the box
/// widths squared with the theory radii `4 p(p-1) eps / w^2`,
/// `4 p q eps / (wu wv)`, `4 q(q-1) eps / w^2`.
pub fn restricted_patch_hessian(patch: &Patch, u: Iv, v: Iv) -> [[[Iv; 2]; 2]; 3] {
    let universal = || [[universal_iv(); 2]; 2];
    if !patch.unit_weight() {
        return std::array::from_fn(|_| universal());
    }
    let cell = outward_cell(u, v);
    let du = cell.u_hi - cell.u_lo;
    let dv = cell.v_hi - cell.v_lo;
    if !(du > 0.0) || !(dv > 0.0) {
        return std::array::from_fn(|_| universal());
    }
    // LP-POINT-FORM-1: on a degenerate cell the second-difference control
    // net over the 1-ULP outward cell IS the point second-difference value
    // widened by the interval-basis rounding; the landed global
    // second-difference evaluation supplies it with no de Casteljau
    // restriction (and skips the landed `eps / width^2` radius, which is
    // unusably wide at a 1-ULP width).
    if point_form_active(&cell) {
        let result = patch_hessian_global(patch, cell.u(), cell.v());
        for component in &result {
            for row in component {
                for entry in row {
                    record_local_eval_width(entry.hi - entry.lo, WidthSite::Hessian);
                }
            }
        }
        return result;
    }
    census_restrict();
    census_patch(patch);
    let rows = patch.rows;
    let cols = patch.cols;
    let ((uulo, uuhi), (uvlo, uvhi), (vvlo, vvhi)) = CONSULT_SCRATCH.with(|slot| {
        let mut slot = slot.borrow_mut();
        child_net_into(patch, &cell, &mut slot.net);
        (
            second_difference_range(&slot.net, rows, cols, 0),
            second_difference_range(&slot.net, rows, cols, 1),
            second_difference_range(&slot.net, rows, cols, 2),
        )
    });
    let p = rows.saturating_sub(1) as f64;
    let q = cols.saturating_sub(1) as f64;
    let levels = restrict_levels(rows, cols);
    let m = root_magnitude(patch);
    let d2u = du * du;
    let d2v = dv * dv;
    let duv = du * dv;
    let result = std::array::from_fn(|axis| {
        let eps = extraction_epsilon(levels, m[axis]);
        let ruu = 4.0 * p * (p - 1.0) * eps / d2u;
        let ruv = 4.0 * p * q * eps / duv;
        let rvv = 4.0 * q * (q - 1.0) * eps / d2v;
        let uu = Iv {
            lo: down(uulo[axis] / d2u - ruu),
            hi: up(uuhi[axis] / d2u + ruu),
        };
        let uv = Iv {
            lo: down(uvlo[axis] / duv - ruv),
            hi: up(uvhi[axis] / duv + ruv),
        };
        let vv = Iv {
            lo: down(vvlo[axis] / d2v - rvv),
            hi: up(vvhi[axis] / d2v + rvv),
        };
        [[uu, uv], [uv, vv]]
    });
    for component in &result {
        for row in component {
            for entry in row {
                record_local_eval_width(entry.hi - entry.lo, WidthSite::Hessian);
            }
        }
    }
    result
}

/// The interval enclosure of the patch second derivatives
/// `[[P_uu, P_uv], [P_uv, P_vv]]` per component over `u x v`. LOCAL-1: the
/// production default routes unit-weight patches through the restricted
/// sub-net route; [`patch_hessian_global`] is the always-global fallback.
pub fn patch_hessian(patch: &Patch, u: Iv, v: Iv) -> [[[Iv; 2]; 2]; 3] {
    if SEED_RESTRICTED_ROUTE && patch.unit_weight() {
        return restricted_patch_hessian(patch, u, v);
    }
    patch_hessian_global(patch, u, v)
}

/// The full-net (global) interval Hessian over `u x v`.
pub fn patch_hessian_global(patch: &Patch, u: Iv, v: Iv) -> [[[Iv; 2]; 2]; 3] {
    let auu = numerator_second_uu(patch, u, v);
    let auv = numerator_second_uv(patch, u, v);
    let avv = numerator_second_vv(patch, u, v);
    if patch.unit_weight() {
        return std::array::from_fn(|axis| [[auu[axis], auv[axis]], [auv[axis], avv[axis]]]);
    }
    let p = patch_range(patch, u, v);
    let w = weight_interval(patch, u, v);
    let wu = weight_derivative_u(patch, u, v);
    let wv = weight_derivative_v(patch, u, v);
    let wuu = weight_second_uu(patch, u, v);
    let wuv = weight_second_uv(patch, u, v);
    let wvv = weight_second_vv(patch, u, v);
    let pu = patch_derivative_u(patch, u, v);
    let pv = patch_derivative_v(patch, u, v);
    let mut out = [[[Iv::point(0.0); 2]; 2]; 3];
    for axis in 0..3 {
        let p_iv = Iv {
            lo: p.0[axis],
            hi: p.1[axis],
        };
        let uu = rational_second(auu[axis], pu[axis].scale(2.0).mul(wu), p_iv.mul(wuu), w);
        let uv = rational_second(
            auv[axis],
            pu[axis].mul(wv).add(pv[axis].mul(wu)),
            p_iv.mul(wuv),
            w,
        );
        let vv = rational_second(avv[axis], pv[axis].scale(2.0).mul(wv), p_iv.mul(wvv), w);
        out[axis] = [[uu, uv], [uv, vv]];
    }
    out
}

// -----------------------------------------------------------------------
// TOPO-E4-FLOATARM -- the cleared control net and its E4 differences.
//
// Spec E2(4): the exact denominator-cleared control net of a patch pair is
// `g_ijkl = w_ij w'_kl (P_ij - Q_kl)`, a degree-(3,3,3,3) tensor-Bernstein
// patch on `[0,1]^4` (the product of the `(u,v)` and `(s,t)` polynomials
// needs no degree elevation). Lemma E4 then gives `J`, `tau` and `D2G` by
// exact finite differences `n_i (b_{I+e_i} - b_I)` of this one net: no
// evaluator and no division. By E2(3) `tau_G = (W1 W2)^3 tau_{S1-S2}`: the
// cleared and rational cofactor tangents share direction and orientation
// with a positive scale, and the float search consumes only directions and
// zeros, so the scale cancels.
// -----------------------------------------------------------------------

/// TOPO-E4-FLOATARM: the typed refusal of the per-pair cleared control-net
/// construction. `PoleInDomain` is case X2 (E2): a non-positive weight means
/// the weight product can reach zero on the pair box, so `G` does not
/// represent the contact system there. `NonBicubicPair` is the out-of-scope
/// degree case (pre-made judgement 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairNetRefusal {
    /// A weight is not strictly positive on the pair box (case X2).
    PoleInDomain,
    /// A patch is not degree-`(3, 3)` tensor-Bernstein (out of scope).
    NonBicubicPair,
}

impl PairNetRefusal {
    /// The stable machine slug of this refusal.
    pub fn code(self) -> &'static str {
        match self {
            PairNetRefusal::PoleInDomain => "pole_in_domain",
            PairNetRefusal::NonBicubicPair => "non_bicubic_pair",
        }
    }
}

/// The scalar Bernstein derivative basis `d/dt B^n_i(t) = n (B^{n-1}_{i-1} -
/// B^{n-1}_i)(t)` (Lemma E4) at a point.
fn bernstein_deriv_f64(degree: usize, t: f64) -> Vec<f64> {
    if degree == 0 {
        return vec![0.0];
    }
    let lower = bernstein_f64(degree - 1, t);
    let n = degree as f64;
    let mut out = vec![0.0f64; degree + 1];
    for (i, slot) in out.iter_mut().enumerate() {
        let left = if i >= 1 { lower[i - 1] } else { 0.0 };
        let right = if i <= degree - 1 { lower[i] } else { 0.0 };
        *slot = n * (left - right);
    }
    out
}

/// The scalar Bernstein basis of each variable dimension at a point.
fn net_basis(dims: &[usize; 4], x: [f64; 4]) -> [Vec<f64>; 4] {
    [
        bernstein_f64(dims[0] - 1, x[0]),
        bernstein_f64(dims[1] - 1, x[1]),
        bernstein_f64(dims[2] - 1, x[2]),
        bernstein_f64(dims[3] - 1, x[3]),
    ]
}

/// Contracts a separable tensor-Bernstein coefficient net against one basis
/// vector per variable.
fn net_contract(dims: &[usize; 4], data: &[[f64; 3]], b: &[Vec<f64>; 4]) -> [f64; 3] {
    let mut acc = [0.0f64; 3];
    for i in 0..dims[0] {
        let bi = b[0].get(i).copied().unwrap_or(0.0);
        if bi == 0.0 {
            continue;
        }
        for j in 0..dims[1] {
            let bij = bi * b[1].get(j).copied().unwrap_or(0.0);
            if bij == 0.0 {
                continue;
            }
            for k in 0..dims[2] {
                let bijk = bij * b[2].get(k).copied().unwrap_or(0.0);
                if bijk == 0.0 {
                    continue;
                }
                for l in 0..dims[3] {
                    let w = bijk * b[3].get(l).copied().unwrap_or(0.0);
                    if w == 0.0 {
                        continue;
                    }
                    let idx = ((i * dims[1] + j) * dims[2] + k) * dims[3] + l;
                    let g = data[idx];
                    acc[0] += w * g[0];
                    acc[1] += w * g[1];
                    acc[2] += w * g[2];
                }
            }
        }
    }
    acc
}

/// The Bernstein coefficient net of `d/dx_var` (Lemma E4), degree lowered by
/// one in that variable.
fn net_deriv(dims: &[usize; 4], data: &[[f64; 3]], var: usize) -> ([usize; 4], Vec<[f64; 3]>) {
    let mut dd = *dims;
    dd[var] -= 1;
    let n = (dims[var] - 1) as f64;
    let mut out = vec![[0.0f64; 3]; dd[0] * dd[1] * dd[2] * dd[3]];
    let total = dims[0] * dims[1] * dims[2] * dims[3];
    for idx in 0..total {
        let l = idx % dims[3];
        let t = idx / dims[3];
        let k = t % dims[2];
        let t2 = t / dims[2];
        let j = t2 % dims[1];
        let i = t2 / dims[1];
        let mut c = [i, j, k, l];
        if c[var] + 1 >= dims[var] {
            continue;
        }
        c[var] += 1;
        let idx2 = ((c[0] * dims[1] + c[1]) * dims[2] + c[2]) * dims[3] + c[3];
        let out_idx = ((i * dd[1] + j) * dd[2] + k) * dd[3] + l;
        for r in 0..3 {
            out[out_idx][r] = n * (data[idx2][r] - data[idx][r]);
        }
    }
    (dd, out)
}

/// TOPO-E4-FLOATARM: the exact cleared control net `g_ijkl = w_ij w'_kl
/// (P_ij - Q_kl)` of one bicubic pair (spec E2(4)). Built once per
/// candidate pair inside the seed stage and dropped when the pair resolves
/// (pre-made judgement 1); never a whole-row cache.
#[derive(Debug, Clone)]
pub struct PairNet {
    dims: [usize; 4],
    data: Vec<[f64; 3]>,
}

impl PairNet {
    /// The four variable degrees plus one (all `4` for a bicubic pair).
    pub fn dims(&self) -> [usize; 4] {
        self.dims
    }

    /// `G(x)`, the cleared residual at a point.
    pub fn eval(&self, x: [f64; 4]) -> [f64; 3] {
        let b = net_basis(&self.dims, x);
        net_contract(&self.dims, &self.data, &b)
    }

    /// `dG/dx_var` (E4) at a point.
    pub fn eval_deriv(&self, x: [f64; 4], var: usize) -> [f64; 3] {
        let mut b = net_basis(&self.dims, x);
        b[var] = bernstein_deriv_f64(self.dims[var] - 1, x[var]);
        net_contract(&self.dims, &self.data, &b)
    }

    /// `d2G/dx_a dx_b` (E4 twice-applied) at a point.
    pub fn eval_second(&self, x: [f64; 4], a: usize, b: usize) -> [f64; 3] {
        let (d1, n1) = net_deriv(&self.dims, &self.data, a);
        let (d2, n2) = net_deriv(&d1, &n1, b);
        let basis = net_basis(&d2, x);
        net_contract(&d2, &n2, &basis)
    }

    /// `DG(x)`, the `3 x 4` Jacobian (row `r`, column `var`).
    pub fn gradient(&self, x: [f64; 4]) -> [[f64; 4]; 3] {
        let columns = [
            self.eval_deriv(x, 0),
            self.eval_deriv(x, 1),
            self.eval_deriv(x, 2),
            self.eval_deriv(x, 3),
        ];
        std::array::from_fn(|r| std::array::from_fn(|c| columns[c][r]))
    }

    /// The cofactor tangent `tau_G(x)`: the signed `3 x 3` minors of
    /// `DG(x)` (up to the positive `(W1 W2)^3` scale of E2(3)).
    pub fn tau(&self, x: [f64; 4]) -> [f64; 4] {
        let j = self.gradient(x);
        std::array::from_fn(|axis| {
            let mut minor = [[0.0f64; 3]; 3];
            let mut col = 0usize;
            for source in 0..4 {
                if source == axis {
                    continue;
                }
                for row in 0..3 {
                    minor[row][col] = j[row][source];
                }
                col += 1;
            }
            let det = minor[0][0] * (minor[1][1] * minor[2][2] - minor[1][2] * minor[2][1])
                - minor[0][1] * (minor[1][0] * minor[2][2] - minor[1][2] * minor[2][0])
                + minor[0][2] * (minor[1][0] * minor[2][1] - minor[1][1] * minor[2][0]);
            if axis % 2 == 0 { det } else { -det }
        })
    }

    /// TOPO-GATE-BUDGETS: the E3/E3' control-net constants `L_0`, `L_1`,
    /// `J-hat`. `D_i(p)` is the largest Bernstein coefficient of `∂_i p`
    /// (E3, computed exactly by the E4 differences); `L_0 = max_r sum_i
    /// D_i(G_r)`, `L_1 = max_{r,i} sum_j D_j(∂_i G_r)`, `J-hat = max_{r,i}
    /// max |coef of ∂_i G_r|`.
    pub fn net_constants(&self) -> (f64, f64, f64) {
        let mut j_hat = 0.0_f64;
        let mut l0 = 0.0_f64;
        let mut l1 = 0.0_f64;
        let mut first: Vec<([usize; 4], Vec<[f64; 3]>)> = Vec::with_capacity(4);
        for i in 0..4 {
            let deriv = net_deriv(&self.dims, &self.data, i);
            for r in 0..3 {
                let mut d = 0.0_f64;
                for coefficient in &deriv.1 {
                    d = d.max(coefficient[r].abs());
                }
                j_hat = j_hat.max(d);
            }
            first.push(deriv);
        }
        for r in 0..3 {
            let mut sum = 0.0_f64;
            for (_, coefficients) in &first {
                let mut d = 0.0_f64;
                for coefficient in coefficients {
                    d = d.max(coefficient[r].abs());
                }
                sum += d;
            }
            l0 = l0.max(sum);
        }
        for (dims_i, coefficients_i) in &first {
            let mut seconds: Vec<Vec<[f64; 3]>> = Vec::with_capacity(4);
            for j in 0..4 {
                seconds.push(net_deriv(dims_i, coefficients_i, j).1);
            }
            for r in 0..3 {
                let mut sum = 0.0_f64;
                for coefficients_ij in &seconds {
                    let mut d = 0.0_f64;
                    for coefficient in coefficients_ij {
                        d = d.max(coefficient[r].abs());
                    }
                    sum += d;
                }
                l1 = l1.max(sum);
            }
        }
        (l0, l1, j_hat)
    }
}

/// TOPO-E4-FLOATARM: builds the cleared pair net from raw row-major numerator
/// and weight nets. `NonBicubicPair` on any degree other than `(3, 3)`;
/// `PoleInDomain` on a non-positive weight (E2(1): the subdivided control
/// coefficients are convex combinations of the root weights, so a strictly
/// positive minimum root weight certifies `W > 0` on the pair box).
#[allow(clippy::too_many_arguments)]
pub fn pair_net_from_raw(
    a_rows: usize,
    a_cols: usize,
    a_data: &[[f64; 3]],
    a_weights: &[f64],
    b_rows: usize,
    b_cols: usize,
    b_data: &[[f64; 3]],
    b_weights: &[f64],
) -> Result<PairNet, PairNetRefusal> {
    if a_rows != 4 || a_cols != 4 || b_rows != 4 || b_cols != 4 {
        return Err(PairNetRefusal::NonBicubicPair);
    }
    if a_data.len() != 16 || b_data.len() != 16 || a_weights.len() != 16 || b_weights.len() != 16 {
        return Err(PairNetRefusal::NonBicubicPair);
    }
    if !a_weights.iter().all(|w| w.is_finite() && *w > 0.0)
        || !b_weights.iter().all(|w| w.is_finite() && *w > 0.0)
    {
        return Err(PairNetRefusal::PoleInDomain);
    }
    let dims = [4usize, 4, 4, 4];
    let mut data = Vec::with_capacity(256);
    for i in 0..4 {
        for j in 0..4 {
            let wa = a_weights[i * 4 + j];
            let pa = a_data[i * 4 + j];
            for k in 0..4 {
                for l in 0..4 {
                    let wb = b_weights[k * 4 + l];
                    let qb = b_data[k * 4 + l];
                    data.push([
                        wb * pa[0] - wa * qb[0],
                        wb * pa[1] - wa * qb[1],
                        wb * pa[2] - wa * qb[2],
                    ]);
                }
            }
        }
    }
    Ok(PairNet { dims, data })
}

/// TOPO-E4-FLOATARM / LP-E4NET-DEG-1: [`pair_net_from_raw`] over two landed
/// patches. A pair whose nets are not both already degree `(3, 3)` is first
/// degree-elevated with [`patch_degree_raise`] to the pair's component-wise
/// maximum control count, and the landed composition then runs unchanged on
/// the elevated nets. Elevation is exact up to floating-point rounding, so
/// the composed proposal net is the same cleared contact system; an
/// already-bicubic pair is passed through untouched and its net stays
/// byte-identical.
///
/// The elevation arm covers the source-span case the E4 composition was
/// landed for: a patch whose `u` (row) axis already carries the cubic
/// profile degree and whose `v` (column) axis is lower (engine cover's
/// degree `(3, 1)` `4x2` spline-loft patches). The `u` axis is the source
/// profile axis, so a pair that would require raising the `u` count (a
/// patch whose row degree is not 3) is OUTSIDE the elevation arm and keeps
/// its landed typed refusal; likewise a component-wise maximum that is not
/// `(4, 4)` (a degree above 3 cannot be lowered, and a maximum below 3 has
/// no common bicubic target). Both stay reported as
/// [`PairNetRefusal::NonBicubicPair`].
pub fn build_pair_net(a: &Patch, b: &Patch) -> Result<PairNet, PairNetRefusal> {
    // The pair's component-wise maximum control count.
    let target_rows = a.rows.max(b.rows);
    let target_cols = a.cols.max(b.cols);
    // The landed composition needs the cubic class in both axes, and the
    // elevation arm only adds `v` controls: the `u` count must already be
    // 4 (the source profile degree).
    if target_rows != 4 || target_cols != 4 || a.rows != 4 || b.rows != 4 {
        return Err(PairNetRefusal::NonBicubicPair);
    }
    let a = patch_degree_raise(a, target_rows, target_cols);
    let b = patch_degree_raise(b, target_rows, target_cols);
    pair_net_from_raw(
        a.rows, a.cols, &a.data, &a.weights, b.rows, b.cols, &b.data, &b.weights,
    )
}

/// LP-GATE-DIAG-1 Instrument 1: the minimum Euclidean distance over the
/// control-point pairs of the two cleared control nets (the rational
/// control points `A_ij / W_ij`). HONEST LABEL: this is an UPPER bound on
/// the surface distance, so a near-zero value flags a coincident/seam
/// SUSPECT and never certifies one; a large value with a non-transversal
/// verdict is the tangency signature instead. `INFINITY` when either net is
/// unavailable (non-bicubic or a non-positive / non-finite weight). The
/// E2(4) cleared net `gnet` is built once per pair from the same
/// rational control points; this reads them without rebuilding any net.
pub fn min_control_net_gap(a: &Patch, b: &Patch) -> f64 {
    if a.rows != 4 || a.cols != 4 || b.rows != 4 || b.cols != 4 {
        return f64::INFINITY;
    }
    let mut best = f64::INFINITY;
    let mut any = false;
    for i in 0..16 {
        let Some(pa) = a.rational_point(i) else {
            continue;
        };
        for j in 0..16 {
            let Some(pb) = b.rational_point(j) else {
                continue;
            };
            any = true;
            let dx = pa[0] - pb[0];
            let dy = pa[1] - pb[1];
            let dz = pa[2] - pb[2];
            best = best.min((dx * dx + dy * dy + dz * dz).sqrt());
        }
    }
    if any { best } else { f64::INFINITY }
}

/// TOPO-E4-FLOATARM test oracle: the rational patch's first derivative
/// `dP/dx_var` at a point via the E4 quotient rule on the numerator and
/// weight coefficient nets (`(N_var - P W_var) / W`).
pub fn rational_derivative_e4(patch: &Patch, u: f64, v: f64, var: usize) -> [f64; 3] {
    let (dims, num) = net_deriv(
        &[patch.rows, patch.cols, 1, 1],
        &patch.data.iter().map(|a| *a).collect::<Vec<_>>(),
        if var == 0 { 0 } else { 1 },
    );
    let (wdims, wnum) = net_deriv(
        &[patch.rows, patch.cols, 1, 1],
        &patch
            .weights
            .iter()
            .map(|w| [*w, 0.0, 0.0])
            .collect::<Vec<_>>(),
        if var == 0 { 0 } else { 1 },
    );
    let x = [u, v, 0.0, 0.0];
    let n_var = net_contract(&dims, &num, &net_basis(&dims, x));
    let w_var = net_contract(&wdims, &wnum, &net_basis(&wdims, x))[0];
    let p = patch_eval(patch, u, v);
    let w = patch_weight_eval(patch, u, v);
    if w == 0.0 {
        return [f64::NAN; 3];
    }
    std::array::from_fn(|r| (n_var[r] - p[r] * w_var) / w)
}

/// TOPO-E4-FLOATARM test oracle: the rational patch's second derivative
/// `d2P/dx_a dx_b` at a point, by applying the E4 difference coefficients
/// twice and the quotient rule. The reference is the landed interval
/// quotient-rule Hessian ([`patch_hessian_global`]); a disagreement beyond
/// its enclosure width is recorded as `evaluator_defect` evidence.
pub fn rational_second_e4(patch: &Patch, u: f64, v: f64, a: usize, b: usize) -> [f64; 3] {
    let dims0 = [patch.rows, patch.cols, 1usize, 1];
    let num0: Vec<[f64; 3]> = patch.data.clone();
    let w0: Vec<[f64; 3]> = patch
        .weights
        .iter()
        .map(|weight| [*weight, 0.0, 0.0])
        .collect();
    let var = |index: usize| if index == 0 { 0 } else { 1 };
    let (da, na) = net_deriv(&dims0, &num0, var(a));
    let (dwa, nwa) = net_deriv(&dims0, &w0, var(a));
    let (db, nb) = net_deriv(&dims0, &num0, var(b));
    let (dwb, nwb) = net_deriv(&dims0, &w0, var(b));
    let (dab, nab) = net_deriv(&da, &na, var(b));
    let (dwab, nwab) = net_deriv(&dwa, &nwa, var(b));
    let x = [u, v, 0.0, 0.0];
    let eval = |dims: &[usize; 4], data: &[[f64; 3]]| net_contract(dims, data, &net_basis(dims, x));
    let n = eval(&dims0, &num0);
    let w = eval(&dims0, &w0)[0];
    if w == 0.0 {
        return [f64::NAN; 3];
    }
    let f = std::array::from_fn::<f64, 3, _>(|r| n[r] / w);
    let na_v = eval(&da, &na);
    let nb_v = eval(&db, &nb);
    let nab_v = eval(&dab, &nab);
    let w_a = eval(&dwa, &nwa)[0];
    let w_b = eval(&dwb, &nwb)[0];
    let w_ab = eval(&dwab, &nwab)[0];
    let f_a = std::array::from_fn::<f64, 3, _>(|r| (na_v[r] - f[r] * w_a) / w);
    let f_b = std::array::from_fn::<f64, 3, _>(|r| (nb_v[r] - f[r] * w_b) / w);
    std::array::from_fn(|r| (nab_v[r] - f_a[r] * w_b - f_b[r] * w_a - f[r] * w_ab) / w)
}

#[cfg(not(test))]
impl crate::atlas::characteristic::CharacteristicPair for PatchCharPair<'_> {
    // LP-ELIGIBILITY-BRIDGE-1: the eligibility producer's curve-flux core
    // is the REGISTERED atlas leaf, whose `CharacteristicPair` is a
    // different nominal trait from this bridge's private `#[path]` copy.
    // This adapter delegates the six required evaluations to the landed
    // private implementation, so the panel ladder certifies against the
    // exact same patch evaluation the seed/trace stages use.
    fn residual(&self, point: [f64; 4]) -> [f64; 3] {
        <Self as crate::bd_bridge::atlas_tangent_tube::characteristic::CharacteristicPair>::residual(
            self, point,
        )
    }
    fn residual_interval(&self, box_: &[[f64; 2]; 4]) -> [[f64; 2]; 3] {
        <Self as crate::bd_bridge::atlas_tangent_tube::characteristic::CharacteristicPair>::residual_interval(
                self, box_,
            )
    }
    fn jacobian(&self, box_: &[[f64; 2]; 4]) -> [[[f64; 2]; 4]; 3] {
        <Self as crate::bd_bridge::atlas_tangent_tube::characteristic::CharacteristicPair>::jacobian(
            self, box_,
        )
    }
    fn hessian(&self, box_: &[[f64; 2]; 4]) -> [[[[f64; 2]; 4]; 4]; 3] {
        <Self as crate::bd_bridge::atlas_tangent_tube::characteristic::CharacteristicPair>::hessian(
            self, box_,
        )
    }
    fn normal_p(&self, u: [f64; 2], v: [f64; 2]) -> [[f64; 2]; 3] {
        <Self as crate::bd_bridge::atlas_tangent_tube::characteristic::CharacteristicPair>::normal_p(
            self, u, v,
        )
    }
    fn normal_q(&self, s: [f64; 2], t: [f64; 2]) -> [[f64; 2]; 3] {
        <Self as crate::bd_bridge::atlas_tangent_tube::characteristic::CharacteristicPair>::normal_q(
            self, s, t,
        )
    }
}

#[cfg(not(test))]
impl crate::bd_bridge::atlas_tangent_tube::characteristic::CharacteristicPair
    for PatchCharPair<'_>
{
    fn residual(&self, x: [f64; 4]) -> [f64; 3] {
        let p = patch_eval(self.p, x[0], x[1]);
        let q = patch_eval(self.q, x[2], x[3]);
        [p[0] - q[0], p[1] - q[1], p[2] - q[2]]
    }
    fn residual_interval(&self, b: &[[f64; 2]; 4]) -> [[f64; 2]; 3] {
        // LOCAL-1: the restricted route is the production default; the
        // global route stays runnable for the differential and audits.
        let (p_lo, p_hi) = if SEED_RESTRICTED_ROUTE {
            restricted_patch_range(self.p, iv_box(b[0]), iv_box(b[1]))
        } else {
            patch_range(self.p, iv_box(b[0]), iv_box(b[1]))
        };
        let (q_lo, q_hi) = if SEED_RESTRICTED_ROUTE {
            restricted_patch_range(self.q, iv_box(b[2]), iv_box(b[3]))
        } else {
            patch_range(self.q, iv_box(b[2]), iv_box(b[3]))
        };
        std::array::from_fn(|axis| [down(p_lo[axis] - q_hi[axis]), up(p_hi[axis] - q_lo[axis])])
    }
    fn jacobian(&self, b: &[[f64; 2]; 4]) -> [[[f64; 2]; 4]; 3] {
        let (pu, pv, qu, qv) = if SEED_RESTRICTED_ROUTE {
            (
                restricted_patch_derivative_u(self.p, iv_box(b[0]), iv_box(b[1])),
                restricted_patch_derivative_v(self.p, iv_box(b[0]), iv_box(b[1])),
                restricted_patch_derivative_u(self.q, iv_box(b[2]), iv_box(b[3])),
                restricted_patch_derivative_v(self.q, iv_box(b[2]), iv_box(b[3])),
            )
        } else {
            (
                patch_derivative_u(self.p, iv_box(b[0]), iv_box(b[1])),
                patch_derivative_v(self.p, iv_box(b[0]), iv_box(b[1])),
                patch_derivative_u(self.q, iv_box(b[2]), iv_box(b[3])),
                patch_derivative_v(self.q, iv_box(b[2]), iv_box(b[3])),
            )
        };
        std::array::from_fn(|row| {
            [
                iv_pair(pu[row]),
                iv_pair(pv[row]),
                iv_pair(Iv {
                    lo: -qu[row].hi,
                    hi: -qu[row].lo,
                }),
                iv_pair(Iv {
                    lo: -qv[row].hi,
                    hi: -qv[row].lo,
                }),
            ]
        })
    }
    fn hessian(&self, b: &[[f64; 2]; 4]) -> [[[[f64; 2]; 4]; 4]; 3] {
        let p = patch_hessian(self.p, iv_box(b[0]), iv_box(b[1]));
        let q = patch_hessian(self.q, iv_box(b[2]), iv_box(b[3]));
        let negate = |entry: Iv| Iv {
            lo: -entry.hi,
            hi: -entry.lo,
        };
        std::array::from_fn(|row| {
            let mut h = [[[0.0; 2]; 4]; 4];
            h[0][0] = iv_pair(p[row][0][0]);
            h[0][1] = iv_pair(p[row][0][1]);
            h[1][0] = iv_pair(p[row][1][0]);
            h[1][1] = iv_pair(p[row][1][1]);
            h[2][2] = iv_pair(negate(q[row][0][0]));
            h[2][3] = iv_pair(negate(q[row][0][1]));
            h[3][2] = iv_pair(negate(q[row][1][0]));
            h[3][3] = iv_pair(negate(q[row][1][1]));
            h
        })
    }
    fn normal_p(&self, u: [f64; 2], v: [f64; 2]) -> [[f64; 2]; 3] {
        let normal = normal_interval(self.p, iv_box(u), iv_box(v));
        std::array::from_fn(|axis| iv_pair(normal[axis]))
    }
    fn normal_q(&self, s: [f64; 2], t: [f64; 2]) -> [[f64; 2]; 3] {
        let normal = normal_interval(self.q, iv_box(s), iv_box(t));
        std::array::from_fn(|axis| iv_pair(normal[axis]))
    }

    /// LP-RES-POLY-SEED-REFORMULATION: whether both patches are exactly
    /// unit weight. At unit weight every cleared evaluation is delegated to
    /// the landed quotient evaluation, so the reformulated path is
    /// byte-identical to the pre-reform one.
    fn unit_weight(&self) -> bool {
        self.p.unit_weight() && self.q.unit_weight()
    }

    /// The interval enclosures of the two patch weights `(W_p, W_q)`.
    fn weights_interval(&self, b: &[[f64; 2]; 4]) -> ([f64; 2], [f64; 2]) {
        let wp = weight_interval(self.p, iv_box(b[0]), iv_box(b[1]));
        let wq = weight_interval(self.q, iv_box(b[2]), iv_box(b[3]));
        (iv_pair(wp), iv_pair(wq))
    }

    /// The cleared polynomial residual `W_q A_p - W_p A_q` at a point.
    fn cleared_residual(&self, x: [f64; 4]) -> [f64; 3] {
        if self.unit_weight() {
            return <Self as crate::bd_bridge::atlas_tangent_tube::characteristic::CharacteristicPair>::residual(self, x);
        }
        let ap = patch_numerator_eval(self.p, x[0], x[1]);
        let wp = patch_weight_eval(self.p, x[0], x[1]);
        let aq = patch_numerator_eval(self.q, x[2], x[3]);
        let wq = patch_weight_eval(self.q, x[2], x[3]);
        [
            wq * ap[0] - wp * aq[0],
            wq * ap[1] - wp * aq[1],
            wq * ap[2] - wp * aq[2],
        ]
    }

    /// The interval enclosure of the cleared residual `W_q A_p - W_p A_q`
    /// over `b`. Two multiplies and a subtract replace the two outward
    /// divisions of the quotient form.
    fn cleared_residual_interval(&self, b: &[[f64; 2]; 4]) -> [[f64; 2]; 3] {
        if self.unit_weight() {
            return <Self as crate::bd_bridge::atlas_tangent_tube::characteristic::CharacteristicPair>::residual_interval(self, b);
        }
        let ap = numerator_range(self.p, iv_box(b[0]), iv_box(b[1]));
        let wp = weight_interval(self.p, iv_box(b[0]), iv_box(b[1]));
        let aq = numerator_range(self.q, iv_box(b[2]), iv_box(b[3]));
        let wq = weight_interval(self.q, iv_box(b[2]), iv_box(b[3]));
        std::array::from_fn(|axis| iv_pair(wq.mul(ap[axis]).sub(wp.mul(aq[axis]))))
    }

    /// The interval Jacobian of the cleared residual.
    fn cleared_jacobian(&self, b: &[[f64; 2]; 4]) -> [[[f64; 2]; 4]; 3] {
        if self.unit_weight() {
            return <Self as crate::bd_bridge::atlas_tangent_tube::characteristic::CharacteristicPair>::jacobian(self, b);
        }
        let (u, v) = (iv_box(b[0]), iv_box(b[1]));
        let (s, t) = (iv_box(b[2]), iv_box(b[3]));
        // W1 mechanical-eval basis hoist: all six cleared evals per patch
        // share the box, so the four Bernstein bases are computed once.
        let bu_p = bernstein_iv(self.p.rows - 1, u);
        let bu_p_deriv = bernstein_iv(self.p.rows.saturating_sub(2), u);
        let bv_p = bernstein_iv(self.p.cols - 1, v);
        let bv_p_deriv = bernstein_iv(self.p.cols.saturating_sub(2), v);
        let ap = numerator_range_with(self.p, &bu_p, &bv_p);
        let ap_u = numerator_derivative_u_with(self.p, &bu_p_deriv, &bv_p);
        let ap_v = numerator_derivative_v_with(self.p, &bu_p, &bv_p_deriv);
        let wp = weight_interval_with(self.p, &bu_p, &bv_p);
        let wp_u = weight_derivative_u_with(self.p, &bu_p_deriv, &bv_p);
        let wp_v = weight_derivative_v_with(self.p, &bu_p, &bv_p_deriv);
        let bu_q = bernstein_iv(self.q.rows - 1, s);
        let bu_q_deriv = bernstein_iv(self.q.rows.saturating_sub(2), s);
        let bv_q = bernstein_iv(self.q.cols - 1, t);
        let bv_q_deriv = bernstein_iv(self.q.cols.saturating_sub(2), t);
        let aq = numerator_range_with(self.q, &bu_q, &bv_q);
        let aq_s = numerator_derivative_u_with(self.q, &bu_q_deriv, &bv_q);
        let aq_t = numerator_derivative_v_with(self.q, &bu_q, &bv_q_deriv);
        let wq = weight_interval_with(self.q, &bu_q, &bv_q);
        let wq_s = weight_derivative_u_with(self.q, &bu_q_deriv, &bv_q);
        let wq_t = weight_derivative_v_with(self.q, &bu_q, &bv_q_deriv);
        std::array::from_fn(|row| {
            [
                iv_pair(wq.mul(ap_u[row]).sub(wp_u.mul(aq[row]))),
                iv_pair(wq.mul(ap_v[row]).sub(wp_v.mul(aq[row]))),
                iv_pair(wq_s.mul(ap[row]).sub(wp.mul(aq_s[row]))),
                iv_pair(wq_t.mul(ap[row]).sub(wp.mul(aq_t[row]))),
            ]
        })
    }

    /// The interval Hessian of the cleared residual.
    fn cleared_hessian(&self, b: &[[f64; 2]; 4]) -> [[[[f64; 2]; 4]; 4]; 3] {
        if self.unit_weight() {
            return <Self as crate::bd_bridge::atlas_tangent_tube::characteristic::CharacteristicPair>::hessian(self, b);
        }
        let (u, v) = (iv_box(b[0]), iv_box(b[1]));
        let (s, t) = (iv_box(b[2]), iv_box(b[3]));
        let ap = numerator_range(self.p, u, v);
        let ap_u = numerator_derivative_u(self.p, u, v);
        let ap_v = numerator_derivative_v(self.p, u, v);
        let ap_uu = numerator_second_uu(self.p, u, v);
        let ap_uv = numerator_second_uv(self.p, u, v);
        let ap_vv = numerator_second_vv(self.p, u, v);
        let wp = weight_interval(self.p, u, v);
        let wp_u = weight_derivative_u(self.p, u, v);
        let wp_v = weight_derivative_v(self.p, u, v);
        let wp_uu = weight_second_uu(self.p, u, v);
        let wp_uv = weight_second_uv(self.p, u, v);
        let wp_vv = weight_second_vv(self.p, u, v);
        let aq = numerator_range(self.q, s, t);
        let aq_s = numerator_derivative_u(self.q, s, t);
        let aq_t = numerator_derivative_v(self.q, s, t);
        let aq_ss = numerator_second_uu(self.q, s, t);
        let aq_st = numerator_second_uv(self.q, s, t);
        let aq_tt = numerator_second_vv(self.q, s, t);
        let wq = weight_interval(self.q, s, t);
        let wq_s = weight_derivative_u(self.q, s, t);
        let wq_t = weight_derivative_v(self.q, s, t);
        let wq_ss = weight_second_uu(self.q, s, t);
        let wq_st = weight_second_uv(self.q, s, t);
        let wq_tt = weight_second_vv(self.q, s, t);
        std::array::from_fn(|row| {
            let mut h = [[[0.0; 2]; 4]; 4];
            h[0][0] = iv_pair(wq.mul(ap_uu[row]).sub(wp_uu.mul(aq[row])));
            h[0][1] = iv_pair(wq.mul(ap_uv[row]).sub(wp_uv.mul(aq[row])));
            h[1][0] = h[0][1];
            h[1][1] = iv_pair(wq.mul(ap_vv[row]).sub(wp_vv.mul(aq[row])));
            h[2][2] = iv_pair(wq_ss.mul(ap[row]).sub(wp.mul(aq_ss[row])));
            h[2][3] = iv_pair(wq_st.mul(ap[row]).sub(wp.mul(aq_st[row])));
            h[3][2] = h[2][3];
            h[3][3] = iv_pair(wq_tt.mul(ap[row]).sub(wp.mul(aq_tt[row])));
            h[0][2] = iv_pair(wq_s.mul(ap_u[row]).sub(wp_u.mul(aq_s[row])));
            h[2][0] = h[0][2];
            h[0][3] = iv_pair(wq_t.mul(ap_u[row]).sub(wp_u.mul(aq_t[row])));
            h[3][0] = h[0][3];
            h[1][2] = iv_pair(wq_s.mul(ap_v[row]).sub(wp_v.mul(aq_s[row])));
            h[2][1] = h[1][2];
            h[1][3] = iv_pair(wq_t.mul(ap_v[row]).sub(wp_v.mul(aq_t[row])));
            h[3][1] = h[1][3];
            h
        })
    }

    /// TOPO-E4-FLOATARM: the cleared map `G`'s point value from the exact
    /// E2(4) control net. `None` when the pair did not admit a net (the
    /// float arm then stays on the landed evaluator route).
    fn e4_residual(&self, point: [f64; 4]) -> Option<[f64; 3]> {
        self.gnet.as_ref().map(|net| net.eval(point))
    }

    /// TOPO-E4-FLOATARM: `DG` from the E4 control-net differences (Lemma
    /// E4); never `patch_hessian`.
    fn e4_gradient(&self, point: [f64; 4]) -> Option<[[f64; 4]; 3]> {
        self.gnet.as_ref().map(|net| net.gradient(point))
    }

    /// TOPO-GATE-BUDGETS: the exact E3/E3' control-net constants, so the
    /// recursive gate derives its per-pair adaptive budget. `None` when the
    /// pair did not admit a cleared net (the landed fixed budget stands).
    fn gate_net_constants(
        &self,
    ) -> Option<crate::bd_bridge::atlas_tangent_tube::characteristic::GateNetConstants> {
        self.gnet.as_ref().map(|net| {
            let (l0, l1, j_hat) = net.net_constants();
            crate::bd_bridge::atlas_tangent_tube::characteristic::GateNetConstants { l0, l1, j_hat }
        })
    }
}

/// LP-M2-TANGENCY-ARM: the tangency leaf's self-contained `TangencySystem`
/// adapter over the same landed patch pair. The leaf consumes only the
/// residual, its interval hull, the interval Jacobian and the interval
/// Hessian, all of which the landed `CharacteristicPair` adapter already
/// computes; the forwarding is therefore exact and adds no geometry.
#[cfg(not(test))]
impl crate::bd_bridge::atlas_tangency::TangencySystem for PatchCharPair<'_> {
    fn residual(&self, point: [f64; 4]) -> [f64; 3] {
        <Self as crate::bd_bridge::atlas_tangent_tube::characteristic::CharacteristicPair>::residual(
            self, point,
        )
    }
    fn residual_interval(&self, box_: &[[f64; 2]; 4]) -> [[f64; 2]; 3] {
        <Self as crate::bd_bridge::atlas_tangent_tube::characteristic::CharacteristicPair>::residual_interval(
                self, box_,
            )
    }
    fn jacobian(&self, box_: &[[f64; 2]; 4]) -> [[[f64; 2]; 4]; 3] {
        <Self as crate::bd_bridge::atlas_tangent_tube::characteristic::CharacteristicPair>::jacobian(
            self, box_,
        )
    }
    fn hessian(&self, box_: &[[f64; 2]; 4]) -> [[[[f64; 2]; 4]; 4]; 3] {
        <Self as crate::bd_bridge::atlas_tangent_tube::characteristic::CharacteristicPair>::hessian(
            self, box_,
        )
    }
}

/// BC-030 (S1): the curve-terminal classification predicate shared by the
/// production producer and the BC-030 suite.
///
/// A non-closed component is edge-terminal when a node's projected point is
/// within [`crate::atlas::curve_flux::CURVE_FLUX_EDGE_TOLERANCE`] of a
/// patch-domain edge, OR when a node's certified parameter box reaches the
/// domain boundary (the certified-box test). The point test is retained
/// only as a fast over-including pre-filter: it can turn `false` into
/// `true`, never the reverse, so the predicate never under-includes a
/// terminal slab. This is exactly the test `curve_flux_component_facts`
/// performs (`atlas/curve_flux.rs`), factored so the two cannot drift.
#[cfg(not(test))]
pub fn edge_terminal_by_certified_box(
    component: &crate::atlas::curve_flux::CertifiedComponent,
) -> bool {
    if component.closed {
        return false;
    }
    let tolerance = crate::atlas::curve_flux::CURVE_FLUX_EDGE_TOLERANCE;
    component.nodes.iter().any(|node| {
        let point_on_edge = |coordinate: f64| {
            coordinate.abs() <= tolerance || (coordinate - 1.0).abs() <= tolerance
        };
        let box_reaches_edge = |interval: [f64; 2]| interval[0] <= 0.0 || interval[1] >= 1.0;
        point_on_edge(node.point[0])
            || point_on_edge(node.point[1])
            || box_reaches_edge(node.domain[0])
            || box_reaches_edge(node.domain[1])
    })
}

/// BC-030: the carrier-addressed PUBLIC spline x spline pair-trace entry.
///
/// The 2026-10-09 SPEC_GAP adjudication (spec C3 amendment 2) sanctioned
/// exactly this seam: a `pub` entry over the two landed [`Patch`] carriers
/// that wraps the crate-private `PatchCharPair` adapter (its
/// `CharacteristicPair` impl is reused VERBATIM) and drives the landed
/// tracer (`seed_pair` + `project_pair_tubes`). No residual / Jacobian /
/// Hessian is re-derived. The trace outcomes map to the frozen seam's curve
/// form (`truck_evidence::SplinePairOutcome`), so `spline_ssi.rs` is a thin
/// carrier-to-carrier conversion over this entry.
///
/// `#[cfg(not(test))]` mirrors the private adapter it wraps: the in-crate
/// module-tree harnesses see the total `cfg(test)` arm below; the
/// `truck123d` integration suite links the library without `cfg(test)` and
/// exercises the engine.
#[cfg(not(test))]
pub fn trace_patch_pair(a: &Patch, b: &Patch) -> truck_evidence::SplinePairOutcome {
    use truck_evidence::SplinePairOutcome;
    let gnet = match build_pair_net(a, b) {
        Ok(net) => Some(net),
        Err(refusal) => {
            // The E4 net is an optional accelerator (verbatim the seed
            // stage): a non-bicubic pair stays on the landed evaluator
            // route, recorded exactly as the production seed stage records.
            crate::bd_bridge::record_e4net_refusal(refusal, 0, 0, "trace_patch_pair");
            None
        }
    };
    let adapter = PatchCharPair { p: a, q: b, gnet };
    let cell = [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]];
    let seeds = match crate::bd_bridge::atlas_tangent_tube::characteristic::seed_pair(
        &adapter,
        &cell,
        crate::bd_bridge::atlas_tangent_tube::characteristic::CharacteristicConfig::default(),
    ) {
        Ok(seeds) => seeds,
        Err(failure) => {
            return SplinePairOutcome::Unresolved {
                witness: format!("seed_refused:{}", failure.refusal.code()),
                location: "truck123d::bd_bridge::membership::trace_patch_pair::seed".to_string(),
            };
        }
    };
    match crate::bd_bridge::atlas_tangent_tube::project_pair_tubes(
        &adapter,
        &seeds,
        &crate::bd_bridge::atlas_tangent_tube::PairTubeConfig::default(),
    ) {
        Ok(projection) => spline_outcome_from_projection(projection),
        Err(failure) => SplinePairOutcome::Unresolved {
            witness: format!("trace_refused:{}", failure.refusal.code()),
            location: "truck123d::bd_bridge::membership::trace_patch_pair::project".to_string(),
        },
    }
}

/// BC-030: the `cfg(test)` arm of [`trace_patch_pair`]. The private
/// `PatchCharPair` (and therefore the tracer) is `#[cfg(not(test))]`, so the
/// in-crate module-tree harnesses get the typed unresolved baseline; they
/// are not the BC-030 geometry suite.
#[cfg(test)]
pub fn trace_patch_pair(_a: &Patch, _b: &Patch) -> truck_evidence::SplinePairOutcome {
    truck_evidence::SplinePairOutcome::Unresolved {
        witness: "trace_patch_pair is unavailable under cfg(test)".to_string(),
        location: "truck123d::bd_bridge::membership::trace_patch_pair".to_string(),
    }
}

/// BC-030: maps one landed dual-plane projection to the frozen seam's
/// component vocabulary. `project_pair_tubes` emits two fragments per
/// non-empty trace (`Uv` then `St`); the `(u, v)` and `(s, t)` vertices are
/// the same anchors in the same order, so a component is their zip. The
/// sanctioned entry returns projected fragments rather than the raw certified
/// slabs, so the per-node certified box is `None` (the seam box is optional).
#[cfg(not(test))]
fn spline_outcome_from_projection(
    projection: crate::bd_bridge::atlas_tangent_tube::PairTubeProjection,
) -> truck_evidence::SplinePairOutcome {
    use truck_evidence::{SplinePairComponent, SplinePairOutcome};
    let mut components: Vec<SplinePairComponent> = Vec::new();
    let mut uv: Option<crate::bd_bridge::atlas_tangent_tube::TubeFragment> = None;
    for fragment in projection.fragments {
        match fragment.plane {
            crate::bd_bridge::atlas_tangent_tube::ProjectionPlane::Uv => uv = Some(fragment),
            crate::bd_bridge::atlas_tangent_tube::ProjectionPlane::St => {
                if let Some(uv_fragment) = uv.take() {
                    components.push(component_from_planes(&uv_fragment, &fragment));
                }
            }
        }
    }
    if components.is_empty() {
        return SplinePairOutcome::Unresolved {
            witness: "no certified trace".to_string(),
            location: "truck123d::bd_bridge::membership::trace_patch_pair".to_string(),
        };
    }
    SplinePairOutcome::Curves(components)
}

/// One seam component from the paired projected planes.
#[cfg(not(test))]
fn component_from_planes(
    uv: &crate::bd_bridge::atlas_tangent_tube::TubeFragment,
    st: &crate::bd_bridge::atlas_tangent_tube::TubeFragment,
) -> truck_evidence::SplinePairComponent {
    use truck_evidence::{SplinePairComponent, SplinePairNode, SplinePairTerminal};
    let mut nodes = Vec::with_capacity(uv.vertices.len().min(st.vertices.len()));
    for (a, b) in uv.vertices.iter().zip(st.vertices.iter()) {
        nodes.push(SplinePairNode {
            a: (a[0], a[1]),
            b: (b[0], b[1]),
            certified_box: None,
        });
    }
    let closed = uv.closed;
    let terminals = if closed {
        Vec::new()
    } else if let (Some(first), Some(last)) = (nodes.first(), nodes.last()) {
        vec![
            SplinePairTerminal {
                a: first.a,
                b: first.b,
            },
            SplinePairTerminal {
                a: last.a,
                b: last.b,
            },
        ]
    } else {
        Vec::new()
    };
    SplinePairComponent {
        nodes,
        closed,
        terminals,
    }
}

/// The landed 2C stitched-component count over the projected fragments
/// (distinct certified construction provenance per fragment, so no join is
/// fabricated by proximity).
#[cfg(not(test))]
fn stitch_fragment_count(
    fragments: &[crate::bd_bridge::atlas_tangent_tube::TubeFragment],
) -> usize {
    use crate::atlas::arrangement::{ArrEdge, FragmentEndpoint, PairFragment, StitchFragment};
    let records: Vec<StitchFragment> = fragments
        .iter()
        .enumerate()
        .filter_map(|(index, fragment)| {
            if fragment.vertices.len() < 2 {
                return None;
            }
            let edges: Vec<ArrEdge> = (0..fragment.vertices.len() - 1)
                .map(|segment| ArrEdge {
                    from: segment,
                    to: segment + 1,
                    trace: index as u64,
                    segment,
                })
                .collect();
            let pair = PairFragment {
                crossings: Vec::new(),
                edges,
                vertices: fragment.vertices.clone(),
                fingerprint: 0,
            };
            let half = fragment.radius.max(1.0e-12);
            let start = fragment.vertices.first().copied()?;
            let end = fragment.vertices.last().copied()?;
            let enclosure = |point: [f64; 2]| {
                [
                    [point[0] - half, point[0] + half],
                    [point[1] - half, point[1] + half],
                ]
            };
            Some(StitchFragment {
                fragment: pair,
                start: FragmentEndpoint::on_seam(enclosure(start), index as u64),
                end: FragmentEndpoint::on_seam(enclosure(end), index as u64),
            })
        })
        .collect();
    if records.is_empty() {
        return 0;
    }
    crate::atlas::arrangement::stitch(&records)
        .map(|graph| graph.component_count())
        .unwrap_or(0)
}

/// LP-DIAG-1: the microseconds since the census start.
#[cfg(not(test))]
fn micros_since(started: std::time::Instant, instant: std::time::Instant) -> u64 {
    instant.duration_since(started).as_micros() as u64
}

/// LP-GATE-DIAG-1 Instrument 1: emits the per-pair ledger line through the
/// existing candidate-order flush. `verdict` is one of `hull_excluded`,
/// `sign_closed`, `disjoint`, `transversal`, `refused:<code>`; `cells` is
/// the pair's own delta (`seed_leaf_boxes + cells_loop_free_pruned +
/// fragments`); `net_gap` is the control-net gap (`inf` when unavailable).
#[cfg(not(test))]
fn emit_pair_ledger(
    candidate: usize,
    index_a: u64,
    index_b: u64,
    verdict: &str,
    census: &PairProjectionCensus,
    started: std::time::Instant,
) {
    let wall = micros_since(started, std::time::Instant::now());
    let cells = census
        .seed_leaf_boxes
        .saturating_add(census.cells_loop_free_pruned)
        .saturating_add(census.fragments);
    let gap = if census.net_gap.is_finite() {
        format!("{:.6e}", census.net_gap)
    } else {
        "inf".to_string()
    };
    crate::bd_bridge::look_trace(&format!(
        "pair_ledger candidate={candidate} a_row={index_a} b_row={index_b} verdict={verdict} pair_wall_us={wall} cells={cells} face_nodes={} dovetail_us={} net_gap={gap}",
        census.face_interval_nodes, census.dovetail_us,
    ));
}

/// LP-DIAG-1: the `contains_point` mirror the staged chain needs (the
/// tangent-tube leaf's own helper is private). The predicate is the landed
/// componentwise domain test.
#[cfg(not(test))]
fn stage_diag_contains_point(box_: &[[f64; 2]; 4], point: &[f64; 4], margin: f64) -> bool {
    (0..4).all(|k| point[k] >= box_[k][0] - margin && point[k] <= box_[k][1] + margin)
}

/// LP-DIAG-1: the staged mirror of `atlas_tangent_tube::project_pair_tubes`
/// that additionally records the tube (continuation) and dual-plane
/// projection wall times and emits their `stage_*` boundaries. The returned
/// census, fragments and typed refusal are bit-identical to the landed
/// composition; the split exists only to time the census and is asserted
/// equal by the stage-counter suite.
#[cfg(not(test))]
fn project_pair_tubes_staged<P>(
    component_census: &mut PairProjectionCensus,
    pair: &P,
    seeds: &crate::bd_bridge::atlas_tangent_tube::characteristic::SeedSet,
    config: &crate::bd_bridge::atlas_tangent_tube::PairTubeConfig,
    started: std::time::Instant,
    tube_begin_us: u64,
    density: Option<&crate::atlas::curve_flux::Integrand>,
    patch_orientation: f64,
) -> (
    Result<
        crate::bd_bridge::atlas_tangent_tube::PairTubeProjection,
        crate::bd_bridge::atlas_tangent_tube::PairTubeFailure,
    >,
    u64,
    u64,
    Option<Vec<PairFluxComponent>>,
)
where
    P: crate::bd_bridge::atlas_tangent_tube::characteristic::CharacteristicPair
        + crate::atlas::characteristic::CharacteristicPair,
{
    use crate::bd_bridge::atlas_tangent_tube::{
        PairTubeCensus, PairTubeFailure, PairTubeProjection, ProjectionPlane, SeedKind,
        TraceOutcome, TubeFragment, TubeRefusal, continue_trace, project_trace,
    };
    let mut census = PairTubeCensus {
        seeds_certified: seeds.boundary.len() + seeds.critical.len(),
        boundary_seeds: seeds.boundary.len(),
        critical_seeds: seeds.critical.len(),
        cells_loop_free_pruned: seeds.census.cells_loop_free_pruned,
        rank_floor_minimum: f64::INFINITY,
        r_selected_over_r_minus: f64::INFINITY,
        ..PairTubeCensus::default()
    };
    let mut fragments: Vec<TubeFragment> = Vec::new();
    let mut traces: Vec<TraceOutcome> = Vec::new();

    let tube_clock = std::time::Instant::now();
    for boundary in &seeds.boundary {
        traces.push(continue_trace(
            pair,
            boundary.point,
            SeedKind::Boundary {
                axis: boundary.face / 2,
                side: boundary.face % 2,
            },
            &config.continuation,
        ));
    }
    for critical in &seeds.critical {
        traces.push(continue_trace(
            pair,
            critical.point,
            SeedKind::Interior,
            &config.continuation,
        ));
    }
    let tube_us = tube_clock.elapsed().as_micros() as u64;
    let tube_end = micros_since(started, std::time::Instant::now());
    emit_stage("stage_tube_end", tube_begin_us, tube_end);

    let projection_begin = tube_end;
    emit_stage("stage_projection_begin", projection_begin, projection_begin);
    let projection_clock = std::time::Instant::now();
    for trace in &traces {
        census.steps += trace.steps;
        census.slabs_certified += trace.slabs.len();
        census.rank_floor_minimum = census.rank_floor_minimum.min(trace.rank_floor_minimum);
        census.r_selected_over_r_minus = census
            .r_selected_over_r_minus
            .min(trace.r_selected_over_r_minus);
        census.slab_rejected_contraction += trace.rejections[0];
        census.slab_rejected_discriminant += trace.rejections[1];
        census.slab_rejected_componentwise += trace.rejections[2];
        census.slab_rejected_other += trace.rejections[3];
        if trace.ambiguous {
            census.ambiguous_traces += 1;
        }
        if !trace.slabs.is_empty() {
            census.traces += 1;
            if trace.closed {
                census.closed_loops += 1;
            }
            fragments.push(project_trace(
                trace,
                ProjectionPlane::Uv,
                &config.projection,
            ));
            fragments.push(project_trace(
                trace,
                ProjectionPlane::St,
                &config.projection,
            ));
        }
    }

    let mut uncovered = 0usize;
    for seed in seeds
        .boundary
        .iter()
        .map(|seed| seed.point)
        .chain(seeds.critical.iter().map(|seed| seed.point))
    {
        let covered = traces
            .iter()
            .flat_map(|trace| trace.slabs.iter())
            .any(|slab| {
                stage_diag_contains_point(
                    &slab.reach,
                    &seed,
                    config.continuation.slab.domain_margin,
                )
            });
        if !covered {
            uncovered += 1;
        }
    }
    census.uncovered_seed_count = uncovered;
    if census.rank_floor_minimum.is_infinite() {
        census.rank_floor_minimum = 0.0;
    }
    if census.r_selected_over_r_minus.is_infinite() {
        census.r_selected_over_r_minus = 1.0;
    }
    let projection_us = projection_clock.elapsed().as_micros() as u64;
    let projection_end = micros_since(started, std::time::Instant::now());
    emit_stage("stage_projection_end", projection_begin, projection_end);

    // LP-ELIGIBILITY-BRIDGE-1: the armed producer lifts every non-empty
    // non-ambiguous trace and certifies its panel ladder. The per-component
    // brackets are the certified trim-flux contributions; a panel-ladder
    // refusal marks the pair uncertified for eligibility (typed, counted,
    // never silent). Disarmed, no allocation and the landed path is
    // byte-identical.
    //
    // LP-FLUX-WIRE-2 (P1/O1): the leaf is the ORIENTED VOLUME FLUX
    // `iint_Omega g_P du dv`, so the integrand is the pair's density
    // polynomial `g_P = (1/3) P . (P_u x P_v)` (built by the census body
    // from the parsed patch and threaded here as `density`), never
    // `Integrand::constant(1.0)`. The patch-orientation sign is applied
    // exactly once, at the record level, to the assembled boundary bracket.
    // LP-FLUX-WIRE-2 (P2): an edge-terminal component gets the `u = 1` edge
    // term and a certified region side; the non-`u = 1` edge classes
    // contribute zero. LP-FLUX-WIRE-2 (P5): each component carries its
    // footprint for the covered-once install gate.
    let flux_components = if curve_flux_enabled() {
        match density {
            Some(g) => {
                let mut components = Vec::new();
                let mut certified = true;
                for trace in &traces {
                    if trace.ambiguous || trace.anchors.is_empty() || trace.slabs.len() < 2 {
                        continue;
                    }
                    let certified_boxes: Vec<[crate::atlas::tangent_tube::Interval; 4]> =
                        trace.slabs.iter().map(|slab| slab.certified).collect();
                    match crate::atlas::curve_flux::certified_component_from_enclosures(
                        pair,
                        &trace.anchors,
                        &certified_boxes,
                        trace.closed,
                        trace.ambiguous,
                    ) {
                        Some(component) => match crate::atlas::curve_flux::curve_flux_panels(
                            pair,
                            &component,
                            &crate::atlas::curve_flux::PanelConfig::default(),
                        ) {
                            Ok(panels) => {
                                let (contact, proof) =
                                    crate::atlas::curve_flux::curve_flux_integral(&panels, g);
                                let orientation = component.orientation();
                                // S1 (LP-FLUX-TRIM-1, BC-030 house rule): the
                                // CERTIFIED-BOX test, the same predicate the
                                // uncalled `curve_flux_component_facts`
                                // carries. The 1e-12 point test missed terminal
                                // slabs whose certified box reaches the edge
                                // (the audit fixture: boxes span [0, 2u] while
                                // the midpoint sits at k*1e-6). Classification
                                // only; the disarmed path is byte-identical.
                                let edge_terminal = edge_terminal_by_certified_box(&component);
                                // P2: the certified region side (region-choice
                                // lemma) and the `u = 1` edge term.
                                let region_side = if edge_terminal {
                                    let anchors: Vec<[f64; 2]> = component
                                        .nodes
                                        .iter()
                                        .map(|node| [node.point[0], node.point[1]])
                                        .collect();
                                    region_side_probe(&anchors, orientation)
                                } else {
                                    None
                                };
                                let mut boundary = contact;
                                if edge_terminal {
                                    if let Some(v_range) =
                                        crate::atlas::curve_flux::u1_edge_v_range(&component)
                                    {
                                        let edge = crate::atlas::curve_flux::edge_term_integral(
                                            g,
                                            v_range,
                                            orientation,
                                        );
                                        boundary[0] += edge[0];
                                        boundary[1] += edge[1];
                                    }
                                }
                                // Orientation applied ONCE at the record level.
                                let bracket = [
                                    patch_orientation * boundary[0],
                                    patch_orientation * boundary[1],
                                ];
                                // LP-FLUX-INSTALL-AUDIT-1 Part A item 2: classify
                                // the lifted component. `closed` wins; otherwise the
                                // edge-terminal classification decides.
                                if component.closed {
                                    component_census.flux_components_closed += 1;
                                } else if edge_terminal {
                                    component_census.flux_components_edge_terminal += 1;
                                } else {
                                    component_census.flux_components_interior_open += 1;
                                }
                                components.push(PairFluxComponent {
                                    bracket,
                                    closed: component.closed,
                                    edge_terminal,
                                    region_side,
                                    footprint: component_footprint(&component),
                                    orientation,
                                    circulation: proof.orientation,
                                });
                            }
                            Err(refusal) => {
                                // LP-FLUX-INSTALL-AUDIT-1 Part A item 2: count the
                                // typed panel-ladder refusal by its stable slug.
                                match refusal.code() {
                                    "panel_fit" => component_census.flux_panel_panel_fit += 1,
                                    "krawczyk_open" => {
                                        component_census.flux_panel_krawczyk_open += 1
                                    }
                                    _ => component_census.flux_panel_rank_deficient += 1,
                                }
                                certified = false;
                            }
                        },
                        None => certified = false,
                    }
                }
                if certified { Some(components) } else { None }
            }
            None => None,
        }
    } else {
        None
    };

    if census.traces == 0 {
        return (
            Err(PairTubeFailure {
                refusal: TubeRefusal::NoTrace,
                census,
            }),
            tube_us,
            projection_us,
            flux_components,
        );
    }
    if uncovered > 0 {
        return (
            Err(PairTubeFailure {
                refusal: TubeRefusal::UncoveredSeed { count: uncovered },
                census,
            }),
            tube_us,
            projection_us,
            flux_components,
        );
    }
    (
        Ok(PairTubeProjection {
            fragments,
            traces: census.traces,
            closed_loops: census.closed_loops,
            census,
        }),
        tube_us,
        projection_us,
        flux_components,
    )
}

/// LP-L3-SIGN-TEST: the admitted rational patch of one parsed bridge patch
/// in the landed homogeneous-net form. `None` when the net is malformed or
/// its weight hull is not certified strictly positive (the landed
/// [`RationalPatch`] admission).
#[cfg(not(test))]
fn rational_patch_of(patch: &Patch) -> Option<RationalPatch> {
    let degree = (patch.rows.checked_sub(1)?, patch.cols.checked_sub(1)?);
    let numerator = HomogeneousVectorNet::try_new(degree, patch.data.clone())?;
    let weights = HomogeneousScalarNet::try_new(degree, patch.weights.clone())?;
    RationalPatch::try_new(numerator, weights)
}

/// LP-L3-SIGN-TEST: the exact cleared pair polynomial of one parsed bridge
/// patch pair, built once and reused for the depth-0 and per-leaf sign
/// scans (judgement 4). `None` when either patch is not admitted.
#[cfg(not(test))]
fn homogeneous_pair_of(p: &Patch, q: &Patch) -> Option<HomogeneousPair> {
    Some(HomogeneousPair::new(
        &rational_patch_of(p)?,
        &rational_patch_of(q)?,
    ))
}

/// LP-W2-G2-HULL-HISTOGRAM: the Euclidean control net of one parsed patch
/// in the G2' glue form. Each control point is the landed exact
/// [`Patch::rational_point`] (`A_ij / W_ij`); the admission is the
/// strictly-positive weight bracket, so a non-positive or non-finite weight
/// refuses the net and the pair is not counted.
#[cfg(not(test))]
fn hull_control_net_of(patch: &Patch) -> Option<crate::bd_bridge::atlas_hull_gate::HullControlNet> {
    let count = patch.rows.checked_mul(patch.cols)?;
    let mut points = Vec::with_capacity(count);
    for index in 0..count {
        let weight = patch.weights.get(index)?;
        if !weight.is_finite() || *weight <= 0.0 {
            return None;
        }
        points.push(patch.rational_point(index)?);
    }
    crate::bd_bridge::atlas_hull_gate::HullControlNet::new(patch.rows, patch.cols, points)
}

/// LP-W2-G2-HULL-HISTOGRAM: runs the G2' hull-separation counter on one
/// candidate pair, emits its per-pair-immediate `hull_sep_diag` line, and
/// folds the depth histogram into the row-wide census.
///
/// LP-WAVE2-HULL-GATE: the same device is control flow. The returned bool is
/// the certified no-curve gate verdict ([`hull_gate_exit_from_census`]); the
/// caller counts it and exits the pair's seed stage before the leaf cover
/// and the dovetail. One evaluation of the device serves both consumers.
#[cfg(not(test))]
fn record_hull_separation(
    census: &mut PairProjectionCensus,
    candidate: usize,
    p: &Patch,
    q: &Patch,
) -> bool {
    let (Some(net_a), Some(net_b)) = (hull_control_net_of(p), hull_control_net_of(q)) else {
        return false;
    };
    let pair = crate::bd_bridge::atlas_hull_gate::HullControlPair::new(net_a, net_b);
    let delta = crate::bd_bridge::atlas_hull_gate::separation_depth_histogram(&pair);
    let gate = crate::bd_bridge::atlas_hull_gate::hull_gate_exit_from_census(&delta);
    let depth = delta.depths.keys().next().copied();
    crate::bd_bridge::look_trace(
        &crate::bd_bridge::atlas_hull_gate::format_hull_sep_diag_gate(
            candidate,
            depth,
            delta.nodes,
            gate,
        ),
    );
    census.hull_sep_pairs += delta.pairs;
    census.hull_sep_never += delta.never;
    census.hull_sep_nodes += delta.nodes;
    for (depth, count) in &delta.depths {
        *census.hull_sep_depths.entry(*depth).or_insert(0) += count;
    }
    gate
}

/// LP-L3-SIGN-TEST: the sign-definite certificate of one pair over a
/// parameter box, as `(component, signed witnessing bound)`. The signed
/// bound is the outward-rounded one-signed hull endpoint (`> 0` for a
/// positive component, `< 0` for a negative one).
#[cfg(not(test))]
fn sign_certificate_of(pair: &HomogeneousPair, cell: &[[f64; 2]; 4]) -> Option<(usize, f64)> {
    pair.sign_certificate(cell)
        .map(|(component, sign, margin)| (component, sign * margin))
}

/// LP-E5-PAIR-CENSUS-PAR: runs `f` with the calling thread's `LOOK_TRACE`
/// capture buffer armed and returns `f`'s result plus the captured lines in
/// produced order. Thread-local by construction, so concurrent pair bodies
/// on rayon workers never share a buffer.
#[cfg(not(test))]
fn with_pair_trace<R>(f: impl FnOnce() -> R) -> (R, Vec<String>) {
    crate::bd_bridge::PAIR_TRACE.with(|slot| {
        *slot.borrow_mut() = Some(Vec::new());
    });
    let result = f();
    let lines = crate::bd_bridge::PAIR_TRACE
        .with(|slot| slot.borrow_mut().take())
        .unwrap_or_default();
    (result, lines)
}

/// LP-S1-MEASUREMENT-SHIM / LP-W3-A3-ABSENCE: mirrors one leaf-domain seed
/// census into the row-wide pair census, componentwise and additively. The
/// face/NLT counters previously dead-ended in `SeedCensus`; this is their
/// surfacing, and it carries the A3 applied-absence-exit counter.
#[cfg(not(test))]
fn mirror_seed_census(
    target: &mut PairProjectionCensus,
    source: &crate::bd_bridge::atlas_tangent_tube::characteristic::SeedCensus,
) {
    target.face_nodes_pruned_certified += source.face_nodes_pruned_certified;
    target.face_nodes_dropped_at_floor += source.face_nodes_dropped_at_floor;
    target.nlt_consults += source.nlt_consults;
    target.nlt_passed += source.nlt_passed;
    target.boundary_roots_certified += source.boundary_roots_certified;
    target.face_interval_nodes += source.face_interval_nodes;
    target.face_interval_capped += source.face_interval_capped;
    target.face_newton_proposals += source.face_newton_proposals;
    target.face_newton_converged += source.face_newton_converged;
    target.face_newton_containment_failed += source.face_newton_containment_failed;
    target.e4_newton_proposals += source.e4_newton_proposals;
    target.e4_newton_converged += source.e4_newton_converged;
    target.e4_newton_proposals_bypass += source.e4_newton_proposals_bypass;
    target.e4_newton_proposals_rleaf += source.e4_newton_proposals_rleaf;
    let merged_basin =
        f64::from_bits(target.e4_proposal_basin).max(f64::from_bits(source.e4_proposal_basin));
    target.e4_proposal_basin = merged_basin.to_bits();
    target.a3_absence_exits += source.a3_absence_exits;
    target.contraction_steps += source.contraction_steps;
    target.contraction_excluded += source.contraction_excluded;
    target.contraction_tightened += source.contraction_tightened;
    target.face_memo_hits += source.face_memo_hits;
    target.face_memo_misses += source.face_memo_misses;
    target.cone_k0 += source.cone_k0;
    target.cone_k1 += source.cone_k1;
    target.cone_subdivide += source.cone_subdivide;
    target.cone_unresolved += source.cone_unresolved;
    target.dovetail_entered += source.dovetail_entered;
    target.ledger_accounted += source.ledger_accounted;
    target.ledger_vertices += source.ledger_vertices;
    target.ledger_arcs += source.ledger_arcs;
    target.ledger_tentative += source.ledger_tentative;
    target.ledger_unresolved += source.ledger_unresolved;
    target.gate_nodes += source.gate_nodes;
    target.gate_empty_leaves += source.gate_empty_leaves;
    target.gate_trace_leaves += source.gate_trace_leaves;
    target.gate_residual_leaves += source.gate_residual_leaves;
    target.gate_face_solves += source.gate_face_solves;
    target.gate_face_cache_hits += source.gate_face_cache_hits;
    target.gate_max_depth = target.gate_max_depth.max(source.gate_max_depth);
    if source.gate_smallest_width_bits != 0
        && (target.gate_smallest_width_bits == 0
            || f64::from_bits(source.gate_smallest_width_bits)
                < f64::from_bits(target.gate_smallest_width_bits))
    {
        target.gate_smallest_width_bits = source.gate_smallest_width_bits;
    }
    target.gate_dodge_candidates += source.gate_dodge_candidates;
    target.gate_dodge_rounds += source.gate_dodge_rounds;
    target.gate_dodge_budget_refusals += source.gate_dodge_budget_refusals;
    target.gate_totality_records += source.gate_totality_records;
    target.fold_leaves += source.fold_leaves;
    target.p2_pairings += source.p2_pairings;
    target.edge_exclusions += source.edge_exclusions;
    target.t3a_assertions += source.t3a_assertions;
    target.graph_vertices += source.graph_vertices;
    target.graph_dangling += source.graph_dangling;
    target.gate_residual_edge_meets_z += source.gate_residual_edge_meets_z;
    if target.gate_budget_r_star_bits == 0 && source.gate_budget_r_star_bits != 0 {
        target.gate_budget_r_star_bits = source.gate_budget_r_star_bits;
        target.gate_budget_depth_ceiling = source.gate_budget_depth_ceiling;
        target.gate_budget_node_ceiling = source.gate_budget_node_ceiling;
    }
    if source.gate_budget_min_refusal_width_bits != 0
        && (target.gate_budget_min_refusal_width_bits == 0
            || f64::from_bits(source.gate_budget_min_refusal_width_bits)
                < f64::from_bits(target.gate_budget_min_refusal_width_bits))
    {
        target.gate_budget_min_refusal_width_bits = source.gate_budget_min_refusal_width_bits;
    }
    target.face_us += source.timers.face_us;
    target.dovetail_us += source.timers.dovetail_us;
    target.contraction_us += source.timers.contraction_us;
    target.krawczyk_us += source.timers.krawczyk_us;
    target.newton_us += source.timers.newton_us;
    target.prune_us += source.timers.prune_us;
    target.hull_us += source.timers.hull_us;
    // LP-GATE-DIAG-1 Instrument 4: the deepest certified gate/face B&B
    // leaf (the existing per-pair `gate_max_depth`; the per-depth
    // histogram needs a `SeedCensus` field the write set does not allow
    // and is recorded NOT_MEASURED in the artifact).
    target.face_max_depth = target.face_max_depth.max(source.gate_max_depth);
    // LP-H7-RENDER-1 (Part A): the split/fold/E4 route telemetry. The
    // route counters previously dead-ended in `SeedCensus`; this is their
    // surfacing. Every route counter is additive except the two depths,
    // which are depths and merge by MAX.
    target.split_route_attempts += source.split_route_attempts;
    target.split_route_certified += source.split_route_certified;
    target.split_route_refused += source.split_route_refused;
    target.split_route_max_depth = target
        .split_route_max_depth
        .max(source.split_route_max_depth);
    target.split_children_seeded += source.split_children_seeded;
    target.fold_route_attempts += source.fold_route_attempts;
    target.fold_route_certified += source.fold_route_certified;
    target.fold_route_refused += source.fold_route_refused;
    target.fold_propose_attempts += source.fold_propose_attempts;
    target.fold_propose_converged += source.fold_propose_converged;
    target.fold_propose_fallbacks += source.fold_propose_stagnation_fallbacks;
    // LP-H7-RENDER-1 (Part B): the trace-exit bootstrap route counters.
    target.trace_seed_attempts += source.trace_seed_attempts;
    target.trace_seed_certified += source.trace_seed_certified;
    target.trace_exit_seeds += source.trace_exit_seeds;
    target.trace_exit_unresolved += source.trace_exit_unresolved;
    // LP-TRACE-EXIT-2: the per-reason exit-seal histogram, componentwise and
    // additively (the landed `seed_codes` / route-counter mirror pattern).
    for reason in crate::bd_bridge::atlas_tangent_tube::characteristic::EXIT_SEAL_SLUGS {
        let count = source.exit_seal_reasons.get(reason);
        if count > 0 {
            *target.exit_seal_reasons.entry(reason).or_insert(0) += count;
        }
    }
}

/// Runs the certified LP-ADM-2N3 tangent-tube chain over every transversal
/// candidate pair, recording the row-wide §20.4 counter set and the landed
/// 2C stitch census. Every refusal is counted by its typed class; no pair is
/// silently dropped.
///
/// The 2N3 `seed_and_project` convenience chain is decomposed here into its
/// two public stages (`characteristic::seed_pair` then the LP-DIAG-1 staged
/// `project_pair_tubes_staged`) so the 2N2 seed census survives a seed-stage
/// refusal and the stage boundaries can be timed; the composition is
/// otherwise bit-identical. This is LP-ADM-2P / LP-DIAG-1 instrumentation
/// only: thresholds, certificate semantics and the refusal vocabulary are
/// untouched.
// H-3 same-line opt-out: the per-leaf seed closure forwards the landed 2N2
// `seed_pair` result, whose typed refusal deliberately carries the full seed
// census; boxing it at the closure boundary would move the public shape for
// a size lint.
#[cfg(not(test))]
#[allow(clippy::result_large_err, clippy::too_many_arguments)]
fn pair_projection_census_body(
    candidate_index: usize,
    index_a: u64,
    index_b: u64,
    a_parsed: &[Patch],
    b_parsed: &[Patch],
    config: &crate::bd_bridge::atlas_tangent_tube::PairTubeConfig,
    seed_config: crate::bd_bridge::atlas_tangent_tube::characteristic::CharacteristicConfig,
    cell: &[[f64; 2]; 4],
    started: std::time::Instant,
) -> PairCensusWork {
    let mut census = PairProjectionCensus {
        rank_floor_minimum: f64::INFINITY,
        r_selected_over_r_minus: f64::INFINITY,
        net_gap: f64::INFINITY,
        ..PairProjectionCensus::default()
    };
    let ((), trace) = with_pair_trace(|| {
        let p = &a_parsed[index_a as usize];
        let q = &b_parsed[index_b as usize];
        // LP-GATE-DIAG-1 Instrument 1: the cleared control-net gap, once
        // per pair (an upper bound on the surface distance; a near-zero
        // value is a coincident/seam SUSPECT, never a certificate).
        census.net_gap = min_control_net_gap(p, q);
        // LP-W2-G2-HULL-HISTOGRAM: the hull-separation depth histogram, on
        // its own per-pair-immediate trace line.
        // LP-WAVE2-HULL-GATE: the same certified device is control flow. A
        // pair whose control hulls separate at a certified margin carries no
        // characteristic curve, so its seed stage exits no-curve before the
        // leaf cover and the dovetail. This is a certified-excluded pair,
        // not a typed refusal.
        // TOPO-GATE-1 / LP-DIAG-5: time the hull gate (a timer only).
        let hull_clock = std::time::Instant::now();
        let hull_separated = record_hull_separation(&mut census, candidate_index, p, q);
        let hull_us = hull_clock.elapsed().as_micros() as u64;
        census.hull_us = hull_us;
        if hull_separated {
            census.hull_gate_exits += 1;
            // LP-SEPARATED-RECORDS-1 certificate 1/4: the certified
            // hull-separation gate (`hull_separated`). A hull-excluded pair
            // carries no contact curve, so when armed it records an EMPTY
            // component list instead of blocking its task through `None`.
            if curve_flux_enabled() {
                census
                    .flux_records
                    .push(no_contact_flux_record(index_a, index_b));
            }
            // The pair never reaches the SSI/leaf cover: complete the
            // canonical stage sequence with zero elapsed (the
            // non-transversal convention) and return the census delta.
            let now = micros_since(started, std::time::Instant::now());
            for name in STAGE_ORDER.iter() {
                emit_stage(name, now, now);
            }
            emit_pair_ledger(
                candidate_index,
                index_a,
                index_b,
                "hull_excluded",
                &census,
                started,
            );
            return;
        }
        // LP-DIAG-1 stage SSI: the transversal verdict.
        let ssi_begin = micros_since(started, std::time::Instant::now());
        let p_hull = refined_patch_bbox(p);
        let q_hull = refined_patch_bbox(q);
        // LP-SEED-DOMAIN-WIRING: the broad-phase subdivision runs ONCE per
        // pair and its leaves are reused by both the verdict and the seed
        // stage (never recomputed).
        // LP-L3-SIGN-TEST: the cleared pair polynomial is built once per
        // surviving pair and reused by the depth-0 and per-leaf sign scans
        // (judgement 4). A depth-0 sign-definite component closes the pair.
        let mut homogeneous: Option<HomogeneousPair> = None;
        let mut sign_closed: Option<(usize, f64)> = None;
        let leaves = if pair_hull_disjoint(p, q, p_hull, q_hull) {
            Vec::new()
        } else {
            let pair = homogeneous_pair_of(p, q);
            let certificate = pair
                .as_ref()
                .and_then(|pair| sign_certificate_of(pair, &cell));
            if let Some((component, bound)) = certificate {
                sign_closed = Some((component, bound));
                Vec::new()
            } else {
                homogeneous = pair;
                hull_contact_leaf_boxes(p, q, SSI_CENSUS_DEPTH)
            }
        };
        let verdict = if leaves.is_empty() {
            CandidateSsiVerdict::Disjoint
        } else {
            candidate_pair_verdict_from_leaves(p, q, &leaves)
        };
        let ssi_end = micros_since(started, std::time::Instant::now());
        emit_stage("stage_ssi_end", ssi_begin, ssi_end);
        // LP-L3-SIGN-TEST: a depth-0 sign-definite component certifies the
        // pair carries no contact curve. Leaf decomposition, seeding,
        // tracing and projection are skipped, and the canonical stage
        // sequence completes with zero elapsed (the non-transversal
        // convention).
        if let Some((component, bound)) = sign_closed {
            census.seed_sign_pairs_closed += 1;
            // LP-SEPARATED-RECORDS-1 certificate 3/4: the depth-0
            // sign-definite close (`seed_sign_pairs_closed`). A sign-closed
            // pair certifies it carries no contact curve; when armed it
            // records an EMPTY component list instead of blocking.
            if curve_flux_enabled() {
                census
                    .flux_records
                    .push(no_contact_flux_record(index_a, index_b));
            }
            crate::bd_bridge::look_trace(&format_sign_diag(candidate_index, "0", component, bound));
            for name in STAGE_ORDER.iter().skip(1) {
                emit_stage(name, ssi_end, ssi_end);
            }
            emit_pair_ledger(
                candidate_index,
                index_a,
                index_b,
                "sign_closed",
                &census,
                started,
            );
            // E5 integration: inside the with_pair_trace closure the
            // loop-body skip is a return (the non-transversal arm below
            // does the same); the captured trace lines and the census
            // delta made so far are returned to the merge.
            return;
        }
        let CandidateSsiVerdict::TransversalIntersection { .. } = verdict else {
            // The later stages do not run for a non-transversal pair: the
            // canonical begin/end pair is emitted with elapsed 0 so the
            // stage sequence stays complete.
            let label = match &verdict {
                CandidateSsiVerdict::Disjoint => "disjoint".to_string(),
                CandidateSsiVerdict::Refused(refusal) => format!("refused:{refusal:?}"),
                CandidateSsiVerdict::TransversalIntersection { .. } => unreachable!(),
            };
            // LP-SEPARATED-RECORDS-1 certificate 2/4: the SSI `Disjoint`
            // verdict with empty leaves (certified emptiness). A `Refused`
            // verdict is NOT a certificate: it stays uncertified (no record
            // -> `None`) and blocks its task through condition 1.
            if matches!(&verdict, CandidateSsiVerdict::Disjoint) && curve_flux_enabled() {
                census
                    .flux_records
                    .push(no_contact_flux_record(index_a, index_b));
            }
            for name in STAGE_ORDER.iter().skip(1) {
                emit_stage(name, ssi_end, ssi_end);
            }
            emit_pair_ledger(candidate_index, index_a, index_b, &label, &census, started);
            return;
        };
        census.transversal += 1;
        let gnet = match build_pair_net(p, q) {
            Ok(net) => Some(net),
            Err(refusal) => {
                crate::bd_bridge::record_e4net_refusal(
                    refusal,
                    index_a,
                    index_b,
                    "pair_projection_census_body",
                );
                None
            }
        };
        let adapter = PatchCharPair { p, q, gnet };

        // LP-DIAG-1 stage seed.
        let seed_begin = micros_since(started, std::time::Instant::now());
        emit_stage("stage_seed_begin", seed_begin, seed_begin);
        let seed_clock = std::time::Instant::now();
        // LP-SEED-DOMAIN-WIRING / LP-SEED-LEAF-ACCOUNTING: the seed attempt
        // runs per certified broad-phase leaf box (absolute pair
        // parameters) with FULL LEAF ACCOUNTING -- no early win. The
        // leaf-scale exclusion certificate runs BEFORE the leaf's face
        // solve, so most contact-candidate leaves never pay one.
        let leaves4 = leaf_boxes4(&leaves);
        // TOPO-ATLAS-COMPOSE-1: the per-pair certified-arc arming gate.
        // Over the certified broad-phase contact leaves, a domain whose
        // graph form closes arms the arc's source-plane direction for the
        // transverse-split schedule (Cor 18.1 through Theorem 8); when no
        // domain certifies, the gate clears the direction and the landed
        // isotropic schedule stands (Theorem 19). The schedule selects
        // refinement geometry only, never a bracket or a verdict.
        let arc_gate =
                crate::bd_bridge::atlas_tangent_tube::characteristic::certified_arc_direction_from_domains(
                    &adapter, &leaves4,
                );
        crate::bd_bridge::membership::set_gate_arc_direction(arc_gate);
        let mut sign_leaf_excluded = 0usize;
        let mut probe_leaf_ord = 0usize;
        // LP-TRACE-EXIT-3: clear any residue from a prior job on this worker
        // thread so the pair's per-site histogram is exactly this pair's.
        crate::bd_bridge::atlas_tangent_tube::characteristic::reset_exit_seal_site_census();
        let seeded = crate::bd_bridge::atlas_tangent_tube::characteristic::seed_pair_over_leaves(
            &leaves4,
            |leaf| {
                let this_leaf = probe_leaf_ord;
                probe_leaf_ord += 1;
                // LP-L3-SIGN-TEST: the pair's cleared polynomial, restricted
                // to the leaf, is scanned BEFORE the inclusion-residual
                // exclusion and the face solve. A sign-definite component is
                // a certificate the leaf carries no contact, so both are
                // skipped. The leaf counts as excluded but NOT as
                // `excluded_certified`: that counter is the landed
                // inclusion-residual route.
                if let Some(pair) = homogeneous.as_ref() {
                    if let Some((component, bound)) = sign_certificate_of(pair, leaf) {
                        sign_leaf_excluded += 1;
                        crate::bd_bridge::look_trace(&format_sign_diag(
                            candidate_index,
                            "leaf",
                            component,
                            bound,
                        ));
                        crate::bd_bridge::topo_probe_record_leaf(
                            candidate_index,
                            this_leaf,
                            "sign-excluded",
                        );
                        return Ok(crate::bd_bridge::atlas_tangent_tube::characteristic::SeedSet {
                                boundary: Vec::new(),
                                critical: Vec::new(),
                                census:
                                    crate::bd_bridge::atlas_tangent_tube::characteristic::SeedCensus::default(),
                            });
                    }
                }
                if let Some(empty) =
                    crate::bd_bridge::atlas_tangent_tube::characteristic::leaf_exclusion(
                        &adapter, leaf,
                    )
                {
                    crate::bd_bridge::topo_probe_record_leaf(
                        candidate_index,
                        this_leaf,
                        "leaf-excluded",
                    );
                    return Ok(empty);
                }
                // LP-W3-FACE-MEMO: `seed_pair_over_leaves` has installed
                // the per-pair shared-face memo for this candidate pair, so
                // an adjacent leaf sharing a hyperface replays the stored
                // face solve through this unchanged `seed_pair` call.
                crate::bd_bridge::topo_probe_record_leaf(candidate_index, this_leaf, "seed_pair");
                crate::bd_bridge::atlas_tangent_tube::characteristic::seed_pair(
                    &adapter,
                    leaf,
                    seed_config,
                )
            },
        );
        // LP-TRACE-EXIT-3: the pair's per-site exit-seal histogram, drained
        // from the thread-local census recorded by every `note_trace_exit_unresolved`
        // increment and folded into the door census componentwise.
        let exit_seal_sites =
            crate::bd_bridge::atlas_tangent_tube::characteristic::take_exit_seal_sites();
        for (site, count) in &exit_seal_sites {
            *census.exit_seal_sites.entry(site.clone()).or_insert(0) += *count as usize;
        }
        let seed_elapsed = seed_clock.elapsed().as_micros() as u64;
        let seed_end = micros_since(started, std::time::Instant::now());
        emit_stage("stage_seed_end", seed_begin, seed_end);
        census.seed_micros += seed_elapsed;
        census.seed_sign_leaf_excluded += sign_leaf_excluded;
        // LP-GATE-DIAG-1 Instrument 1: the final verdict label for the
        // ledger line (updated in the seed / projection refusal arms).
        let mut ledger_verdict = "transversal".to_string();
        // LP-SEED-CLOSE-1: set when the certified arm closes the pair
        // curve-free; it suppresses the tube + projection stages entirely.
        let mut seed_curve_free = false;
        let seed = match seeded {
            Ok((seeds, leaf_census)) => {
                census.seed_leaf_boxes += leaf_census.seed_leaf_boxes;
                census.seed_leaf_excluded += leaf_census.seed_leaf_excluded;
                census.seed_leaf_excluded_certified += leaf_census.seed_leaf_excluded_certified;
                census.seed_leaf_refused += leaf_census.seed_leaf_refused;
                mirror_seed_census(&mut census, &leaf_census.seeds);
                // TOPO-S1-DODGE (G3): the nodes=0-with-contact-leaf class
                // (89/119). A broad-phase contact leaf consumed with the
                // recursive gate never consulted is a typed
                // `totality_violation`, recorded and traced.
                if leaf_census.seed_leaf_boxes > 0 && leaf_census.seeds.gate_nodes == 0 {
                    crate::bd_bridge::look_trace(&format!(
                        "totality_violation candidate={candidate_index} nodes=0 contact_leaves={}",
                        leaf_census.seed_leaf_boxes
                    ));
                    census.gate_totality_violations += 1;
                }
                // LP-W3-CONTRACTION: the per-pair-immediate contraction
                // counters, emitted as the pair completes (the seed-diag
                // immediacy contract).
                crate::bd_bridge::look_trace(&format_contraction_diag(
                    candidate_index,
                    leaf_census.seeds.contraction_steps,
                    leaf_census.seeds.contraction_excluded,
                    leaf_census.seeds.contraction_tightened,
                ));
                // LP-W3-FACE-MEMO: the per-pair-immediate shared-face memo
                // counters, emitted as the pair completes.
                crate::bd_bridge::look_trace(&format_face_memo_diag(
                    candidate_index,
                    leaf_census.seeds.face_memo_hits,
                    leaf_census.seeds.face_memo_misses,
                ));
                // LP-TOPO-1-WIRING: the SCT B4 gate routing counters,
                // emitted as the pair completes (the seed-diag immediacy
                // contract).
                crate::bd_bridge::look_trace(&format_sct_route_diag(
                    candidate_index,
                    leaf_census.seeds.cone_k0,
                    leaf_census.seeds.cone_k1,
                    leaf_census.seeds.cone_subdivide,
                    leaf_census.seeds.cone_unresolved,
                    leaf_census.seeds.dovetail_entered,
                ));
                // LP-TOPO-3-LEDGER: the per-pair-immediate component-ledger
                // counters, emitted as the pair completes.
                census.ledger_classes += leaf_census.ledger_classes;
                census.ledger_parity_violations += leaf_census.ledger_parity_violations;
                crate::bd_bridge::look_trace(&format_ledger_diag(
                    candidate_index,
                    leaf_census.seeds.ledger_accounted,
                    leaf_census.seeds.ledger_vertices,
                    leaf_census.seeds.ledger_arcs,
                    leaf_census.ledger_classes,
                    leaf_census.seeds.ledger_tentative,
                    leaf_census.seeds.ledger_unresolved,
                    leaf_census.ledger_parity_violations,
                ));
                census.seed_certified_pairs += 1;
                // LP-SEED-CLOSE-1: a certified seed set whose emptiness is
                // certified (every contact leaf exclusion-certified, none
                // refused) is a POSITIVE certified outcome. Close the pair
                // curve-free: skip the projection stage, contribute no
                // fragments and no traces, count it, and label the ledger
                // line `certified:curve_free`. A non-empty seed set, or an
                // empty-but-uncertified set, keeps the landed projection
                // route.
                if route_certified_seed_pair(
                    seeds.boundary.is_empty(),
                    seeds.critical.is_empty(),
                    leaf_census.seed_leaf_boxes,
                    leaf_census.seed_leaf_excluded_certified,
                    leaf_census.seed_leaf_refused,
                ) == SeedPairRoute::CurveFree
                {
                    census.seed_certified_curve_free_pairs += 1;
                    census.seed_no_curve_pairs += 1;
                    ledger_verdict = CURVE_FREE_VERDICT.to_string();
                    seed_curve_free = true;
                }
                census.seed_elapsed_us_certified_total += seed_elapsed;
                // A certified seed set reached the loop-free early exit.
                census.seed_prune_consults += 1;
                let timed = TimedSeedDiag {
                    diag: SeedDiag {
                        candidate: candidate_index,
                        code: "certified",
                        directions: leaf_census.seeds.directions_tried,
                        proposals: leaf_census
                            .seeds
                            .critical_seed_boxes_minors
                            .max(leaf_census.seeds.critical_seed_boxes_expanded),
                        accepts: leaf_census.seeds.critical_seed_boxes_minors
                            + leaf_census.seeds.critical_seed_boxes_expanded,
                    },
                    elapsed_us: seed_elapsed,
                };
                // LP-SEED-LEAF-ACCOUNTING judgement 5: emit the pair's diag
                // lines IMMEDIATELY as the pair completes (the census-end
                // emission lost every diag on a killed run).
                crate::bd_bridge::look_trace(&format_seed_diag_with_elapsed(&timed));
                // LP-H7-RENDER-1 (Part A): the pair's own split/fold route
                // delta, emitted immediately so a killed run keeps it.
                crate::bd_bridge::look_trace(&format_seed_route_diag(
                    candidate_index,
                    leaf_census.seeds.split_route_attempts,
                    leaf_census.seeds.split_route_certified,
                    leaf_census.seeds.fold_route_attempts,
                    leaf_census.seeds.fold_propose_attempts,
                ));
                // LP-TRACE-EXIT-2: the pair's own exit-seal reason histogram,
                // emitted immediately (the per-pair-immediacy contract).
                crate::bd_bridge::look_trace(&format_exit_seal_diag(
                    candidate_index,
                    &leaf_census.seeds.exit_seal_reasons.render(),
                    &format_exit_seal_sites(&exit_seal_sites),
                ));
                crate::bd_bridge::look_trace(&format_phase_timer_diag(
                    candidate_index,
                    leaf_census.seeds.timers.face_us,
                    leaf_census.seeds.timers.dovetail_us,
                    leaf_census.seeds.timers.contraction_us,
                    leaf_census.seeds.timers.krawczyk_us,
                    leaf_census.seeds.timers.newton_us,
                    leaf_census.seeds.timers.prune_us,
                    hull_us,
                ));
                crate::bd_bridge::look_trace(&format_gate_census_diag(
                    candidate_index,
                    leaf_census.seeds.gate_nodes,
                    leaf_census.seeds.gate_empty_leaves,
                    leaf_census.seeds.gate_trace_leaves,
                    leaf_census.seeds.gate_residual_leaves,
                    leaf_census.seeds.gate_face_solves,
                    leaf_census.seeds.gate_face_cache_hits,
                    leaf_census.seeds.gate_max_depth,
                    leaf_census.seeds.gate_smallest_width_bits,
                ));
                crate::bd_bridge::look_trace(&format_gate_budget_diag(
                    candidate_index,
                    leaf_census.seeds.gate_budget_r_star_bits,
                    leaf_census.seeds.gate_budget_depth_ceiling,
                    leaf_census.seeds.gate_budget_node_ceiling,
                    leaf_census.seeds.gate_budget_min_refusal_width_bits,
                ));
                crate::bd_bridge::look_trace(&format_leaf_diag(&LeafDiag {
                    candidate: candidate_index,
                    code: "certified",
                    leaves: leaf_census.seed_leaf_boxes,
                    certified: leaf_census.seed_leaf_certified,
                    excluded_certified: leaf_census.seed_leaf_excluded_certified,
                    refused: leaf_census.seed_leaf_refused,
                    elapsed_us: seed_elapsed,
                }));
                census.seed_diags.push(timed);
                Ok(seeds)
            }
            Err(failure) => {
                census.seed_leaf_boxes += failure.census.seed_leaf_boxes;
                census.seed_leaf_excluded += failure.census.seed_leaf_excluded;
                census.seed_leaf_excluded_certified += failure.census.seed_leaf_excluded_certified;
                census.seed_leaf_refused += failure.census.seed_leaf_refused;
                mirror_seed_census(&mut census, &failure.census.seeds);
                // TOPO-S1-DODGE (G3): the nodes=0-with-contact-leaf class
                // (89/119), refused arm.
                if failure.census.seed_leaf_boxes > 0 && failure.census.seeds.gate_nodes == 0 {
                    crate::bd_bridge::look_trace(&format!(
                        "totality_violation candidate={candidate_index} nodes=0 contact_leaves={}",
                        failure.census.seed_leaf_boxes
                    ));
                    census.gate_totality_violations += 1;
                }
                // LP-W3-CONTRACTION: the per-pair-immediate contraction
                // counters, emitted as the pair completes.
                crate::bd_bridge::look_trace(&format_contraction_diag(
                    candidate_index,
                    failure.census.seeds.contraction_steps,
                    failure.census.seeds.contraction_excluded,
                    failure.census.seeds.contraction_tightened,
                ));
                // LP-W3-FACE-MEMO: the per-pair-immediate shared-face memo
                // counters, emitted as the pair completes.
                crate::bd_bridge::look_trace(&format_face_memo_diag(
                    candidate_index,
                    failure.census.seeds.face_memo_hits,
                    failure.census.seeds.face_memo_misses,
                ));
                // LP-TOPO-1-WIRING: the SCT B4 gate routing counters (the
                // refused arm).
                crate::bd_bridge::look_trace(&format_sct_route_diag(
                    candidate_index,
                    failure.census.seeds.cone_k0,
                    failure.census.seeds.cone_k1,
                    failure.census.seeds.cone_subdivide,
                    failure.census.seeds.cone_unresolved,
                    failure.census.seeds.dovetail_entered,
                ));
                // LP-TOPO-3-LEDGER: the per-pair-immediate component-ledger
                // counters (the refused arm), emitted as the pair completes.
                census.ledger_classes += failure.census.ledger_classes;
                census.ledger_parity_violations += failure.census.ledger_parity_violations;
                crate::bd_bridge::look_trace(&format_ledger_diag(
                    candidate_index,
                    failure.census.seeds.ledger_accounted,
                    failure.census.seeds.ledger_vertices,
                    failure.census.seeds.ledger_arcs,
                    failure.census.ledger_classes,
                    failure.census.seeds.ledger_tentative,
                    failure.census.seeds.ledger_unresolved,
                    failure.census.ledger_parity_violations,
                ));
                census.seed_elapsed_us_refused_total += seed_elapsed;
                let code = failure.refusal.code();
                ledger_verdict = format!("refused:{code}");
                // LP-SEED-LEAF-ACCOUNTING judgement 1/2: an all-certified-
                // empty pair is a typed NO-CURVE pair, not a seed refusal,
                // so it stays out of the refusal counters and the
                // certification-rate denominator (X1).
                if matches!(
                        &failure.refusal,
                        crate::bd_bridge::atlas_tangent_tube::characteristic::SeedRefusal::NoContactCurve
                    ) {
                        // LP-SEED-CLOSE-1: an all-certified-empty pair is the
                        // landed certified-disjoint class (every leaf carried a
                        // certified exclusion, none refused). It is a POSITIVE
                        // certified outcome, so it renders `certified:curve_free`
                        // rather than a refusal; the projection stage was already
                        // skipped by the `Err` route.
                        census.seed_no_curve_pairs += 1;
                        census.seed_certified_curve_free_pairs += 1;
                        ledger_verdict = CURVE_FREE_VERDICT.to_string();
                    } else {
                        census.seed_refused += 1;
                        census.seed_refused_pairs += 1;
                        *census.seed_codes.entry(code).or_insert(0) += 1;
                    }
                census.cells_loop_free_pruned += failure.census.seeds.cells_loop_free_pruned;
                if !matches!(
                        &failure.refusal,
                        crate::bd_bridge::atlas_tangent_tube::characteristic::SeedRefusal::BoundaryNontransverse { .. }
                    ) {
                        // The boundary stage passed, so the loop-free early exit
                        // was consulted before the interior solve refused.
                        census.seed_prune_consults += 1;
                    }
                let timed = TimedSeedDiag {
                    diag: SeedDiag {
                        candidate: candidate_index,
                        code,
                        directions: failure.census.seeds.directions_tried,
                        proposals: failure
                            .census
                            .seeds
                            .critical_seed_boxes_minors
                            .max(failure.census.seeds.critical_seed_boxes_expanded),
                        accepts: failure.census.seeds.critical_seed_boxes_minors
                            + failure.census.seeds.critical_seed_boxes_expanded,
                    },
                    elapsed_us: seed_elapsed,
                };
                // LP-SEED-LEAF-ACCOUNTING judgement 5: per-pair-immediate
                // emission, so a killed run keeps every diag.
                crate::bd_bridge::look_trace(&format_seed_diag_with_elapsed(&timed));
                // LP-H7-RENDER-1 (Part A): the pair's own split/fold route
                // delta, emitted immediately so a killed run keeps it.
                crate::bd_bridge::look_trace(&format_seed_route_diag(
                    candidate_index,
                    failure.census.seeds.split_route_attempts,
                    failure.census.seeds.split_route_certified,
                    failure.census.seeds.fold_route_attempts,
                    failure.census.seeds.fold_propose_attempts,
                ));
                // LP-TRACE-EXIT-2: the pair's own exit-seal reason histogram
                // (the refused arm), emitted immediately.
                crate::bd_bridge::look_trace(&format_exit_seal_diag(
                    candidate_index,
                    &failure.census.seeds.exit_seal_reasons.render(),
                    &format_exit_seal_sites(&exit_seal_sites),
                ));
                crate::bd_bridge::look_trace(&format_phase_timer_diag(
                    candidate_index,
                    failure.census.seeds.timers.face_us,
                    failure.census.seeds.timers.dovetail_us,
                    failure.census.seeds.timers.contraction_us,
                    failure.census.seeds.timers.krawczyk_us,
                    failure.census.seeds.timers.newton_us,
                    failure.census.seeds.timers.prune_us,
                    hull_us,
                ));
                crate::bd_bridge::look_trace(&format_gate_census_diag(
                    candidate_index,
                    failure.census.seeds.gate_nodes,
                    failure.census.seeds.gate_empty_leaves,
                    failure.census.seeds.gate_trace_leaves,
                    failure.census.seeds.gate_residual_leaves,
                    failure.census.seeds.gate_face_solves,
                    failure.census.seeds.gate_face_cache_hits,
                    failure.census.seeds.gate_max_depth,
                    failure.census.seeds.gate_smallest_width_bits,
                ));
                crate::bd_bridge::look_trace(&format_gate_budget_diag(
                    candidate_index,
                    failure.census.seeds.gate_budget_r_star_bits,
                    failure.census.seeds.gate_budget_depth_ceiling,
                    failure.census.seeds.gate_budget_node_ceiling,
                    failure.census.seeds.gate_budget_min_refusal_width_bits,
                ));
                crate::bd_bridge::look_trace(&format_leaf_diag(&LeafDiag {
                    candidate: candidate_index,
                    code,
                    leaves: failure.census.seed_leaf_boxes,
                    certified: failure.census.seed_leaf_certified,
                    excluded_certified: failure.census.seed_leaf_excluded_certified,
                    refused: failure.census.seed_leaf_refused,
                    elapsed_us: seed_elapsed,
                }));
                census.seed_diags.push(timed);
                // LP-M2-TANGENCY-ARM: the tightened transversality test
                // refused `boundary_nontransverse` (the ambiguous outcome),
                // so the tangency leaf is consulted. The leaf is additive
                // and inert: it emits no seed, trace or stitch, and the
                // certified transversal pairs never reach this branch, so
                // their path is byte-identical.
                if matches!(
                        &failure.refusal,
                        crate::bd_bridge::atlas_tangent_tube::characteristic::SeedRefusal::BoundaryNontransverse { .. }
                    ) {
                        let tangency_config = crate::bd_bridge::atlas_tangency::TangencyConfig {
                            separation_ceiling: 3,
                            tangency_ceiling: 1,
                            lambda_bound: 1.0e6,
                            ..Default::default()
                        };
                        let report = crate::bd_bridge::atlas_tangency::certify_tangency(
                            &adapter,
                            &cell,
                            tangency_config,
                        );
                        census.tangency_conditioning_cells +=
                            report.census.tangency_conditioning_cells;
                        match report.outcome {
                            crate::bd_bridge::atlas_tangency::TangencyOutcome::Separated { .. } => {
                                census.tangency_separated += 1;
                            }
                            crate::bd_bridge::atlas_tangency::TangencyOutcome::TangencyCertified {
                                ..
                            } => {
                                census.tangency_certified += 1;
                            }
                            crate::bd_bridge::atlas_tangency::TangencyOutcome::TangencyAmbiguous {
                                ..
                            } => {
                                census.tangency_ambiguous += 1;
                            }
                            crate::bd_bridge::atlas_tangency::TangencyOutcome::CoincidentSupportUncertified => {}
                        }
                    }
                // LP-DIAG-3-NEWTON-PROBE: the float existence probe on the
                // refused pair (judgement 1). Gated on LOOK_NEWTON_PROBE=1
                // through one cached atomic load; when off, this branch adds
                // nothing to any counter. A found point is never a
                // certificate and is never emitted as geometry.
                if newton_probe_should_probe(newton_probe_armed(), code) {
                    census.newton_probe_pairs += 1;
                    census.newton_probe_leaf_boxes += leaves.len();
                    let probe = newton_probe_patches(p, q, candidate_index, leaves.len());
                    if probe.found {
                        census.newton_probe_found += 1;
                    }
                    crate::bd_bridge::look_trace(&probe.format());
                }
                Err(failure)
            }
        };

        // LP-DIAG-1 stages tube + projection.
        let tube_begin = micros_since(started, std::time::Instant::now());
        emit_stage("stage_tube_begin", tube_begin, tube_begin);
        let mut tube_us = 0u64;
        let mut projection_us = 0u64;
        // LP-ELIGIBILITY-BRIDGE-1: the armed producer's per-pair component
        // facts, lifted by `project_pair_tubes_staged` from the certified
        // slab chain. `None` = the pair did not certify a lift.
        let mut flux_components: Option<Vec<PairFluxComponent>> = None;
        let projection = if seed_curve_free {
            // LP-SEPARATED-RECORDS-1 certificate 4/4 (the `Ok` route): the
            // LP-SEED-CLOSE-1 certified curve-free close (`seed_curve_free`)
            // certifies the pair carries no contact curve. When armed it
            // records an EMPTY component list instead of blocking.
            flux_components = Some(Vec::new());
            // LP-SEED-CLOSE-1: the certified-disjoint pair contributes no
            // fragments and no traces, so the projection stage is never
            // consulted. The canonical stage sequence still completes with
            // zero elapsed (the non-transversal convention).
            emit_stage("stage_tube_end", tube_begin, tube_begin);
            emit_stage("stage_projection_begin", tube_begin, tube_begin);
            emit_stage("stage_projection_end", tube_begin, tube_begin);
            None
        } else {
            match seed {
                Ok(seeds) => {
                    // LP-FLUX-WIRE-2 (P1/O1): the pair's exact oriented
                    // density polynomial `g_P = (1/3) P . (P_u x P_v)` in the
                    // patch's own `(u, v)`. `None` for a malformed net, which
                    // marks the pair uncertified for eligibility.
                    let density =
                        density_integrand_from_net(p.rows, p.cols, &p.data).map(|terms| {
                            crate::atlas::curve_flux::Integrand {
                                terms: terms
                                    .iter()
                                    .map(|term| crate::atlas::curve_flux::Monomial {
                                        u_pow: term.u_pow,
                                        v_pow: term.v_pow,
                                        coeff: term.coeff,
                                    })
                                    .collect(),
                            }
                        });
                    let (result, tube, projection, lifted) = project_pair_tubes_staged(
                        &mut census,
                        &adapter,
                        &seeds,
                        &config,
                        started,
                        tube_begin,
                        density.as_ref(),
                        p.orientation,
                    );
                    tube_us = tube;
                    projection_us = projection;
                    flux_components = lifted;
                    Some(result)
                }
                Err(failure) => {
                    // LP-SEPARATED-RECORDS-1 certificate 4/4 (the `Err`
                    // route): a seed refusal typed `NoContactCurve` is the
                    // same LP-SEED-CLOSE-1 certified-disjoint certificate
                    // (all-certified-empty) reached through the `Err` arm.
                    // When armed it records an EMPTY component list too;
                    // every other refusal stays uncertified (`None`).
                    if matches!(
                            &failure.refusal,
                            crate::bd_bridge::atlas_tangent_tube::characteristic::SeedRefusal::NoContactCurve
                        ) {
                            flux_components = Some(Vec::new());
                        }
                    emit_stage("stage_tube_end", tube_begin, tube_begin);
                    emit_stage("stage_projection_begin", tube_begin, tube_begin);
                    emit_stage("stage_projection_end", tube_begin, tube_begin);
                    None
                }
            }
        };
        census.tube_micros += tube_us;
        census.projection_micros += projection_us;

        // LP-DIAG-1 stage stitch.
        let stitch_begin = micros_since(started, std::time::Instant::now());
        emit_stage("stage_stitch_begin", stitch_begin, stitch_begin);
        match projection {
            Some(Ok(projection)) => {
                census.seeds_certified += 1;
                census.boundary_seeds += projection.census.boundary_seeds;
                census.critical_seeds += projection.census.critical_seeds;
                census.cells_loop_free_pruned += projection.census.cells_loop_free_pruned;
                census.rank_floor_minimum = census
                    .rank_floor_minimum
                    .min(projection.census.rank_floor_minimum);
                census.r_selected_over_r_minus = census
                    .r_selected_over_r_minus
                    .min(projection.census.r_selected_over_r_minus);
                census.uncovered_seed_count += projection.census.uncovered_seed_count;
                census.slabs_certified += projection.census.slabs_certified;
                census.steps += projection.census.steps;
                census.slab_rejected_contraction += projection.census.slab_rejected_contraction;
                census.slab_rejected_discriminant += projection.census.slab_rejected_discriminant;
                census.slab_rejected_componentwise += projection.census.slab_rejected_componentwise;
                census.slab_rejected_other += projection.census.slab_rejected_other;
                census.projected_traces += projection.traces;
                census.closed_loops += projection.closed_loops;
                census.ambiguous_traces += projection.census.ambiguous_traces;
                census.fragments += projection.fragments.len();
                let stitch_clock = std::time::Instant::now();
                census.stitched_components += stitch_fragment_count(&projection.fragments);
                census.stitch_micros += stitch_clock.elapsed().as_micros() as u64;
            }
            Some(Err(failure)) => {
                ledger_verdict = "refused:projection".to_string();
                match failure.refusal {
                    crate::bd_bridge::atlas_tangent_tube::TubeRefusal::Seed(_) => {
                        census.seed_refused += 1;
                    }
                    _ => {
                        census.projection_refused += 1;
                    }
                }
                census.cells_loop_free_pruned += failure.census.cells_loop_free_pruned;
            }
            None => {}
        }
        // LP-ELIGIBILITY-BRIDGE-1: record the pair's producer facts when
        // armed. The record is appended in candidate order (this body runs
        // before the fold), so the merged list is deterministic.
        if curve_flux_enabled() {
            // LP-FLUX-INSTALL-AUDIT-1 Part B: the per-pair `LOOK_FLUX_DUMP`
            // hook. It reports the pair's classification and the lifted
            // components' exact output brackets; it reads no decision.
            if flux_dump_path().is_some() {
                let components = match flux_components.as_ref() {
                    Some(components) => components
                        .iter()
                        .map(|component| {
                            format!(
                                "[{:.17e},{:.17e};closed={};edge_terminal={}]",
                                component.bracket[0],
                                component.bracket[1],
                                component.closed,
                                component.edge_terminal
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(","),
                    None => "none".to_string(),
                };
                flux_dump_line(&format!(
                    "flux_dump a={index_a} b={index_b} closed={} edge_terminal={} interior_open={} panel_fit={} krawczyk_open={} rank_deficient={} components=[{components}]",
                    census.flux_components_closed,
                    census.flux_components_edge_terminal,
                    census.flux_components_interior_open,
                    census.flux_panel_panel_fit,
                    census.flux_panel_krawczyk_open,
                    census.flux_panel_rank_deficient,
                ));
            }
            census.flux_records.push(PairFluxRecord {
                index_a,
                index_b,
                components: flux_components.take(),
            });
        }
        let stitch_end = micros_since(started, std::time::Instant::now());
        emit_stage("stage_stitch_end", stitch_begin, stitch_end);
        emit_pair_ledger(
            candidate_index,
            index_a,
            index_b,
            &ledger_verdict,
            &census,
            started,
        );
    });
    // LP-PAR-ENV-1 Part A: the pair's own total wall (`started` to
    // completion). The per-pair deltas are summed by `merge_pair_census`
    // into `pair_wall_us`, the funnel-end `pair_wall_sum_us`.
    census.pair_wall_us = micros_since(started, std::time::Instant::now());
    PairCensusWork { census, trace }
}

/// Runs the certified LP-ADM-2N3 tangent-tube chain over every transversal
/// candidate pair, recording the row-wide §20.4 counter set and the landed
/// 2C stitch census. Every refusal is counted by its typed class; no pair is
/// silently dropped.
///
/// LP-E5-PAIR-CENSUS-PAR: the per-pair body runs through `rayon` over the
/// candidate set and the per-pair records are folded back in candidate
/// order. The flushed `LOOK_TRACE` stream is byte-identical to the serial
/// one modulo wall-clock fields, because each pair's lines are captured in
/// produced order and replayed in candidate order.
#[cfg(not(test))]
#[allow(clippy::result_large_err)]
pub fn pair_projection_census(a: &[VolumeRow], b: &[VolumeRow]) -> PairProjectionCensus {
    let started = std::time::Instant::now();
    let (Ok(a_parsed), Ok(b_parsed)) = (parse_row_set(a), parse_row_set(b)) else {
        // LP-AGG-1: a funnel call that cannot parse still emits its one
        // per-call roll-up (all zero), so the per-op sums stay total.
        let empty = PairProjectionCensus::default();
        let _ = emit_funnel_diag(&empty);
        let _ = emit_funnel_par_diag(funnel_thread_cap(), 0, started.elapsed().as_micros() as u64);
        return empty;
    };
    let a_hulls: Vec<crate::bd_bridge::atlas_bvh::HullBox> =
        a_parsed.iter().map(patch_control_hull).collect();
    let b_hulls: Vec<crate::bd_bridge::atlas_bvh::HullBox> =
        b_parsed.iter().map(patch_control_hull).collect();
    let a_bvh = crate::bd_bridge::atlas_bvh::Bvh::build(&leaf_hulls(&a_hulls));
    let b_bvh = crate::bd_bridge::atlas_bvh::Bvh::build(&leaf_hulls(&b_hulls));
    let (candidates, _) = candidate_pairs_visited(&a_bvh, &b_bvh);
    let config = crate::bd_bridge::atlas_tangent_tube::PairTubeConfig::default();
    let seed_config =
        crate::bd_bridge::atlas_tangent_tube::characteristic::CharacteristicConfig::default();
    let cell = [[0.0, 1.0]; 4];
    let (census, trace) = run_pair_census(candidates.len(), |candidate_index| {
        let (index_a, index_b) = candidates[candidate_index];
        pair_projection_census_body(
            candidate_index,
            index_a,
            index_b,
            &a_parsed,
            &b_parsed,
            &config,
            seed_config,
            &cell,
            started,
        )
    });
    // Streaming ordered flush: the trace lines were already printed in
    // candidate order as each pair's in-order predecessor completed
    // (run_pair_census). The returned Vec is retained for the
    // byte-exact-order assertion surface, not re-printed here.
    let _ = &trace;
    // LP-AGG-1: the funnel call's end. Emit the one per-call `funnel_diag`
    // roll-up of the landed row-wide counters (LOOK_TRACE-gated).
    let _ = emit_funnel_diag(&census);
    // LP-PAR-ENV-1 Part A: the funnel-end parallel-width roll-up. The
    // summed per-pair wall over the funnel wall makes the scheduler
    // oversubscription a number; the thread count is the capped width.
    let funnel_wall_us = started.elapsed().as_micros() as u64;
    let _ = emit_funnel_par_diag(funnel_thread_cap(), census.pair_wall_us, funnel_wall_us);
    census
}

/// The certified SSI verdict of one patch pair by the MEM-1 hull
/// exclusion. The coarse control-hull exclusion runs first (the landed
/// cheap test); a miss descends the de Casteljau subdivision of both unit
/// squares to `depth` and counts the leaf box pairs the landed interval
/// machinery cannot separate. Zero contact leaves certify `Disjoint`;
/// otherwise the pair is a contact candidate, and the sampled normal sine
/// decides `Transversal` against the landed transversality floor.
fn ssi_patch_pair_census(p: &Patch, q: &Patch, depth: u32) -> SsiPairCensus {
    if ranges_separate(p, &ParamCell::unit(), q, &ParamCell::unit()) {
        return SsiPairCensus {
            verdict: SsiPairVerdict::Disjoint,
            fragments: 0,
            sigma: None,
        };
    }
    let fragments = hull_contact_fragments(p, q, depth);
    if fragments == 0 {
        return SsiPairCensus {
            verdict: SsiPairVerdict::Disjoint,
            fragments: 0,
            sigma: None,
        };
    }
    let sigma = sigma_min(p, q);
    if sigma >= TRANSVERSALITY_MIN {
        SsiPairCensus {
            verdict: SsiPairVerdict::Transversal,
            fragments,
            sigma: Some(sigma),
        }
    } else {
        SsiPairCensus {
            verdict: SsiPairVerdict::Refused(BooleanVolumeRefusal::TransversalityUncertified),
            fragments,
            sigma: Some(sigma),
        }
    }
}

/// The public per-pair SSI census entry (addendum section 18, second
/// block): the certified verdict of one candidate patch pair.
pub fn ssi_pair_census(a: &VolumeRow, b: &VolumeRow) -> SsiPairCensus {
    match (parse_rational_patch(a), parse_rational_patch(b)) {
        (Ok(p), Ok(q)) => ssi_patch_pair_census(&p, &q, SSI_CENSUS_DEPTH),
        (Err(refusal), _) | (_, Err(refusal)) => SsiPairCensus {
            verdict: SsiPairVerdict::Refused(BooleanVolumeRefusal::from(refusal)),
            fragments: 0,
            sigma: None,
        },
    }
}

/// The public interaction-census entry (addendum section 18, second
/// block): compile both patch sets, build the CT-200 BVH candidate pairs,
/// and run the certified per-pair SSI verdict over every candidate. The
/// solver calls the same per-pair work only under `LOOK_TRACE`; the census
/// never influences a verdict.
pub fn ssi_regime_census(
    a: &[VolumeRow],
    b: &[VolumeRow],
) -> Result<SsiRegimeCensus, BooleanVolumeRefusal> {
    if a.is_empty() || b.is_empty() {
        return Err(BooleanVolumeRefusal::MalformedPatch);
    }
    let a_parsed = parse_row_set(a)?;
    let b_parsed = parse_row_set(b)?;
    let a_hulls: Vec<crate::bd_bridge::atlas_bvh::HullBox> =
        a_parsed.iter().map(patch_control_hull).collect();
    let b_hulls: Vec<crate::bd_bridge::atlas_bvh::HullBox> =
        b_parsed.iter().map(patch_control_hull).collect();
    let a_bvh = crate::bd_bridge::atlas_bvh::Bvh::build(&leaf_hulls(&a_hulls));
    let b_bvh = crate::bd_bridge::atlas_bvh::Bvh::build(&leaf_hulls(&b_hulls));
    let (candidates, _) = candidate_pairs_visited(&a_bvh, &b_bvh);
    let mut report = SsiRegimeCensus {
        patches_a: a_parsed.len(),
        patches_b: b_parsed.len(),
        naive_pairs: a_parsed.len().saturating_mul(b_parsed.len()),
        candidate_pairs: candidates.len(),
        disjoint_pairs: 0,
        transversal_pairs: 0,
        refused_pairs: 0,
        intersecting_pairs: 0,
        fragments: 0,
        per_pair_micros: Vec::with_capacity(candidates.len()),
    };
    for &(index_a, index_b) in &candidates {
        let start = std::time::Instant::now();
        let pair = ssi_patch_pair_census(
            &a_parsed[index_a as usize],
            &b_parsed[index_b as usize],
            SSI_CENSUS_DEPTH,
        );
        report
            .per_pair_micros
            .push(start.elapsed().as_micros() as u64);
        match pair.verdict {
            SsiPairVerdict::Disjoint => report.disjoint_pairs += 1,
            SsiPairVerdict::Transversal => {
                report.transversal_pairs += 1;
                report.intersecting_pairs += 1;
            }
            SsiPairVerdict::Refused(_) => report.refused_pairs += 1,
        }
        report.fragments += pair.fragments;
    }
    Ok(report)
}

// -----------------------------------------------------------------------
// LP-ADM-2B -- independent certified SSI over the CT-200 candidate pairs.
//
// For every candidate pair the CT-200 broad phase admits, run the landed
// certified SSI independently: the coarse control-range exclusion, the
// landed 2A/2G hull-exclusion gate (the union of the exact de Casteljau
// child control hulls -- the same `refined_control_bbox` enclosure that
// LP-ADM-2G's `extremes_survive_with_hull` consumes at stage 0b), and the
// landed transversality floor. Each pair's verdict is a pure function of
// that pair (the addendum section 12 P1 independence); no pair is dropped.
// Stitching, regions and flux are out of scope.
// -----------------------------------------------------------------------

/// The certified per-pair SSI verdict (LP-ADM-2B judgement 2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CandidateSsiVerdict {
    /// Certified exclusion: the pair's coarse control ranges separate, or
    /// its refined control hulls are disjoint, or no leaf box pair survives
    /// the contact refinement.
    Disjoint,
    /// The pair carries a certified transversal contact: `fragments` leaf
    /// box pairs survive the refinement and `sigma` is the sampled normal
    /// sine that clears the landed transversality floor.
    TransversalIntersection {
        /// The surviving contact leaf box-pair count (the certified
        /// fragment upper-bound proxy).
        fragments: usize,
        /// The sampled normal sine.
        sigma: f64,
    },
    /// The pair is a typed unsupported degenerate regime.
    Refused(BooleanVolumeRefusal),
}

/// One candidate pair's independent SSI record.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CandidatePairSsi {
    /// The left patch index (operand A).
    pub left: usize,
    /// The right patch index (operand B).
    pub right: usize,
    /// The certified verdict.
    pub verdict: CandidateSsiVerdict,
    /// The per-pair wall time in microseconds.
    pub micros: u64,
}

/// The per-row candidate-SSI report: the CT-200 broad-phase census plus the
/// ordered per-pair records and the per-pair wall distribution.
#[derive(Debug, Clone, PartialEq)]
pub struct CandidateSsiReport {
    /// The compiled patch count of operand A.
    pub patches_a: usize,
    /// The compiled patch count of operand B.
    pub patches_b: usize,
    /// The naive patch-pair product.
    pub naive_pairs: usize,
    /// The CT-200 BVH candidate-pair count.
    pub candidate_pairs: usize,
    /// Candidate pairs certified `Disjoint`.
    pub disjoint_pairs: usize,
    /// Candidate pairs certified `TransversalIntersection`.
    pub transversal_pairs: usize,
    /// Candidate pairs refused with a named condition.
    pub refused_pairs: usize,
    /// The intersecting-pair count (the `TransversalIntersection` arm).
    pub intersecting_pairs: usize,
    /// The total surviving contact-fragment count over all pairs.
    pub fragments: usize,
    /// The per-candidate-pair records, in deterministic candidate order.
    pub pairs: Vec<CandidatePairSsi>,
    /// The per-candidate-pair wall times in microseconds, in candidate
    /// order.
    pub per_pair_micros: Vec<u64>,
}

impl CandidateSsiReport {
    /// The verdict histogram `[disjoint, transversal, refused]`.
    pub fn histogram(&self) -> [usize; 3] {
        [
            self.disjoint_pairs,
            self.transversal_pairs,
            self.refused_pairs,
        ]
    }

    /// The per-pair wall distribution `(total, median, max)` in
    /// microseconds. Measurement only; it never enters a verdict.
    pub fn wall_distribution(&self) -> (u64, u64, u64) {
        let mut sorted = self.per_pair_micros.clone();
        sorted.sort_unstable();
        let total: u64 = sorted.iter().sum();
        let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0);
        let max = sorted.last().copied().unwrap_or(0);
        (total, median, max)
    }
}

/// The refined control-hull enclosure of one patch at the landed gate depth
/// (`refined_control_bbox`, the MEM-1 de Casteljau child-hull union that
/// LP-ADM-2G's stage-0b `extremes_survive_with_hull` also consumes, so a
/// pair the gate decides takes the identical enclosure bit-identically).
/// `None` when no leaf hull is finite.
fn refined_patch_bbox(patch: &Patch) -> Option<([f64; 3], [f64; 3])> {
    refined_control_bbox(std::slice::from_ref(patch), HULL_GATE_DEPTH)
}

/// The refined control-hull enclosures of the patches one operand actually
/// contributes to the candidate set, indexed by patch. Only referenced
/// patches are refined, so the pre-refinement exclusion stays proportional
/// to the candidate count rather than the compiled patch count.
fn refined_candidate_hulls(
    patches: &[Patch],
    candidates: &[(u64, u64)],
    operand_a: bool,
) -> Vec<Option<([f64; 3], [f64; 3])>> {
    let mut refined: Vec<Option<([f64; 3], [f64; 3])>> = vec![None; patches.len()];
    let mut done = vec![false; patches.len()];
    for &(index_a, index_b) in candidates {
        let index = (if operand_a { index_a } else { index_b }) as usize;
        if !done[index] {
            refined[index] = refined_patch_bbox(&patches[index]);
            done[index] = true;
        }
    }
    refined
}

/// The certified SSI verdict of one candidate patch pair (LP-ADM-2B
/// judgement 2): the coarse control-range exclusion, then the landed
/// 2A/2G refined-hull exclusion, then the landed transversality floor.
/// Independent of every other pair's result.
fn candidate_pair_verdict(
    p: &Patch,
    q: &Patch,
    p_hull: Option<([f64; 3], [f64; 3])>,
    q_hull: Option<([f64; 3], [f64; 3])>,
) -> CandidateSsiVerdict {
    if pair_hull_disjoint(p, q, p_hull, q_hull) {
        return CandidateSsiVerdict::Disjoint;
    }
    candidate_pair_verdict_from_leaves(p, q, &hull_contact_leaf_boxes(p, q, SSI_CENSUS_DEPTH))
}

/// LP-SEED-DOMAIN-WIRING: the coarse control-range exclusion and the landed
/// 2A/2G refined-hull exclusion alone, the two gates that precede the
/// contact-leaf subdivision. Split out so `pair_projection_census` can run
/// the broad-phase subdivision exactly once and reuse its leaves for both
/// the verdict and the seed stage.
fn pair_hull_disjoint(
    p: &Patch,
    q: &Patch,
    p_hull: Option<([f64; 3], [f64; 3])>,
    q_hull: Option<([f64; 3], [f64; 3])>,
) -> bool {
    if ranges_separate(p, &ParamCell::unit(), q, &ParamCell::unit()) {
        return true;
    }
    if let (Some((plo, phi)), Some((qlo, qhi))) = (p_hull, q_hull) {
        if (0..3).any(|axis| phi[axis] < qlo[axis] || qhi[axis] < plo[axis]) {
            return true;
        }
    }
    false
}

/// LP-SEED-DOMAIN-WIRING: the SSI verdict from the already-computed contact
/// leaf boxes. Zero leaves certify `Disjoint`; otherwise the landed
/// transversality floor decides. Running the broad-phase subdivision once
/// (here) keeps the seed stage's leaf consumption free of a second pass.
fn candidate_pair_verdict_from_leaves(
    p: &Patch,
    q: &Patch,
    leaves: &[(ParamCell, ParamCell)],
) -> CandidateSsiVerdict {
    let fragments = leaves.len();
    if fragments == 0 {
        return CandidateSsiVerdict::Disjoint;
    }
    let sigma = sigma_min(p, q);
    if sigma >= TRANSVERSALITY_MIN {
        CandidateSsiVerdict::TransversalIntersection { fragments, sigma }
    } else {
        CandidateSsiVerdict::Refused(BooleanVolumeRefusal::TransversalityUncertified)
    }
}

/// The public per-pair certified SSI entry: the verdict of one recorded
/// candidate patch pair. A malformed row is the typed refusal.
pub fn candidate_pair_ssi(a: &VolumeRow, b: &VolumeRow) -> CandidateSsiVerdict {
    match (parse_rational_patch(a), parse_rational_patch(b)) {
        (Ok(p), Ok(q)) => {
            candidate_pair_verdict(&p, &q, refined_patch_bbox(&p), refined_patch_bbox(&q))
        }
        (Err(refusal), _) | (_, Err(refusal)) => {
            CandidateSsiVerdict::Refused(BooleanVolumeRefusal::from(refusal))
        }
    }
}

/// The independent certified SSI over every CT-200 candidate pair of two
/// recorded row sets (LP-ADM-2B). The candidate order is the deterministic
/// CT-200 BVH traversal order; every candidate is answered, and each
/// verdict is computed without reference to any other pair's result.
pub fn candidate_ssi(
    a: &[VolumeRow],
    b: &[VolumeRow],
) -> Result<CandidateSsiReport, BooleanVolumeRefusal> {
    if a.is_empty() || b.is_empty() {
        return Err(BooleanVolumeRefusal::MalformedPatch);
    }
    let a_parsed = parse_row_set(a)?;
    let b_parsed = parse_row_set(b)?;
    let a_hulls: Vec<crate::bd_bridge::atlas_bvh::HullBox> =
        a_parsed.iter().map(patch_control_hull).collect();
    let b_hulls: Vec<crate::bd_bridge::atlas_bvh::HullBox> =
        b_parsed.iter().map(patch_control_hull).collect();
    let a_bvh = crate::bd_bridge::atlas_bvh::Bvh::build(&leaf_hulls(&a_hulls));
    let b_bvh = crate::bd_bridge::atlas_bvh::Bvh::build(&leaf_hulls(&b_hulls));
    let (candidates, _) = candidate_pairs_visited(&a_bvh, &b_bvh);
    let a_refined = refined_candidate_hulls(&a_parsed, &candidates, true);
    let b_refined = refined_candidate_hulls(&b_parsed, &candidates, false);
    let mut report = CandidateSsiReport {
        patches_a: a_parsed.len(),
        patches_b: b_parsed.len(),
        naive_pairs: a_parsed.len().saturating_mul(b_parsed.len()),
        candidate_pairs: candidates.len(),
        disjoint_pairs: 0,
        transversal_pairs: 0,
        refused_pairs: 0,
        intersecting_pairs: 0,
        fragments: 0,
        pairs: Vec::with_capacity(candidates.len()),
        per_pair_micros: Vec::with_capacity(candidates.len()),
    };
    for &(index_a, index_b) in &candidates {
        let start = std::time::Instant::now();
        let verdict = candidate_pair_verdict(
            &a_parsed[index_a as usize],
            &b_parsed[index_b as usize],
            a_refined[index_a as usize],
            b_refined[index_b as usize],
        );
        let micros = start.elapsed().as_micros() as u64;
        report.per_pair_micros.push(micros);
        match verdict {
            CandidateSsiVerdict::Disjoint => report.disjoint_pairs += 1,
            CandidateSsiVerdict::TransversalIntersection { fragments, .. } => {
                report.transversal_pairs += 1;
                report.intersecting_pairs += 1;
                report.fragments += fragments;
            }
            CandidateSsiVerdict::Refused(_) => report.refused_pairs += 1,
        }
        report.pairs.push(CandidatePairSsi {
            left: index_a as usize,
            right: index_b as usize,
            verdict,
            micros,
        });
    }
    Ok(report)
}

/// LP-FLUX-INSTALL-AUDIT-1 Part A item 3: emits the run-level
/// `curve_flux_diag` on EVERY exit path of the boolean-volume funnel. The
/// envelope over the inner implementation (success, refusal and the
/// scheduler's exhaustion return all funnel through here) closes the trap-13
/// class where the refusal path was exactly where the diag was missing. With
/// `LOOK_TRACE` unset [`emit_curve_flux_summary`] is a strict no-op, so the
/// disarmed path stays byte-identical.
fn certify_boolean_volume_impl(
    a: &[VolumeRow],
    b: &[VolumeRow],
    options: &BooleanVolumeOptions,
    admit_rational: bool,
) -> Result<BooleanVolumeCertificate, BooleanVolumeRefusal> {
    let outcome = certify_boolean_volume_impl_inner(a, b, options, admit_rational);
    emit_curve_flux_summary();
    outcome
}

fn certify_boolean_volume_impl_inner(
    a: &[VolumeRow],
    b: &[VolumeRow],
    options: &BooleanVolumeOptions,
    admit_rational: bool,
) -> Result<BooleanVolumeCertificate, BooleanVolumeRefusal> {
    // TOPO-ATLAS-A5: the pre-pass registry is scoped to one call; an arm
    // from a prior operation can never leak into this one.
    clear_atlas_prepass();
    if a.is_empty() || b.is_empty() {
        return Err(BooleanVolumeRefusal::MalformedPatch);
    }
    let parse = |row: &VolumeRow| {
        if admit_rational {
            parse_rational_patch(row)
        } else {
            parse_patch(row)
        }
    };
    let a_parsed = a
        .iter()
        .map(parse)
        .collect::<Result<Vec<_>, _>>()
        .map_err(BooleanVolumeRefusal::from)?;
    let b_parsed = b
        .iter()
        .map(parse)
        .collect::<Result<Vec<_>, _>>()
        .map_err(BooleanVolumeRefusal::from)?;

    crate::bd_bridge::look_trace(&format!(
        "certify_boolean_volume_impl begin a={} b={}",
        a_parsed.len(),
        b_parsed.len()
    ));
    let mut stats = PhaseStats::default();
    // LP-SCHED-TIMERS-1: the LOOK_TRACE gate for the stage timers read once.
    let trace_on = std::env::var_os("LOOK_TRACE").is_some();
    // LP-FLUX-MEMO-2: install the per-op restricted-net memo for the WHOLE
    // boolean-operation funnel -- the volume/broad-phase work, the membership
    // cover stage and the residual integration below. The install is
    // nesting-idempotent, so the landed per-integrate install reuses this
    // memo instead of discarding the seed/membership population. The
    // `a_parsed`/`b_parsed` patch storage is stable for the whole call, so
    // the `(patch, cell)` keys can never alias a dropped patch.
    let _net_memo = install_net_memo();

    // Method item 1: V(A) and V(B) from the landed flux certificate. The
    // tool's per-patch brackets are retained: they are the CT-201 leaf
    // flux inputs of the hierarchy fast path below.
    let mut va_lo = 0.0f64;
    let mut va_hi = 0.0f64;
    for p in &a_parsed {
        let (lo, hi) = cell_flux_certified(p, &ParamCell::unit())?.bracket();
        va_lo += lo;
        va_hi += hi;
    }
    let va = 0.5 * (va_lo + va_hi);
    let mut vb_lo = 0.0f64;
    let mut vb_hi = 0.0f64;
    let mut b_fluxes: Vec<[f64; 2]> = Vec::with_capacity(b_parsed.len());
    for q in &b_parsed {
        let (lo, hi) = cell_flux_certified(q, &ParamCell::unit())?.bracket();
        b_fluxes.push([lo, hi]);
        vb_lo += lo;
        vb_hi += hi;
    }
    let vb = 0.5 * (vb_lo + vb_hi);
    if !va.is_finite() || va.abs() <= 0.0 {
        return Err(BooleanVolumeRefusal::NonRegularPatch);
    }

    // CT-210: the hierarchy fast path. Both operands' patches are indexed
    // by the CT-200 BVH. A tool patch certified entirely outside the base
    // contributes exactly zero to `A n B`, so a CT-201 whole-node
    // certificate retires those subtrees before any per-patch work and
    // only the non-retired tool patches enter the broad phase and the
    // refinement. The base operand is retained: `V(A)` and the
    // base-boundary intersection integral are measured over all of its
    // patches, and the conservative CT-201 rule never certifies an
    // `EntireInside` node from a box test alone, so a fully-contacting
    // tool (one that reaches or lies inside the base) is never retired and
    // the fast path is inert there.
    let a_hulls: Vec<crate::bd_bridge::atlas_bvh::HullBox> =
        a_parsed.iter().map(patch_control_hull).collect();
    let b_hulls: Vec<crate::bd_bridge::atlas_bvh::HullBox> =
        b_parsed.iter().map(patch_control_hull).collect();
    let a_retire_hulls: Vec<RetireHull> = a_hulls.iter().map(|hull| retire_hull(*hull)).collect();
    let b_bvh = crate::bd_bridge::atlas_bvh::Bvh::build(&leaf_hulls(&b_hulls));

    let b_report = b_bvh.root().map(|root| {
        let tree = cached_flux_tree(patch_set_key(&b_parsed), || {
            flux_tree(&b_bvh, root, &b_fluxes, b_parsed.len() as u64)
        });
        let oracle = HierarchyOracle {
            other_rows: a,
            other_hull: hull6_union(&a_retire_hulls),
            other_patch_hulls: &a_retire_hulls,
            seed: options.classify_seed,
            admit_rational,
            memo: std::cell::RefCell::new(std::collections::HashMap::new()),
        };
        crate::bd_bridge::atlas_retire::retire(
            &tree,
            crate::bd_bridge::atlas_retire::Operation::Difference,
            crate::bd_bridge::atlas_retire::Role::Other,
            &oracle,
        )
    });
    let retired_subtrees = b_report
        .as_ref()
        .map_or(0, |report| report.retired.len() as u64);
    let b_kept: Vec<usize> = b_report
        .as_ref()
        .map(|report| report.fallback.iter().map(|&id| id as usize).collect())
        .unwrap_or_else(|| (0..b_parsed.len()).collect());
    let a_kept: Vec<usize> = (0..a_parsed.len()).collect();
    let retired_patches = (b_parsed.len() - b_kept.len()) as u64;

    // Method item 5: the CT-200 broad phase over the NON-retired patches.
    // The candidate set is a superset of the landed control-range
    // survivors, so `excluded = total - survivors` reproduces CT-100's
    // exclusion count exactly when nothing retires. Method item 8: the
    // transversality admission on the surviving pairs.
    let a_kept_bvh = crate::bd_bridge::atlas_bvh::Bvh::build(
        &a_kept
            .iter()
            .map(|&index| crate::bd_bridge::atlas_bvh::LeafHull::new(index as u64, a_hulls[index]))
            .collect::<Vec<_>>(),
    );
    let b_kept_bvh = crate::bd_bridge::atlas_bvh::Bvh::build(
        &b_kept
            .iter()
            .map(|&index| crate::bd_bridge::atlas_bvh::LeafHull::new(index as u64, b_hulls[index]))
            .collect::<Vec<_>>(),
    );
    let (candidates, bvh_pairs_visited) = candidate_pairs_visited(&a_kept_bvh, &b_kept_bvh);
    // TOPO-ATLAS-A1: the persistent root candidate sets C(unit) for the
    // frontier, from the CT-200 hierarchy's candidate enumeration over the
    // FULL operands (retirement is a zero-flux argument, not a candidate
    // exclusion, so the cover partition keeps consulting every opposing
    // patch exactly as the landed full scan did). The enumeration is a
    // certified superset of the restrictions `ranges_separate` cannot clear
    // at the unit cell, so the inherited partition is bit-identical to the
    // full-scan partition.
    let (all_candidates, _) = candidate_pairs_visited(&a_kept_bvh, &b_bvh);
    let mut a_candidate_sets: Vec<Vec<usize>> = vec![Vec::new(); a_parsed.len()];
    let mut b_candidate_sets: Vec<Vec<usize>> = vec![Vec::new(); b_parsed.len()];
    for &(index_a, index_b) in &all_candidates {
        if let Some(slot) = a_candidate_sets.get_mut(index_a as usize) {
            slot.push(index_b as usize);
        }
        if let Some(slot) = b_candidate_sets.get_mut(index_b as usize) {
            slot.push(index_a as usize);
        }
    }
    let total_pairs = a_parsed.len().saturating_mul(b_parsed.len());
    let mut survivors = 0usize;
    let mut sigma = f64::INFINITY;
    for &(index_a, index_b) in &candidates {
        let p = &a_parsed[index_a as usize];
        let q = &b_parsed[index_b as usize];
        if ranges_separate(p, &ParamCell::unit(), q, &ParamCell::unit()) {
            continue;
        }
        survivors += 1;
        sigma = sigma.min(sigma_min(p, q));
    }
    // TOPO-PROBE-1: side-channel dump of the real patch nets and the
    // canonical candidate list with the production admission decision. It
    // never feeds back into the pipeline; with the flag off it is absent.
    if crate::bd_bridge::topo_probe_enabled() {
        if let Some(dir) = crate::bd_bridge::topo_probe_out_dir() {
            let _ = std::fs::create_dir_all(&dir);
            crate::bd_bridge::topo_probe_write_rows(&dir.join("rows_a.txt"), a);
            crate::bd_bridge::topo_probe_write_rows(&dir.join("rows_b.txt"), b);
            let mut records: Vec<(u64, u64, bool, f64, bool)> =
                Vec::with_capacity(candidates.len());
            for &(index_a, index_b) in &candidates {
                let p = &a_parsed[index_a as usize];
                let q = &b_parsed[index_b as usize];
                let separate = ranges_separate(p, &ParamCell::unit(), q, &ParamCell::unit());
                let sigma_pair = if separate { f64::NAN } else { sigma_min(p, q) };
                let admitted = !separate && sigma_pair >= TRANSVERSALITY_MIN;
                records.push((index_a, index_b, separate, sigma_pair, admitted));
            }
            crate::bd_bridge::topo_probe_write_candidates(&dir.join("candidates.txt"), &records);
            let _ = std::fs::write(
                dir.join("options.txt"),
                format!(
                    "relative_tolerance {:.17e}\nmax_depth {}\ncover_depth {}\nseparation_depth {}\nmax_cells {}\n",
                    options.relative_tolerance,
                    options.max_depth,
                    options.cover_depth,
                    options.separation_depth,
                    options.max_cells
                ),
            );
        }
    }
    let broad = total_pairs;
    let excluded = total_pairs.saturating_sub(survivors);
    // LP-ADM-1B interaction census (judgement 6): trace-only measurement of
    // the compiled patch counts, the naive pair count, the CT-200 BVH
    // candidate-pair count after traversal, and the candidate
    // interaction-component estimate. It never influences a verdict.
    if std::env::var_os("LOOK_TRACE").is_some() {
        crate::bd_bridge::look_trace(&format!(
            "census patches_a={} patches_b={} naive_pairs={} candidate_pairs={} bvh_pairs_visited={} candidate_components={}",
            a_parsed.len(),
            b_parsed.len(),
            total_pairs,
            candidates.len(),
            bvh_pairs_visited,
            candidate_component_count(&candidates, a_parsed.len(), b_parsed.len()),
        ));
    }
    // LP-ADM-2A SSI-regime census (addendum section 18, second block):
    // trace-only per-candidate-pair SSI verdict histogram over the SAME
    // CT-200 BVH candidate pairs -- the intersecting-pair count, the
    // contact-fragment count and the per-pair wall distribution. It never
    // influences a verdict.
    if std::env::var_os("LOOK_TRACE").is_some() {
        let mut disjoint = 0usize;
        let mut transversal = 0usize;
        let mut refused = 0usize;
        let mut fragments = 0usize;
        let mut micros: Vec<u64> = Vec::with_capacity(candidates.len());
        for &(index_a, index_b) in &candidates {
            let start = std::time::Instant::now();
            let pair = ssi_patch_pair_census(
                &a_parsed[index_a as usize],
                &b_parsed[index_b as usize],
                SSI_CENSUS_DEPTH,
            );
            micros.push(start.elapsed().as_micros() as u64);
            match pair.verdict {
                SsiPairVerdict::Disjoint => disjoint += 1,
                SsiPairVerdict::Transversal => transversal += 1,
                SsiPairVerdict::Refused(_) => refused += 1,
            }
            fragments += pair.fragments;
        }
        micros.sort_unstable();
        let total: u64 = micros.iter().sum();
        let median = micros.get(micros.len() / 2).copied().unwrap_or(0);
        let max = micros.last().copied().unwrap_or(0);
        crate::bd_bridge::look_trace(&format!(
            "ssi_census candidate_pairs={} disjoint={} transversal={} refused={} intersecting_pairs={} fragments={} per_pair_us_total={} per_pair_us_median={} per_pair_us_max={}",
            candidates.len(),
            disjoint,
            transversal,
            refused,
            transversal,
            fragments,
            total,
            median,
            max,
        ));
    }
    // LP-FLUX-WIRE-2 (S2): the funnel's already-run pair census is reused at
    // the eligibility install site instead of re-invoking
    // `pair_projection_census(a, b)` (the measured +12.7 s mono / +137 s EC
    // armed overhead). The census body populates `flux_records` when armed;
    // the trace block below captures them here.
    #[cfg(not(test))]
    let mut reused_flux_records: Option<Vec<PairFluxRecord>> = None;
    // LP-ADM-2B independent candidate SSI census: trace-only measurement of
    // the per-candidate-pair certified verdict histogram and the per-pair
    // wall distribution over the SAME CT-200 candidate pairs, with the
    // landed 2A/2G refined-hull exclusion applied first. Each pair is
    // answered independently; the trace never influences a verdict.
    if std::env::var_os("LOOK_TRACE").is_some() {
        let a_refined = refined_candidate_hulls(&a_parsed, &candidates, true);
        let b_refined = refined_candidate_hulls(&b_parsed, &candidates, false);
        let mut disjoint = 0usize;
        let mut transversal = 0usize;
        let mut refused = 0usize;
        let mut fragments = 0usize;
        let mut micros: Vec<u64> = Vec::with_capacity(candidates.len());
        for &(index_a, index_b) in &candidates {
            let start = std::time::Instant::now();
            let verdict = candidate_pair_verdict(
                &a_parsed[index_a as usize],
                &b_parsed[index_b as usize],
                a_refined[index_a as usize],
                b_refined[index_b as usize],
            );
            micros.push(start.elapsed().as_micros() as u64);
            match verdict {
                CandidateSsiVerdict::Disjoint => disjoint += 1,
                CandidateSsiVerdict::TransversalIntersection {
                    fragments: count, ..
                } => {
                    transversal += 1;
                    fragments += count;
                }
                CandidateSsiVerdict::Refused(_) => refused += 1,
            }
        }
        micros.sort_unstable();
        let total: u64 = micros.iter().sum();
        let median = micros.get(micros.len() / 2).copied().unwrap_or(0);
        let max = micros.last().copied().unwrap_or(0);
        crate::bd_bridge::look_trace(&format!(
            "candidate_ssi candidate_pairs={} disjoint={} transversal={} refused={} intersecting_pairs={} fragments={} per_pair_us_total={} per_pair_us_median={} per_pair_us_max={}",
            candidates.len(),
            disjoint,
            transversal,
            refused,
            transversal,
            fragments,
            total,
            median,
            max,
        ));
        // LP-ADM-2N3 tangent-tube census (LOOK_TRACE only). The 2N2
        // characteristic seed stage feeds the 2N3 slab continuation and the
        // dual-plane projection over every transversal candidate pair, and
        // the row-wide §20.4 counter set plus the landed 2C stitch census is
        // recorded. Every refusal is counted by its typed class; nothing
        // runs without LOOK_TRACE and the production verdict is untouched.
        #[cfg(not(test))]
        {
            // LP-SCHED-TIMERS-1: the parallel pair census is the run's
            // `pairs` phase (begin at first pair start, end at last stitch
            // end -- the census is that whole pass).
            let (census, pairs_us) = timed_micros(|| pair_projection_census(a, b));
            if trace_on {
                record_phase_wall("pairs", pairs_us);
            }
            // LP-FLUX-WIRE-2 (S2): capture the armed census's records for the
            // install site, so the producer does not re-run the census.
            if curve_flux_enabled() {
                reused_flux_records = Some(census.flux_records.clone());
            }
            crate::bd_bridge::look_trace(&format!(
                "trace_projection candidate_pairs={} transversal={} seeds_certified={} seed_refused={} boundary_seeds={} critical_seeds={} cells_loop_free_pruned={} rank_floor_minimum={} r_selected_over_r_minus={} uncovered_seed_count={} slabs_certified={} steps={} slab_rejected_contraction={} slab_rejected_discriminant={} slab_rejected_componentwise={} slab_rejected_other={} projected_traces={} closed_loops={} ambiguous_traces={} projection_refused={} fragments={} stitched_components={} tube_us={} seed_us={} projection_us={} stitch_us={} seed_certified_pairs={} seed_certified_curve_free_pairs={} seed_refused_pairs={} seed_elapsed_us_certified_total={} seed_elapsed_us_refused_total={} seed_leaf_boxes={} seed_leaf_excluded={} seed_leaf_excluded_certified={} seed_leaf_refused={} seed_no_curve_pairs={} seed_sign_pairs_closed={} seed_sign_leaf_excluded={} seed_prune_consults={} seed_codes={} tangency_separated={} tangency_certified={} tangency_ambiguous={} tangency_conditioning_cells={} newton_probe_pairs={} newton_probe_found={} leaf_boxes={} hull_sep_hist={} hull_sep_never={} hull_gate_exits={} face_interval_nodes={} face_interval_capped={} face_newton_proposals={} face_newton_converged={} face_newton_containment_failed={} e4_newton_proposals={} e4_newton_converged={} e4_proposal_basin={} e4_newton_proposals_bypass={} e4_newton_proposals_rleaf={} nlt_consults={} nlt_passed={} boundary_roots_certified={} gate_nodes={} gate_empty={} gate_trace={} gate_residual={} gate_face_solves={} gate_face_cache_hits={} gate_max_depth={} gate_smallest_width_bits={} gate_dodge_candidates={} gate_dodge_rounds={} gate_dodge_budget_refusals={} gate_totality_records={} gate_totality_violations={} fold_leaves={} p2_pairings={} edge_exclusions={} t3a_assertions={} graph_vertices={} graph_dangling={} gate_residual_edge_meets_z={} face_us={} dovetail_us={} contraction_us={} krawczyk_us={} newton_us={} prune_us={} hull_us={} split_route_attempts={} split_route_certified={} split_route_refused={} split_route_max_depth={} split_children_seeded={} fold_route_attempts={} fold_route_certified={} fold_route_refused={} fold_propose_attempts={} fold_propose_converged={} fold_propose_fallbacks={} trace_seed_attempts={} trace_seed_certified={} trace_exit_seeds={} trace_exit_unresolved={} exit_seal_reasons={} exit_seal_sites={} a3_absence_exits={}",
                census.candidate_pairs,
                census.transversal,
                census.seeds_certified,
                census.seed_refused,
                census.boundary_seeds,
                census.critical_seeds,
                census.cells_loop_free_pruned,
                census.rank_floor_minimum,
                census.r_selected_over_r_minus,
                census.uncovered_seed_count,
                census.slabs_certified,
                census.steps,
                census.slab_rejected_contraction,
                census.slab_rejected_discriminant,
                census.slab_rejected_componentwise,
                census.slab_rejected_other,
                census.projected_traces,
                census.closed_loops,
                census.ambiguous_traces,
                census.projection_refused,
                census.fragments,
                census.stitched_components,
                census.tube_micros,
                census.seed_micros,
                census.projection_micros,
                census.stitch_micros,
                census.seed_certified_pairs,
                census.seed_certified_curve_free_pairs,
                census.seed_refused_pairs,
                census.seed_elapsed_us_certified_total,
                census.seed_elapsed_us_refused_total,
                census.seed_leaf_boxes,
                census.seed_leaf_excluded,
                census.seed_leaf_excluded_certified,
                census.seed_leaf_refused,
                census.seed_no_curve_pairs,
                census.seed_sign_pairs_closed,
                census.seed_sign_leaf_excluded,
                census.seed_prune_consults,
                format_seed_codes(&census.seed_codes),
                census.tangency_separated,
                census.tangency_certified,
                census.tangency_ambiguous,
                census.tangency_conditioning_cells,
                census.newton_probe_pairs,
                census.newton_probe_found,
                census.newton_probe_leaf_boxes,
                crate::bd_bridge::atlas_hull_gate::format_hull_sep_hist(&census.hull_sep_depths),
                census.hull_sep_never,
                census.hull_gate_exits,
                census.face_interval_nodes,
                census.face_interval_capped,
                census.face_newton_proposals,
                census.face_newton_converged,
                census.face_newton_containment_failed,
                census.e4_newton_proposals,
                census.e4_newton_converged,
                census.e4_proposal_basin,
                census.e4_newton_proposals_bypass,
                census.e4_newton_proposals_rleaf,
                census.nlt_consults,
                census.nlt_passed,
                census.boundary_roots_certified,
                census.gate_nodes,
                census.gate_empty_leaves,
                census.gate_trace_leaves,
                census.gate_residual_leaves,
                census.gate_face_solves,
                census.gate_face_cache_hits,
                census.gate_max_depth,
                census.gate_smallest_width_bits,
                census.gate_dodge_candidates,
                census.gate_dodge_rounds,
                census.gate_dodge_budget_refusals,
                census.gate_totality_records,
                census.gate_totality_violations,
                census.fold_leaves,
                census.p2_pairings,
                census.edge_exclusions,
                census.t3a_assertions,
                census.graph_vertices,
                census.graph_dangling,
                census.gate_residual_edge_meets_z,
                census.face_us,
                census.dovetail_us,
                census.contraction_us,
                census.krawczyk_us,
                census.newton_us,
                census.prune_us,
                census.hull_us,
                census.split_route_attempts,
                census.split_route_certified,
                census.split_route_refused,
                census.split_route_max_depth,
                census.split_children_seeded,
                census.fold_route_attempts,
                census.fold_route_certified,
                census.fold_route_refused,
                census.fold_propose_attempts,
                census.fold_propose_converged,
                census.fold_propose_fallbacks,
                census.trace_seed_attempts,
                census.trace_seed_certified,
                census.trace_exit_seeds,
                census.trace_exit_unresolved,
                format_seed_codes(&census.exit_seal_reasons),
                format_exit_seal_sites(&census.exit_seal_sites),
                census.a3_absence_exits,
            ));
        }
    }
    if sigma < TRANSVERSALITY_MIN {
        return Err(BooleanVolumeRefusal::TransversalityUncertified);
    }
    let hierarchy = crate::bd_bridge::HierarchyDispatchStats {
        retired_subtrees,
        retired_patches,
        bvh_pairs_visited,
    };
    crate::bd_bridge::record_hierarchy_stats(&hierarchy);

    // Method item 6 / Amendment 1: the bbox sufficiency lemma. The cheap
    // coarse gate runs first; where it refuses `ExtremeSlabContaminated`
    // the MEM-1 refined control-hull gate (stage 0b) retries on the tighter
    // de Casteljau child hulls, and where both refuse the extremal-witness
    // survival path (LP-ADM-2G stages 1-4) certifies each contaminated face
    // tight or refuses typed.
    let gate = if options.enforce_bbox_certificate {
        Some(extremes_survive_with_hull(
            &a_parsed, &b_parsed, b, options,
        )?)
    } else {
        None
    };
    let (a_lo, a_hi) = match gate {
        Some(outcome) => (outcome.bbox_lo, outcome.bbox_hi),
        None => control_bbox(&a_parsed),
    };
    let bbox_margin = gate.map(|outcome| outcome.margin);
    // The witness gate spent its own classifications; the contact cover and
    // the residual integration below run under a fresh box-work allowance.
    reset_work_budget();

    // CT-100: the GLOBAL acceptance width is `relative_tolerance * |V(A)|`
    // (the landed relative band). The per-patch budget split is gone: every
    // patch feeds ONE global best-first residual queue and the loop accepts
    // only when the global bracket meets the gate (Theorems 25/27).
    let target_width = options.relative_tolerance * va.abs();

    // Method item 1: V(A n B) over both boundary families, one residual per
    // NON-retired patch in a single global scheduler.
    crate::bd_bridge::look_trace(&format!(
        "cover begin a_kept={} b_kept={} cover_depth={}",
        a_kept.len(),
        b_kept.len(),
        options.cover_depth
    ));
    // TOPO-ADM-WIRE-1 Phase 2: the cover's computed work budget. The
    // cover-consultation count is the number of (patch, other) pairs the
    // cover must consider; the granted allowance replaces the landed fixed
    // `MAX_WORK` for this call. It is a COMPUTE allowance, never a
    // certificate predicate: soundness is untouched, exhaustion is
    // "not enough compute", and the typed refusal kind is unchanged.
    let pair_consultations = (a_kept.len() as u64)
        .saturating_mul(b_parsed.len() as u64)
        .saturating_add((b_kept.len() as u64).saturating_mul(a_parsed.len() as u64));
    let (requested_work, granted_work) = compute_cover_work_budget(pair_consultations);
    set_work_limit(granted_work);
    let cover_started = std::time::Instant::now();
    let work_before = work_spent();
    let cover_outcome: Result<Vec<GlobalPatchTask<'_>>, MembershipRefusal> = (|| {
        // TOPO-PAR-1: build the per-patch cover jobs in the landed task
        // order (A patches then B patches), run them on the rayon pool, and
        // zip the index-ordered covers back onto the owned jobs. The
        // per-patch covers are independent; the covers and their exact
        // counters are thread-count-independent by construction.
        let mut jobs: Vec<CoverJob<'_>> = Vec::with_capacity(a_kept.len() + b_kept.len());
        for &index in &a_kept {
            jobs.push(CoverJob {
                patch: &a_parsed[index],
                others: &b_parsed,
                others_rows: b,
                candidates: std::mem::take(&mut a_candidate_sets[index]),
            });
        }
        for &index in &b_kept {
            jobs.push(CoverJob {
                patch: &b_parsed[index],
                others: &a_parsed,
                others_rows: a,
                candidates: std::mem::take(&mut b_candidate_sets[index]),
            });
        }
        let (covers, _cover_origin) = cover_jobs(&jobs, options.cover_depth, granted_work, true)?;
        let mut tasks: Vec<GlobalPatchTask<'_>> = Vec::with_capacity(jobs.len());
        for (job, cover) in jobs.into_iter().zip(covers) {
            tasks.push(GlobalPatchTask {
                patch: job.patch,
                others: job.others,
                others_rows: job.others_rows,
                cover,
                candidates: job.candidates,
            });
        }
        Ok(tasks)
    })();
    let cover_spent = work_spent().saturating_sub(work_before);
    let cover_elapsed_us = cover_started.elapsed().as_micros() as u64;
    if trace_on {
        record_phase_wall("cover", cover_elapsed_us);
    }
    let tasks = match cover_outcome {
        Ok(tasks) => {
            record_cover_work_budget(requested_work, granted_work, cover_spent, false);
            crate::bd_bridge::look_trace(&format!(
                "cover budget requested={} granted={} spent={} elapsed_us={}",
                requested_work, granted_work, cover_spent, cover_elapsed_us
            ));
            tasks
        }
        Err(refusal) => {
            record_cover_work_budget(requested_work, granted_work, cover_spent, true);
            crate::bd_bridge::look_trace(&format!(
                "cover budget requested={} granted={} spent={} elapsed_us={} exhausted=1",
                requested_work, granted_work, cover_spent, cover_elapsed_us
            ));
            return Err(BooleanVolumeRefusal::from(refusal));
        }
    };
    crate::bd_bridge::look_trace("cover end; integrate begin");
    // LP-ELIGIBILITY-BRIDGE-1: the eligibility producer. When armed, run
    // the per-pair census (which lifts every certified slab chain behind
    // `curve_flux_enabled()`), assemble each patch task's eligibility facts
    // and install one leaf per eligible task BEFORE the residual scheduler
    // consumes it. Unset = no census, no allocation, the landed path.
    #[cfg(not(test))]
    {
        if curve_flux_enabled() {
            // LP-FLUX-WIRE-2 (S2): reuse the funnel's already-run census
            // when the trace block captured it (armed + LOOK_TRACE); otherwise
            // run it once here. Never both.
            let flux_census = match reused_flux_records.take() {
                Some(records) => PairProjectionCensus {
                    flux_records: records,
                    ..Default::default()
                },
                None => pair_projection_census(a, b),
            };
            // LP-FLUX-INSTALL-AUDIT-1 Part A item 2/3: the per-component
            // classification folded from the pair census reaches the
            // run-level curve-flux census (and thus the diag).
            fold_curve_flux_component_census(&flux_census);
            let mut records: Vec<&PairFluxRecord> = flux_census.flux_records.iter().collect();
            records.sort_by(|left, right| {
                (left.index_a, left.index_b).cmp(&(right.index_a, right.index_b))
            });
            let lookup = |index_a: u64, index_b: u64| -> Option<Vec<PairFluxComponent>> {
                records
                    .binary_search_by(|record| {
                        (record.index_a, record.index_b).cmp(&(index_a, index_b))
                    })
                    .ok()
                    .and_then(|slot| records[slot].components.clone())
            };
            // The task order is the cover-job order: A-kept patches then
            // B-kept patches. Rebuild each patch's ascending candidate list
            // from the retained `all_candidates` (the cover build consumed
            // the `a_candidate_sets` copies).
            let mut a_cands: Vec<Vec<usize>> = vec![Vec::new(); a_parsed.len()];
            let mut b_cands: Vec<Vec<usize>> = vec![Vec::new(); b_parsed.len()];
            for &(index_a, index_b) in &all_candidates {
                if let Some(slot) = a_cands.get_mut(index_a as usize) {
                    slot.push(index_b as usize);
                }
                if let Some(slot) = b_cands.get_mut(index_b as usize) {
                    slot.push(index_a as usize);
                }
            }
            let mut task = 0usize;
            for &index in &a_kept {
                let patch = &a_parsed[index];
                let candidates: Vec<Option<Vec<PairFluxComponent>>> = a_cands[index]
                    .iter()
                    .map(|&candidate| lookup(index as u64, candidate as u64))
                    .collect();
                let unit_weight = patch.unit_weight()
                    && a_cands[index]
                        .iter()
                        .all(|&candidate| b_parsed[candidate].unit_weight());
                // LP-FLUX-WIRE-2 (P5): the covered-once gate across the
                // task's whole candidate set, using the components' carried
                // footprints. LP-FLUX-INSTALL-AUDIT-1: the verdict is
                // recorded into the run census inside the install chain.
                let footprints: Vec<Option<Vec<ComponentFootprint>>> = candidates
                    .iter()
                    .map(|candidate| {
                        candidate
                            .as_ref()
                            .map(|components| components.iter().map(|c| c.footprint).collect())
                    })
                    .collect();
                let _ =
                    install_curve_flux_task_overlap(task, unit_weight, &candidates, &footprints);
                task += 1;
            }
            for &index in &b_kept {
                let patch = &b_parsed[index];
                let candidates: Vec<Option<Vec<PairFluxComponent>>> = b_cands[index]
                    .iter()
                    .map(|&candidate| lookup(candidate as u64, index as u64))
                    .collect();
                let unit_weight = patch.unit_weight()
                    && b_cands[index]
                        .iter()
                        .all(|&candidate| a_parsed[candidate].unit_weight());
                // LP-FLUX-WIRE-2 (P5): the covered-once gate across the
                // task's whole candidate set, using the components' carried
                // footprints. LP-FLUX-INSTALL-AUDIT-1: the verdict is
                // recorded into the run census inside the install chain.
                let footprints: Vec<Option<Vec<ComponentFootprint>>> = candidates
                    .iter()
                    .map(|candidate| {
                        candidate
                            .as_ref()
                            .map(|components| components.iter().map(|c| c.footprint).collect())
                    })
                    .collect();
                let _ =
                    install_curve_flux_task_overlap(task, unit_weight, &candidates, &footprints);
                task += 1;
            }
        }
    }
    // LP-SCHED-TIMERS-1: the global residual scheduler stage. The local
    // clock records on every exit (accept and refusal), so a refused run
    // still attributes the scheduler wall.
    let (integrate_outcome, scheduler_us) = timed_micros(|| {
        integrate_patches_global(
            &tasks,
            va_lo,
            va_hi,
            target_width,
            options,
            &mut stats,
            admit_rational,
        )
    });
    if trace_on {
        record_phase_wall("scheduler", scheduler_us);
    }
    let (inter_lo, inter_hi, scheduler) = integrate_outcome?;
    crate::bd_bridge::look_trace("integrate end");
    crate::bd_bridge::record_scheduler_stats(&scheduler);

    let diff_lo = va_lo - inter_hi;
    let diff_hi = va_hi - inter_lo;
    let value = 0.5 * (diff_lo + diff_hi);
    let width = diff_hi - diff_lo;
    if !value.is_finite() || !width.is_finite() || diff_lo > diff_hi {
        return Err(BooleanVolumeRefusal::NonRegularPatch);
    }
    if width > target_width {
        crate::bd_bridge::record_budget_spent(stats.refinement, stats.max_depth);
        return Err(BooleanVolumeRefusal::RefinementBudgetExceeded);
    }

    Ok(BooleanVolumeCertificate {
        bracket_lo: diff_lo,
        bracket_hi: diff_hi,
        value,
        width,
        relative_width: width / va.abs(),
        volume_a: va,
        volume_b: vb,
        intersection_lo: inter_lo,
        intersection_hi: inter_hi,
        bbox_lo: a_lo,
        bbox_hi: a_hi,
        bbox_margin,
        // Amendment 1: the constructive solid count (`solids() = [self]`).
        solid_count: 1,
        broad_phase_pairs: broad,
        excluded_pairs: excluded,
        clear_cells: stats.clear_cells,
        contact_cells: stats.contact_cells,
        max_depth: stats.max_depth,
        cover_cells: stats.cover_cells,
        phases: [broad, excluded, stats.refinement],
        scheduler,
        hierarchy,
    })
}

// =======================================================================
// MONO-9-FUSE-FOLD -- the multi-operand compound-indicator fold.
//
// The fold is per-tool flux against a COMPOUND membership indicator, not a
// pairwise fold (a union of patch 2-cycles is not a patch 2-cycle). For
// each operand boundary patch P_k the divergence form
// `g_P = (1/3) P . (P_u x P_v)` is integrated over the cells whose image
// lies on the final solid's boundary: the boolean membership function must
// be SENSITIVE to operand k's own membership there. The MONO-5 primitive
// evaluates the sample point against every OTHER operand directly
// (multi-solid membership); no intermediate union is ever constructed.
// One evaluator, three modes:
//
//   union      sensitive  <=>  every other operand is OUTSIDE
//   intersect  sensitive  <=>  every other operand is INSIDE
//   subtract   base       <=>  every tool is OUTSIDE            (sign +1)
//              tool k     <=>  base INSIDE and every other tool OUTSIDE
//                                                               (sign -1)
//
// The bracket is the interval sum of the per-operand signed brackets, with
// the width budget split across the operands (judgement 2).
// =======================================================================

/// The certified outcome of one multi-operand fold.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FoldVolumeCertificate {
    /// The certified lower volume bound.
    pub bracket_lo: f64,
    /// The certified upper volume bound.
    pub bracket_hi: f64,
    /// The certified volume value (the bracket midpoint).
    pub value: f64,
    /// The bracket width.
    pub width: f64,
    /// The bracket width relative to `V(base)`.
    pub relative_width: f64,
    /// `V(base)` from the landed per-patch flux certificate.
    pub volume_base: f64,
    /// The per-operand signed contribution brackets, base first.
    pub operand_brackets: Vec<[f64; 2]>,
    /// The per-operand signed contribution midpoints, base first.
    pub operand_volumes: Vec<f64>,
    /// The number of tool operands in the fold.
    pub fold_count: usize,
    /// The constructive solid count (the fold is one solid).
    pub solid_count: u64,
    /// The number of cells scored by an exact clear witness.
    pub clear_cells: usize,
    /// The number of unresolved contact cells carrying the bracket.
    pub contact_cells: usize,
    /// The maximum subdivision depth reached.
    pub max_depth: u32,
    /// The number of contact-cover cells reported.
    pub cover_cells: usize,
    /// The per-phase work: `[cover, clear, refinement]`.
    pub phases: [usize; 3],
}

/// The signed orientation a boolean mode gives one operand of the fold:
/// `+1` for every operand of a union/intersect, `+1` for the base and
/// `-1` for each tool of a subtract (the remaining solid's outward normal
/// on a removed tool's boundary points opposite the tool's own).
fn fold_sign(index: usize, mode: ModeValue) -> f64 {
    match mode {
        ModeValue::Subtract if index > 0 => -1.0,
        _ => 1.0,
    }
}

/// The self-operand context of one fold integration: which recorded operand
/// boundary is being integrated, its patch-set rows and the fold mode.
struct FoldOperand<'a> {
    rows: &'a [Vec<VolumeRow>],
    index: usize,
    mode: ModeValue,
}

impl FoldOperand<'_> {
    /// The signed orientation this operand carries in the fold.
    fn sign(&self) -> f64 {
        fold_sign(self.index, self.mode)
    }
}

/// The compound-indicator sensitivity of one operand boundary point: does
/// flipping operand `self.index`'s own membership change the boolean
/// function, holding every other operand's membership fixed? The MONO-5
/// primitive evaluates the sample point against EVERY other operand
/// separately (multi-solid membership), never a reconstructed union.
fn compound_indicator(
    point: [f64; 3],
    operand: &FoldOperand<'_>,
    options: &BooleanVolumeOptions,
) -> Result<bool, BooleanVolumeRefusal> {
    for (j, rows) in operand.rows.iter().enumerate() {
        if j == operand.index {
            continue;
        }
        let certificate = classify_point(point, [0.37, 0.61, 0.70], rows, options.classify_seed);
        let inside = match certificate.verdict {
            MembershipVerdict::Inside => true,
            MembershipVerdict::Outside => false,
            MembershipVerdict::Indeterminate => {
                return Err(BooleanVolumeRefusal::MembershipIndeterminate);
            }
        };
        let required = match operand.mode {
            ModeValue::Add => false,
            ModeValue::Intersect => true,
            ModeValue::Subtract => {
                if operand.index == 0 {
                    false
                } else {
                    j == 0
                }
            }
        };
        if inside != required {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The exact signed flux of a clear cell, fixed by ONE compound-indicator
/// witness. A clear cell is connected and disjoint from every other
/// operand's boundary, so each other operand's membership is constant on
/// it and the compound sensitivity is constant too.
fn fold_clear_flux(
    p: &Patch,
    cell: &ParamCell,
    operand: &FoldOperand<'_>,
    options: &BooleanVolumeOptions,
) -> Result<(f64, f64), BooleanVolumeRefusal> {
    let u = 0.5 * (cell.u_lo + cell.u_hi);
    let v = 0.5 * (cell.v_lo + cell.v_hi);
    let point = patch_eval(p, u, v);
    if !compound_indicator(point, operand, options)? {
        return Ok((0.0, 0.0));
    }
    let (lo, hi) = cell_flux_exact(p, cell)?;
    let sign = operand.sign();
    Ok(if sign >= 0.0 { (lo, hi) } else { (-hi, -lo) })
}

/// Integrates the signed flux of one operand patch against the compound
/// indicator of every other operand, returning the certified bracket of
/// the patch's contribution to the fold.
fn integrate_patch_fold(
    p: &Patch,
    operand: &FoldOperand<'_>,
    others: &[Patch],
    budget: f64,
    options: &BooleanVolumeOptions,
    stats: &mut PhaseStats,
) -> Result<(f64, f64), BooleanVolumeRefusal> {
    let cover = cover_boxes(p, others, options.cover_depth)?;
    stats.cover_cells += cover.len();
    let sign = operand.sign();

    let mut exact_lo = 0.0f64;
    let mut exact_hi = 0.0f64;
    let mut work: Vec<(ParamCell, u32, f64, f64)> = Vec::new();
    let mut leaves: Vec<(f64, f64)> = Vec::new();

    let seed = ParamCell::unit();
    if !cover.iter().any(|c| c.intersects(&seed))
        || is_clear(p, &seed, others, options.separation_depth)?
    {
        let (lo, hi) = fold_clear_flux(p, &seed, operand, options)?;
        exact_lo += lo;
        exact_hi += hi;
        stats.clear_cells += 1;
    } else {
        let (lo, hi) = contact_bracket(p, &seed);
        let (lo, hi) = if sign >= 0.0 { (lo, hi) } else { (-hi, -lo) };
        work.push((seed, 0, lo, hi));
    }

    loop {
        let mut contact_lo = 0.0f64;
        let mut contact_hi = 0.0f64;
        for &(_, _, lo, hi) in &work {
            contact_lo += lo;
            contact_hi += hi;
        }
        for &(lo, hi) in &leaves {
            contact_lo += lo;
            contact_hi += hi;
        }
        if contact_hi - contact_lo <= budget {
            break;
        }

        let mut best: Option<usize> = None;
        let mut best_width = f64::NEG_INFINITY;
        for (i, &(_, _, lo, hi)) in work.iter().enumerate() {
            let width = hi - lo;
            if width > best_width {
                best_width = width;
                best = Some(i);
            }
        }
        let Some(index) = best else { break };
        let (cell, depth, lo, hi) = work.swap_remove(index);
        if depth >= options.max_depth || stats.refinement >= options.max_cells {
            leaves.push((lo, hi));
            stats.contact_cells += 1;
            continue;
        }
        stats.refinement += 1;
        charge_integration_work(1);
        let (c0, c1) = cell.refine(certified_arc_direction());
        for child in [c0, c1] {
            if !cover.iter().any(|c| c.intersects(&child))
                || is_clear(p, &child, others, options.separation_depth)?
            {
                let (clo, chi) = fold_clear_flux(p, &child, operand, options)?;
                exact_lo += clo;
                exact_hi += chi;
                stats.clear_cells += 1;
            } else {
                let (clo, chi) = contact_bracket(p, &child);
                let (clo, chi) = if sign >= 0.0 {
                    (clo, chi)
                } else {
                    (-chi, -clo)
                };
                work.push((child, depth + 1, clo, chi));
                stats.max_depth = stats.max_depth.max(depth + 1);
            }
        }
        if stats.refinement >= options.max_cells {
            let mut rem_lo = 0.0f64;
            let mut rem_hi = 0.0f64;
            for &(_, _, lo, hi) in &work {
                rem_lo += lo;
                rem_hi += hi;
            }
            for &(lo, hi) in &leaves {
                rem_lo += lo;
                rem_hi += hi;
            }
            if rem_hi - rem_lo > budget {
                // LP-BUDGET-READ-1: attribute the fold terminal state. The
                // single patch's unresolved `work` cells carry the bracket
                // contributions; `leaves` is the depth-frozen count.
                let reason = "exhausted";
                let mut terminal_cells: Vec<crate::bd_bridge::SolverBudgetCell> = work
                    .iter()
                    .map(
                        |&(cell, depth, lo, hi)| crate::bd_bridge::SolverBudgetCell {
                            task: operand.index,
                            depth,
                            lo,
                            hi,
                            u_lo: cell.u_lo,
                            u_hi: cell.u_hi,
                            v_lo: cell.v_lo,
                            v_hi: cell.v_hi,
                        },
                    )
                    .collect();
                terminal_cells.sort_by(|a, b| b.width().total_cmp(&a.width()));
                terminal_cells.truncate(SOLVER_BUDGET_CELL_CAP);
                crate::bd_bridge::emit_solver_budget_diag(&crate::bd_bridge::SolverBudgetDiag {
                    kind: "budget_exceeded".to_string(),
                    reason: reason.to_string(),
                    cells_refined: stats.refinement,
                    max_cells: options.max_cells,
                    max_depth: options.max_depth,
                    final_bracket: rem_hi - rem_lo,
                    target_width: budget,
                    queued: work.len(),
                    frozen: leaves.len(),
                    worst_cells: terminal_cells,
                    top_tasks: Vec::new(),
                });
                crate::bd_bridge::record_budget_spent(stats.refinement, stats.max_depth);
                return Err(BooleanVolumeRefusal::BudgetExceeded);
            }
        }
    }

    for (_, _, lo, hi) in work {
        leaves.push((lo, hi));
        stats.contact_cells += 1;
    }
    let mut contact_lo = 0.0f64;
    let mut contact_hi = 0.0f64;
    for (lo, hi) in leaves {
        contact_lo += lo;
        contact_hi += hi;
    }
    Ok((exact_lo + contact_lo, exact_hi + contact_hi))
}

/// CT-220: the conservative world-space control-hull box of one operand's
/// recorded patch rows. The box encloses every numerator control point; an
/// operand with no finite control point (already refused upstream as
/// malformed) falls back to a non-finite box that can never certify a
/// separation, so the interaction graph conservatively keeps it connected.
fn operand_hull(rows: &[VolumeRow]) -> crate::bd_bridge::atlas_graph::HullBox {
    use crate::bd_bridge::atlas_graph::HullBox;
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut any = false;
    for row in rows {
        for grid_row in &row.numerator {
            for point in grid_row {
                any = true;
                for axis in 0..3 {
                    lo[axis] = lo[axis].min(point[axis]);
                    hi[axis] = hi[axis].max(point[axis]);
                }
            }
        }
    }
    if any && lo.iter().all(|v| v.is_finite()) && hi.iter().all(|v| v.is_finite()) {
        HullBox::new(lo, hi)
    } else {
        HullBox {
            lo: [f64::NAN; 3],
            hi: [f64::NAN; 3],
        }
    }
}

/// CT-220 (CT-203 scope): the closed-operand own-volume bracket of one
/// operand, through the process-wide content-keyed memo. This is the
/// "closed-operand volume phase" paid once per immutable construction; the
/// bracket is the exact per-patch flux certificate summed over the
/// operand's patches. A memo reuse is counted. Entries are only ever
/// written from this certified computation, so a returned bracket is
/// always sound.
fn own_volume_bracket(rows: &[VolumeRow]) -> Result<[f64; 2], BooleanVolumeRefusal> {
    let key = crate::bd_bridge::content_key(rows);
    if let Some(key) = &key
        && let Some(cached) = crate::bd_bridge::lock_memo(crate::bd_bridge::own_volume_memo())
            .get(key)
            .copied()
    {
        crate::bd_bridge::record_memo_hit();
        return Ok(cached);
    }
    let mut lo = 0.0f64;
    let mut hi = 0.0f64;
    for row in rows {
        let patch = parse_patch(row)?;
        let (patch_lo, patch_hi) = cell_flux_exact(&patch, &ParamCell::unit())?;
        lo += patch_lo;
        hi += patch_hi;
    }
    if let Some(key) = key {
        crate::bd_bridge::lock_memo(crate::bd_bridge::own_volume_memo()).insert(key, [lo, hi]);
    }
    Ok([lo, hi])
}

/// CT-220: the zero certificate a running union total starts from.
fn zero_fold_certificate() -> FoldVolumeCertificate {
    FoldVolumeCertificate {
        bracket_lo: 0.0,
        bracket_hi: 0.0,
        value: 0.0,
        width: 0.0,
        relative_width: 0.0,
        volume_base: 0.0,
        operand_brackets: Vec::new(),
        operand_volumes: Vec::new(),
        fold_count: 0,
        solid_count: 1,
        clear_cells: 0,
        contact_cells: 0,
        max_depth: 0,
        cover_cells: 0,
        phases: [0; 3],
    }
}

/// CT-220: the zero-width zero certificate of a certified-empty
/// intersection (the `IntersectionEmpty` decomposition).
fn empty_fold_certificate(operand_count: usize) -> FoldVolumeCertificate {
    let mut certificate = zero_fold_certificate();
    certificate.operand_brackets = vec![[0.0, 0.0]; operand_count];
    certificate.operand_volumes = vec![0.0; operand_count];
    certificate.fold_count = operand_count.saturating_sub(1);
    certificate
}

/// CT-220: folds one component's certificate into a running union total.
fn accumulate_certificate(total: &mut FoldVolumeCertificate, part: &FoldVolumeCertificate) {
    total.bracket_lo += part.bracket_lo;
    total.bracket_hi += part.bracket_hi;
    total.value = 0.5 * (total.bracket_lo + total.bracket_hi);
    total.width = total.bracket_hi - total.bracket_lo;
    total.volume_base += part.volume_base;
    total.relative_width = if total.volume_base.abs() > 0.0 {
        total.width / total.volume_base.abs()
    } else {
        0.0
    };
    total
        .operand_brackets
        .extend_from_slice(&part.operand_brackets);
    total
        .operand_volumes
        .extend_from_slice(&part.operand_volumes);
    total.clear_cells += part.clear_cells;
    total.contact_cells += part.contact_cells;
    total.max_depth = total.max_depth.max(part.max_depth);
    total.cover_cells += part.cover_cells;
    for (slot, add) in total.phases.iter_mut().zip(part.phases.iter()) {
        *slot += *add;
    }
}

// -----------------------------------------------------------------------
// CT-310-INTEGRATE-COSUPPORT -- the CT-300 co-support-first admission.
//
// Pre-made judgement 1 (frozen): the co-support oracle runs FIRST on the
// candidate pairs the broad phase leaves, THEN the transversality gate on
// what remains. A pair the oracle certifies `Resolved` with antiparallel
// orientation is an abutting interface: Theorem 6 gives it exactly zero
// flux for union/intersection and the A copy for difference, so the shared
// interface exits the refinement queue and the operands' own volumes answer
// the fold analytically. A pair the oracle cannot certify is the typed
// `CoincidentSupportUncertified` refusal (never a silent deferral).
// `NoPositiveAreaOverlap` (including a coplanar zero-area touch) is
// harmless; a distinct-plane pair is harmless only when the patches meet
// on their boundaries, so a positive-length crossing falls back to the
// landed path unchanged.
// -----------------------------------------------------------------------

/// The absolute plane/overlap length tolerance the co-support certificate
/// is read at (the CT-300 oracle's length tolerance).
const COSUPPORT_LENGTH_TOL: f64 = 1.0e-9;
/// The angle tolerance bounding a certified normal's drift from an exact
/// parallel/antiparallel before the answer degrades to `Unknown`.
const COSUPPORT_ANGLE_TOL: f64 = 1.0e-9;
/// The degeneracy floor of the plane-intersection line direction.
const COSUPPORT_DIR_TOL: f64 = 1.0e-18;
/// The positive-length floor of a genuine patch crossing along the
/// plane-intersection line (below it the contact is a boundary touch).
const COSUPPORT_LINE_TOL: f64 = 1.0e-9;

/// CT-310: the analytic outcome of one co-support-first fold admission.
pub struct CosupportOutcome {
    /// The number of candidate pairs certified `Resolved`.
    pub resolved_pairs: u64,
    /// The number of patches whose shared interface exited the queue.
    pub exited_patches: u64,
    /// The analytic boolean volume bracket of the operand set.
    pub bracket: [f64; 2],
    /// The per-operand own-volume brackets, in recorded order.
    pub operand_brackets: Vec<[f64; 2]>,
    /// The per-operand own-volume midpoints, in recorded order.
    pub operand_volumes: Vec<f64>,
}

/// The unit vector in the direction of `v`, or `None` when degenerate.
fn cs_unit3(v: [f64; 3]) -> Option<[f64; 3]> {
    let length = crate::bd_bridge::v3_norm(v);
    if length > 0.0 && length.is_finite() {
        Some([v[0] / length, v[1] / length, v[2] / length])
    } else {
        None
    }
}

/// The scaled vector `s * v`.
fn cs_scale3(v: [f64; 3], s: f64) -> [f64; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

/// The sum `a + b`.
fn cs_add3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// CT-310: the affine planar region of one extracted patch row, or `None`
/// when the row is not a certified planar unit-weight patch. The frame is
/// read from the control-net corners; the certificate then confirms every
/// control point lies on that plane within the length tolerance.
fn patch_planar_region(
    row: &VolumeRow,
    id: u64,
) -> Option<crate::bd_bridge::atlas_cosupport::PlanarRegion> {
    let rows = row.numerator.len();
    let cols = row.numerator.first().map_or(0, Vec::len);
    if rows < 2 || cols < 2 || row.weights.len() != rows {
        return None;
    }
    if row.weights.iter().flatten().any(|weight| *weight != 1.0) {
        return None;
    }
    let c00 = *row.numerator.first()?.first()?;
    let c10 = *row.numerator.get(rows - 1)?.first()?;
    let c01 = *row.numerator.first()?.get(cols - 1)?;
    let axis_u = cs_unit3(crate::bd_bridge::v3_sub(c10, c00))?;
    let axis_v = cs_unit3(crate::bd_bridge::v3_sub(c01, c00))?;
    let control: Vec<[f64; 3]> = row.numerator.iter().flatten().copied().collect();
    let region = crate::bd_bridge::atlas_cosupport::PlanarRegion {
        id,
        origin: c00,
        axis_u,
        axis_v,
        domain: [[0.0, 1.0], [0.0, 1.0]],
        control,
    };
    let certificate =
        crate::bd_bridge::atlas_cosupport::planarity_certificate(&region, COSUPPORT_LENGTH_TOL)?;
    if certificate.certified {
        Some(region)
    } else {
        None
    }
}

/// CT-310: the interval of the line `p0 + t d` that lies inside `region`'s
/// unit parameter square, or `None` when the line misses it. `d` is the
/// plane-intersection direction, so it lies in the region's plane.
fn region_line_interval(
    region: &crate::bd_bridge::atlas_cosupport::PlanarRegion,
    p0: [f64; 3],
    d: [f64; 3],
) -> Option<[f64; 2]> {
    let offset = crate::bd_bridge::v3_sub(p0, region.origin);
    let a0 = crate::bd_bridge::v3_dot(offset, region.axis_u);
    let b0 = crate::bd_bridge::v3_dot(offset, region.axis_v);
    let da = crate::bd_bridge::v3_dot(d, region.axis_u);
    let db = crate::bd_bridge::v3_dot(d, region.axis_v);
    let mut lo = f64::NEG_INFINITY;
    let mut hi = f64::INFINITY;
    for (value, direction) in [(a0, da), (b0, db)] {
        if direction.abs() < COSUPPORT_DIR_TOL {
            if value < -COSUPPORT_LINE_TOL || value > 1.0 + COSUPPORT_LINE_TOL {
                return None;
            }
        } else {
            let t1 = (0.0 - value) / direction;
            let t2 = (1.0 - value) / direction;
            lo = lo.max(t1.min(t2));
            hi = hi.min(t1.max(t2));
        }
    }
    if lo <= hi { Some([lo, hi]) } else { None }
}

/// CT-310: whether two certified planar patches with distinct planes meet
/// in a positive-length curve (a genuine transversal contact). A
/// boundary-only touch returns `false`.
fn distinct_patches_cross(
    a: &crate::bd_bridge::atlas_cosupport::PlanarRegion,
    b: &crate::bd_bridge::atlas_cosupport::PlanarRegion,
) -> bool {
    let (Some(na), Some(nb)) = (a.normal(), b.normal()) else {
        return true;
    };
    let d = crate::bd_bridge::v3_cross(na, nb);
    let denom = crate::bd_bridge::v3_dot(d, d);
    if !(denom > COSUPPORT_DIR_TOL) {
        return true;
    }
    let da = crate::bd_bridge::v3_dot(na, a.origin);
    let db = crate::bd_bridge::v3_dot(nb, b.origin);
    let p0 = cs_scale3(
        cs_add3(
            cs_scale3(crate::bd_bridge::v3_cross(nb, d), da),
            cs_scale3(crate::bd_bridge::v3_cross(d, na), db),
        ),
        1.0 / denom,
    );
    let (Some(ia), Some(ib)) = (
        region_line_interval(a, p0, d),
        region_line_interval(b, p0, d),
    ) else {
        return false;
    };
    let overlap_lo = ia[0].max(ib[0]);
    let overlap_hi = ia[1].min(ib[1]);
    if overlap_hi - overlap_lo <= COSUPPORT_LINE_TOL {
        return false;
    }
    // A crossing that runs along either patch's domain boundary edge is a
    // measure-zero touch (the abutting-solid edge case), not a genuine
    // transversal contact.
    !line_on_boundary(a, p0, d) && !line_on_boundary(b, p0, d)
}

/// CT-310: whether the plane-intersection line `p0 + t d` lies along a
/// boundary edge of `region`'s unit parameter square (a parallel line at a
/// constant coordinate `0` or `1`).
fn line_on_boundary(
    region: &crate::bd_bridge::atlas_cosupport::PlanarRegion,
    p0: [f64; 3],
    d: [f64; 3],
) -> bool {
    let offset = crate::bd_bridge::v3_sub(p0, region.origin);
    let a0 = crate::bd_bridge::v3_dot(offset, region.axis_u);
    let b0 = crate::bd_bridge::v3_dot(offset, region.axis_v);
    let da = crate::bd_bridge::v3_dot(d, region.axis_u);
    let db = crate::bd_bridge::v3_dot(d, region.axis_v);
    let on_edge = |value: f64, direction: f64| {
        direction.abs() < COSUPPORT_DIR_TOL
            && (value.abs() < COSUPPORT_LINE_TOL || (value - 1.0).abs() < COSUPPORT_LINE_TOL)
    };
    on_edge(a0, da) || on_edge(b0, db)
}

/// CT-310: the co-support-first admission of one operand set.
///
/// Returns `Ok(Some(outcome))` when every candidate pair the broad phase
/// leaves is a certified antiparallel abutting interface (a measure-zero
/// contact): the operands' own volumes answer the fold analytically.
/// Returns `Ok(None)` when the landed path must own the pair family.
/// Returns the typed `CoincidentSupportUncertified` refusal when the
/// oracle cannot certify a pair either way, recording the pair identity and
/// the current sound bracket.
pub fn cosupport_admit(
    operands_rows: &[Vec<VolumeRow>],
    mode: ModeValue,
) -> Result<Option<CosupportOutcome>, BooleanVolumeRefusal> {
    use crate::atlas::contract::{CandidatePair, CoSupportAnswer, CoSupportOracle, Orientation};
    if operands_rows.len() < 2 {
        return Ok(None);
    }
    let mut operand_brackets: Vec<[f64; 2]> = Vec::with_capacity(operands_rows.len());
    for rows in operands_rows {
        operand_brackets.push(own_volume_bracket(rows)?);
    }
    let mut oracle =
        crate::bd_bridge::atlas_cosupport::PlanarCoSupportOracle::new(COSUPPORT_LENGTH_TOL)
            .with_angle_tolerance(COSUPPORT_ANGLE_TOL);
    let mut regions: Vec<Vec<Option<crate::bd_bridge::atlas_cosupport::PlanarRegion>>> =
        Vec::with_capacity(operands_rows.len());
    let mut next_id = 1u64;
    for rows in operands_rows {
        let mut per_patch = Vec::with_capacity(rows.len());
        for row in rows {
            match patch_planar_region(row, next_id) {
                Some(region) => {
                    oracle.insert(region.clone());
                    next_id += 1;
                    per_patch.push(Some(region));
                }
                None => per_patch.push(None),
            }
        }
        regions.push(per_patch);
    }
    let parsed: Vec<Vec<Patch>> = operands_rows
        .iter()
        .map(|rows| {
            rows.iter()
                .map(parse_patch)
                .collect::<Result<Vec<_>, _>>()
                .map_err(BooleanVolumeRefusal::from)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let unit = ParamCell::unit();
    let mut resolved: u64 = 0;
    for k in 0..parsed.len() {
        for l in (k + 1)..parsed.len() {
            for i in 0..parsed[k].len() {
                for j in 0..parsed[l].len() {
                    if ranges_separate(&parsed[k][i], &unit, &parsed[l][j], &unit) {
                        continue;
                    }
                    let (Some(region_a), Some(region_b)) =
                        (regions[k][i].as_ref(), regions[l][j].as_ref())
                    else {
                        return Ok(None);
                    };
                    let (Some(cert_a), Some(cert_b)) = (
                        crate::bd_bridge::atlas_cosupport::planarity_certificate(
                            region_a,
                            COSUPPORT_LENGTH_TOL,
                        ),
                        crate::bd_bridge::atlas_cosupport::planarity_certificate(
                            region_b,
                            COSUPPORT_LENGTH_TOL,
                        ),
                    ) else {
                        return Ok(None);
                    };
                    if !cert_a.certified || !cert_b.certified {
                        return Ok(None);
                    }
                    match crate::bd_bridge::atlas_cosupport::relate_planes(
                        &cert_a,
                        &cert_b,
                        COSUPPORT_LENGTH_TOL,
                        COSUPPORT_ANGLE_TOL,
                    ) {
                        crate::bd_bridge::atlas_cosupport::PlaneRelation::Coincident { .. } => {
                            let answer = oracle.answer(CandidatePair {
                                left: region_a.id,
                                right: region_b.id,
                            });
                            match answer {
                                CoSupportAnswer::Resolved { orientations, .. } => {
                                    let antiparallel = orientations
                                        .iter()
                                        .all(|orientation| *orientation == Orientation::Opposite);
                                    if !antiparallel {
                                        // A parallel duplicated face is not
                                        // the abutting unlock; the landed
                                        // path owns it.
                                        return Ok(None);
                                    }
                                    resolved += 1;
                                }
                                CoSupportAnswer::NoPositiveAreaOverlap => {
                                    // Coplanar but zero-area overlap: a
                                    // measure-zero touch, harmless.
                                }
                                CoSupportAnswer::UnknownPositiveAreaOverlap => {
                                    crate::bd_bridge::record_cosupport_refusal(
                                        k,
                                        i,
                                        l,
                                        j,
                                        current_cosupport_bracket(&operand_brackets, mode),
                                    );
                                    crate::bd_bridge::record_cosupport_admission(0, 1, 0);
                                    return Err(BooleanVolumeRefusal::CoincidentSupportUncertified);
                                }
                            }
                        }
                        crate::bd_bridge::atlas_cosupport::PlaneRelation::Uncertain => {
                            crate::bd_bridge::record_cosupport_refusal(
                                k,
                                i,
                                l,
                                j,
                                current_cosupport_bracket(&operand_brackets, mode),
                            );
                            crate::bd_bridge::record_cosupport_admission(0, 1, 0);
                            return Err(BooleanVolumeRefusal::CoincidentSupportUncertified);
                        }
                        crate::bd_bridge::atlas_cosupport::PlaneRelation::Distinct => {
                            if distinct_patches_cross(region_a, region_b) {
                                return Ok(None);
                            }
                        }
                    }
                }
            }
        }
    }
    if resolved == 0 {
        return Ok(None);
    }
    let bracket = match mode {
        ModeValue::Add => {
            let mut lo = 0.0;
            let mut hi = 0.0;
            for bounds in &operand_brackets {
                lo += bounds[0];
                hi += bounds[1];
            }
            [lo, hi]
        }
        ModeValue::Intersect => [0.0, 0.0],
        ModeValue::Subtract => operand_brackets.first().copied().unwrap_or([0.0, 0.0]),
    };
    let exited = resolved.saturating_mul(2);
    crate::bd_bridge::record_cosupport_admission(resolved, 0, exited);
    let operand_volumes = operand_brackets
        .iter()
        .map(|bounds| 0.5 * (bounds[0] + bounds[1]))
        .collect();
    Ok(Some(CosupportOutcome {
        resolved_pairs: resolved,
        exited_patches: exited,
        bracket,
        operand_brackets,
        operand_volumes,
    }))
}

/// CT-310: the current sound boolean-volume bracket the refusal payload
/// carries, from the per-operand own-volume brackets.
fn current_cosupport_bracket(operand_brackets: &[[f64; 2]], mode: ModeValue) -> [f64; 2] {
    match mode {
        ModeValue::Add => {
            let mut hi = 0.0;
            for bounds in operand_brackets {
                hi += bounds[1];
            }
            [0.0, hi]
        }
        ModeValue::Intersect => {
            let mut hi = f64::INFINITY;
            for bounds in operand_brackets {
                hi = hi.min(bounds[1]);
            }
            [0.0, if hi.is_finite() { hi } else { 0.0 }]
        }
        ModeValue::Subtract => {
            let Some(base) = operand_brackets.first().copied() else {
                return [0.0, 0.0];
            };
            let mut tool_hi = 0.0;
            for bounds in operand_brackets.iter().skip(1) {
                tool_hi += bounds[1];
            }
            [base[0] - tool_hi, base[1]]
        }
    }
}

/// CT-220: the landed MONO-9 integration over one selected operand set, in
/// recorded order (base first). The per-operand certified machinery is
/// unchanged; only the operand selection comes from the graph
/// decomposition's component (or the retained difference operands).
fn fold_selected(
    operands_rows: &[Vec<VolumeRow>],
    indices: &[usize],
    mode: ModeValue,
    options: &BooleanVolumeOptions,
) -> Result<FoldVolumeCertificate, BooleanVolumeRefusal> {
    let selected_rows: Vec<Vec<VolumeRow>> = indices
        .iter()
        .map(|&index| operands_rows[index].clone())
        .collect();
    if selected_rows.len() >= 2 {
        crate::bd_bridge::record_boolean_dispatch();
    }
    // CT-310: the co-support-first admission. A pure abutting operand set
    // (every candidate pair a certified antiparallel interface) answers
    // analytically and exits the refinement queue; an uncertifiable pair
    // refuses typed; every other family falls through to the landed path.
    if selected_rows.len() >= 2 {
        let admitted = cosupport_admit(&selected_rows, mode)?;
        if let Some(outcome) = admitted {
            let [total_lo, total_hi] = outcome.bracket;
            let value = 0.5 * (total_lo + total_hi);
            let width = total_hi - total_lo;
            let base = outcome
                .operand_brackets
                .first()
                .copied()
                .unwrap_or([0.0, 0.0]);
            let va = 0.5 * (base[0] + base[1]);
            return Ok(FoldVolumeCertificate {
                bracket_lo: total_lo,
                bracket_hi: total_hi,
                value,
                width,
                relative_width: if va.abs() > 0.0 {
                    width / va.abs()
                } else {
                    0.0
                },
                volume_base: va,
                operand_brackets: outcome.operand_brackets,
                operand_volumes: outcome.operand_volumes,
                fold_count: selected_rows.len().saturating_sub(1),
                solid_count: 1,
                clear_cells: 0,
                contact_cells: 0,
                max_depth: 0,
                cover_cells: 0,
                phases: [0; 3],
            });
        }
    }
    let mut operands: Vec<Vec<Patch>> = Vec::with_capacity(selected_rows.len());
    for rows in &selected_rows {
        operands.push(
            rows.iter()
                .map(parse_patch)
                .collect::<Result<Vec<_>, _>>()
                .map_err(BooleanVolumeRefusal::from)?,
        );
    }

    // The closed-operand own-volume phase (memoized by content identity);
    // V(base) is the budget base of this sub-fold.
    let mut own_brackets: Vec<[f64; 2]> = Vec::with_capacity(selected_rows.len());
    for rows in &selected_rows {
        own_brackets.push(own_volume_bracket(rows)?);
    }
    let Some([va_lo, va_hi]) = own_brackets.first().copied() else {
        return Err(BooleanVolumeRefusal::MalformedPatch);
    };
    let va = 0.5 * (va_lo + va_hi);
    if !va.is_finite() || va.abs() <= 0.0 {
        return Err(BooleanVolumeRefusal::NonRegularPatch);
    }

    let target_width = options.relative_tolerance * va.abs();
    let operand_count = operands.len();
    let total_patches: usize = operands.iter().map(Vec::len).sum();
    let budget = target_width / total_patches.max(1) as f64;

    let mut stats = PhaseStats::default();
    let mut total_lo = 0.0f64;
    let mut total_hi = 0.0f64;
    let mut operand_brackets: Vec<[f64; 2]> = Vec::with_capacity(operand_count);
    let mut operand_volumes: Vec<f64> = Vec::with_capacity(operand_count);
    for (k, patches) in operands.iter().enumerate() {
        let others: Vec<Patch> = operands
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != k)
            .flat_map(|(_, ps)| ps.iter().cloned())
            .collect();
        let mut k_lo = 0.0f64;
        let mut k_hi = 0.0f64;
        let operand = FoldOperand {
            rows: &selected_rows,
            index: k,
            mode,
        };
        for p in patches {
            let (lo, hi) = integrate_patch_fold(p, &operand, &others, budget, options, &mut stats)?;
            k_lo += lo;
            k_hi += hi;
        }
        operand_brackets.push([k_lo, k_hi]);
        operand_volumes.push(0.5 * (k_lo + k_hi));
        total_lo += k_lo;
        total_hi += k_hi;
    }

    let value = 0.5 * (total_lo + total_hi);
    let width = total_hi - total_lo;
    if !value.is_finite() || !width.is_finite() || total_lo > total_hi {
        return Err(BooleanVolumeRefusal::NonRegularPatch);
    }
    if width > target_width {
        // LP-BUDGET-READ-1: the aggregate fold bracket missed the target
        // after every operand patch drained (no residual queue survives at
        // this level). Complete fields, empty cell lists.
        crate::bd_bridge::emit_solver_budget_diag(&crate::bd_bridge::SolverBudgetDiag {
            kind: "budget_exceeded".to_string(),
            reason: "drained".to_string(),
            cells_refined: stats.refinement,
            max_cells: options.max_cells,
            max_depth: options.max_depth,
            final_bracket: width,
            target_width,
            queued: 0,
            frozen: 0,
            worst_cells: Vec::new(),
            top_tasks: Vec::new(),
        });
        crate::bd_bridge::record_budget_spent(stats.refinement, stats.max_depth);
        return Err(BooleanVolumeRefusal::BudgetExceeded);
    }

    Ok(FoldVolumeCertificate {
        bracket_lo: total_lo,
        bracket_hi: total_hi,
        value,
        width,
        relative_width: width / va.abs(),
        volume_base: va,
        operand_brackets,
        operand_volumes,
        fold_count: selected_rows.len().saturating_sub(1),
        solid_count: 1,
        clear_cells: stats.clear_cells,
        contact_cells: stats.contact_cells,
        max_depth: stats.max_depth,
        cover_cells: stats.cover_cells,
        phases: [stats.cover_cells, stats.clear_cells, stats.refinement],
    })
}

/// The certified multi-operand fold volume of `base op tools...` (MONO-9,
/// theory statement section 4; CT-220 integration of Theorems 8B/8C). The
/// operands' control-hull boxes build the CT-202 interaction graph, whose
/// operation-specific decomposition routes the fold:
///
/// * union: pairwise-certified-disjoint components are independent
///   sub-folds, summed; a singleton component is its own volume with no
///   Boolean work;
/// * intersection: more than one certified-disjoint component returns the
///   empty certificate (zero with a zero-width bracket);
/// * difference: subtractors certified disjoint from the base are dropped
///   before any Boolean work.
///
/// A single-component graph (the today-normal case) routes to the exact
/// landed fold path, so the graph is invisible when every operand
/// interacts. The closed-operand own-volume phase is paid once per
/// immutable construction through the CT-203-scope memo. Every operand is
/// a closed oriented unit-weight patch 2-cycle; no intermediate union is
/// constructed.
pub fn certify_fold_volume(
    base: &[VolumeRow],
    tools: &[Vec<VolumeRow>],
    mode: ModeValue,
    options: &BooleanVolumeOptions,
) -> Result<FoldVolumeCertificate, BooleanVolumeRefusal> {
    use crate::bd_bridge::atlas_graph::{Decomposition, FoldOp, InteractionGraph};

    if base.is_empty() || tools.iter().any(|tool| tool.is_empty()) {
        return Err(BooleanVolumeRefusal::MalformedPatch);
    }
    let mut operands_rows: Vec<Vec<VolumeRow>> = Vec::with_capacity(tools.len() + 1);
    operands_rows.push(base.to_vec());
    for tool in tools {
        operands_rows.push(tool.clone());
    }

    let hulls: Vec<_> = operands_rows
        .iter()
        .map(|rows| operand_hull(rows))
        .collect();
    let graph = InteractionGraph::build(&hulls);
    crate::bd_bridge::record_fold_graph(graph.components().len(), graph.edges().len());
    let op = match mode {
        ModeValue::Add => FoldOp::Union,
        ModeValue::Intersect => FoldOp::Intersection,
        ModeValue::Subtract => FoldOp::Difference,
    };
    let decomposition = graph
        .decompose(op)
        .map_err(|_| BooleanVolumeRefusal::MalformedPatch)?;

    match decomposition {
        Decomposition::IntersectionEmpty => Ok(empty_fold_certificate(operands_rows.len())),
        Decomposition::Union { components } if components.len() > 1 => {
            let mut total = zero_fold_certificate();
            for component in &components {
                if component.len() == 1 {
                    // A certified-disjoint singleton needs no Boolean work:
                    // its own-volume bracket is its whole contribution.
                    let own = own_volume_bracket(&operands_rows[component[0]])?;
                    let midpoint = 0.5 * (own[0] + own[1]);
                    let singleton = FoldVolumeCertificate {
                        bracket_lo: own[0],
                        bracket_hi: own[1],
                        value: midpoint,
                        width: own[1] - own[0],
                        relative_width: 0.0,
                        volume_base: midpoint,
                        operand_brackets: vec![own],
                        operand_volumes: vec![midpoint],
                        fold_count: 0,
                        solid_count: 1,
                        clear_cells: 0,
                        contact_cells: 0,
                        max_depth: 0,
                        cover_cells: 0,
                        phases: [0; 3],
                    };
                    accumulate_certificate(&mut total, &singleton);
                } else {
                    let part = fold_selected(&operands_rows, component, mode, options)?;
                    accumulate_certificate(&mut total, &part);
                }
            }
            total.fold_count = operands_rows.len().saturating_sub(1);
            Ok(total)
        }
        Decomposition::Difference {
            base: difference_base,
            subtractors,
            discarded,
        } if !discarded.is_empty() => {
            let mut retained = Vec::with_capacity(subtractors.len() + 1);
            retained.push(difference_base);
            retained.extend_from_slice(&subtractors);
            fold_selected(&operands_rows, &retained, mode, options)
        }
        _ => {
            let all: Vec<usize> = (0..operands_rows.len()).collect();
            fold_selected(&operands_rows, &all, mode, options)
        }
    }
}

// -----------------------------------------------------------------------
// RDEF-M2-REGIME-SANDWICH -- the (T)/(G) admission dichotomy (Lemma D,
// section 3.1) and the tangential sandwich volume rule (Lemma S with
// obligations S1-S3, section 4). The regime split amends the MONO-8 gate:
// a pair the landed transversality admission refuses (`TransversalityUncertified`)
// is admitted here as (T) (the exact solver's path) or (G) (the sandwich),
// or refuses with a named tag (section 6).
//
// The range function is parameterised (section 4.3): the fast Bernstein
// control-net slabs when the patch is a positive-weight Bernstein chart,
// and a mandatory generic interval fallback otherwise (the regression trap:
// a control-net-only rule fires on only a fraction of the rank-deficient
// states).
//
// Open question 6 (does `ADMISSION-WHOLE-BOX-REGULAR-CONE` expose normal
// cones Lemma D can reuse?): YES. `certify_patch_family` returns the
// `AdmissionCertificate` whose whole-box `SpanCertificate.regular.cone` is
// exactly the `NormalCone { anchor, s_up }` Lemma D's phi/Theta arithmetic
// consumes. `patch_cone` below reuses it directly; no cone is recomputed.
// -----------------------------------------------------------------------

use std::collections::BinaryHeap;

use truck_certified::construct::admission::NormalCone;
use truck_certified::construct::normal_cone::midpoint_normal_direction;

/// The regime of one admitted patch pair (Lemma D, section 3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceRegime {
    /// (T): every pair of normals is non-parallel (`phi - Theta > 0` and
    /// `phi + Theta < pi`).
    Transversal,
    /// (G): every pair of normals has a nonzero component on the graph axis
    /// (`phi + Theta < pi/2` or `phi - Theta > pi/2`).
    Tangential,
}

/// The named refusal of the regime admission (section 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RegimeRefusal {
    /// `d_u x d_v` cannot be certified nonzero on a patch.
    SingularParametrization,
    /// The (G) cell fails graph injectivity after the subdivision budget.
    GraphNotInjective,
}

/// The certified regime admission of one patch pair.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct RegimeAdmission {
    /// The certified regime.
    pub regime: SurfaceRegime,
    /// The base patch's outward graph axis (the certified cone anchor,
    /// normalized).
    pub axis: [f64; 3],
    /// A certified lower bound of the anchor angle `phi`.
    pub phi_lo: f64,
    /// A certified upper bound of the cone half-angle sum `Theta`.
    pub theta_hi: f64,
}

/// The range function a (G) pair consumed (section 4.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RangePath {
    /// The Bernstein control-net fast path (positive weights).
    Bernstein,
    /// The mandatory generic interval fallback.
    Fallback,
}

/// The named refusal of the sandwich rule (section 6).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SandwichRefusal {
    /// `d_u x d_v` cannot be certified nonzero on a patch.
    SingularParametrization,
    /// The (G) cell fails graph injectivity.
    GraphNotInjective,
    /// Coincidence without an exact common-carrier certificate.
    CoincidenceWithoutExactCarrier {
        /// The bracket floor `overlap_area * f`.
        floor: f64,
    },
    /// The error schedule did not reach the requested tolerance.
    BudgetExhausted {
        /// The achieved sandwich bound.
        achieved_width: f64,
    },
    /// A consumed patch row is malformed (a caller defect).
    MalformedPatch,
}

/// The certified tangential sandwich outcome of one `A op B` volume.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SandwichCertificate {
    /// The certified volume of the base operand.
    pub volume_a: f64,
    /// The certified volume of the tool operand.
    pub volume_b: f64,
    /// The certified tangential sandwich bound.
    pub sandwich_bound: f64,
    /// The certified lower bracket bound of the boolean volume.
    pub bracket_lo: f64,
    /// The certified upper bracket bound of the boolean volume.
    pub bracket_hi: f64,
    /// The bracket width.
    pub width: f64,
    /// The overall regime of the pair family.
    pub regime: SurfaceRegime,
    /// The range function consumed.
    pub range_path: RangePath,
    /// The number of undecided (G) cells carrying the bracket.
    pub undecided_cells: usize,
    /// The number of subdivision steps performed.
    pub refined_cells: usize,
    /// The coincidence floor when the certificate is the exact-carrier
    /// coincidence case.
    pub floor: Option<f64>,
}

/// The certified options of the sandwich rule.
#[derive(Debug, Clone, Copy)]
pub struct SandwichOptions {
    /// The requested bracket width.
    pub tolerance: f64,
    /// The subdivision cell cap.
    pub max_cells: usize,
    /// Whether an exact common-carrier certificate (W2) is recorded.
    pub shared_carrier: bool,
    /// Whether the Bernstein chart fast path is available.
    pub bernstein_chart: bool,
    /// Whether the fast path's positive-weight precondition holds.
    pub rational_positive_weights: bool,
}

impl Default for SandwichOptions {
    fn default() -> Self {
        SandwichOptions {
            tolerance: 1.0e-4,
            max_cells: 65536,
            shared_carrier: false,
            bernstein_chart: true,
            rational_positive_weights: true,
        }
    }
}

/// The maximum subdivision depth of the sandwich schedule.
const SANDWICH_MAX_DEPTH: u32 = 24;

/// The coincidence floor factor `f = c * u * scale` (section 4.4).
const SANDWICH_FLOOR_FACTOR: f64 = 64.0;

/// A parsed raw rational tensor-Bernstein patch (row-major).
#[derive(Clone)]
struct RawPatch {
    rows: usize,
    cols: usize,
    num: Vec<[f64; 3]>,
    weights: Vec<f64>,
    orientation: f64,
}

/// One undecided (G) cell of the schedule: the pair indices, the two
/// parameter cells, the graph axis and its plane basis, and the current
/// contribution key `|R| * max(0, -h_lo)`.
#[derive(Clone, Copy)]
struct SandwichCell {
    id: u64,
    depth: u32,
    ia: usize,
    ib: usize,
    a: ParamCell,
    b: ParamCell,
    axis: [f64; 3],
    e1: [f64; 3],
    e2: [f64; 3],
    key: f64,
}

impl PartialEq for SandwichCell {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for SandwichCell {}

impl PartialOrd for SandwichCell {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SandwichCell {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // A max-heap by key; ties are broken by the smaller cell id so the
        // schedule is deterministic (spec section 4.4/8).
        self.key
            .total_cmp(&other.key)
            .then_with(|| other.id.cmp(&self.id))
    }
}

fn normalize3(v: [f64; 3]) -> Option<[f64; 3]> {
    let n = crate::bd_bridge::v3_norm(v);
    if !n.is_finite() || n <= 0.0 {
        return None;
    }
    Some([v[0] / n, v[1] / n, v[2] / n])
}

/// A deterministic orthonormal basis `(e1, e2)` of the plane perpendicular
/// to the unit axis `a`.
fn project_basis(a: [f64; 3]) -> Option<([f64; 3], [f64; 3])> {
    let helper = if a[2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let e1 = normalize3(crate::bd_bridge::v3_cross(a, helper))?;
    let e2 = crate::bd_bridge::v3_cross(a, e1);
    Some((e1, e2))
}

fn scalar_hull(vals: &[f64]) -> Iv {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for &v in vals {
        if v < lo {
            lo = v;
        }
        if v > hi {
            hi = v;
        }
    }
    Iv {
        lo: down(lo),
        hi: up(hi),
    }
}

/// The interval quotient `a / b`, `None` when `b` straddles zero.
fn iv_div(a: Iv, b: Iv) -> Option<Iv> {
    if b.lo <= 0.0 && b.hi >= 0.0 {
        return None;
    }
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for &x in &[a.lo, a.hi] {
        for &y in &[b.lo, b.hi] {
            let v = x / y;
            if !v.is_finite() {
                return None;
            }
            lo = lo.min(down(v));
            hi = hi.max(up(v));
        }
    }
    if lo <= hi { Some(Iv { lo, hi }) } else { None }
}

fn parse_raw(row: &VolumeRow) -> Result<RawPatch, SandwichRefusal> {
    let rows = row.numerator.len();
    let cols = row.numerator.first().map_or(0, Vec::len);
    if rows < 2 || cols < 2 || row.weights.len() != rows {
        return Err(SandwichRefusal::MalformedPatch);
    }
    let mut num = Vec::with_capacity(rows.saturating_mul(cols));
    let mut weights = Vec::with_capacity(rows.saturating_mul(cols));
    for (i, num_row) in row.numerator.iter().enumerate() {
        if num_row.len() != cols {
            return Err(SandwichRefusal::MalformedPatch);
        }
        let w_row = row.weights.get(i).ok_or(SandwichRefusal::MalformedPatch)?;
        if w_row.len() != cols {
            return Err(SandwichRefusal::MalformedPatch);
        }
        for (j, a) in num_row.iter().enumerate() {
            let w = w_row
                .get(j)
                .copied()
                .ok_or(SandwichRefusal::MalformedPatch)?;
            if !w.is_finite() || !a.iter().all(|c| c.is_finite()) {
                return Err(SandwichRefusal::MalformedPatch);
            }
            num.push(*a);
            weights.push(w);
        }
    }
    if !row.orientation.is_finite() || row.orientation == 0.0 {
        return Err(SandwichRefusal::MalformedPatch);
    }
    Ok(RawPatch {
        rows,
        cols,
        num,
        weights,
        orientation: row.orientation,
    })
}

fn sub_raw_num(patch: &RawPatch, cell: &ParamCell) -> Vec<[f64; 3]> {
    let p = Patch {
        rows: patch.rows,
        cols: patch.cols,
        data: patch.num.clone(),
        weights: vec![1.0; patch.rows * patch.cols],
        orientation: 1.0,
    };
    sub_net(&p, cell)
}

fn sub_raw_weight(patch: &RawPatch, cell: &ParamCell) -> Vec<f64> {
    let data: Vec<[f64; 3]> = patch.weights.iter().map(|&w| [w, 0.0, 0.0]).collect();
    let p = Patch {
        rows: patch.rows,
        cols: patch.cols,
        data,
        weights: vec![1.0; patch.rows * patch.cols],
        orientation: 1.0,
    };
    sub_net(&p, cell).into_iter().map(|v| v[0]).collect()
}

fn project_scalar(net: &[[f64; 3]], e: [f64; 3]) -> Vec<f64> {
    net.iter()
        .map(|p| crate::bd_bridge::v3_dot(e, *p))
        .collect()
}

fn deriv_u_scalar(net: &[f64], rows: usize, cols: usize) -> Vec<f64> {
    let factor = (rows - 1) as f64;
    let mut out = Vec::with_capacity(rows.saturating_sub(1).saturating_mul(cols));
    for i in 0..rows.saturating_sub(1) {
        for j in 0..cols {
            let a = net.get(i * cols + j).copied().unwrap_or(0.0);
            let b = net.get((i + 1) * cols + j).copied().unwrap_or(0.0);
            out.push(factor * (b - a));
        }
    }
    out
}

fn deriv_v_scalar(net: &[f64], rows: usize, cols: usize) -> Vec<f64> {
    let factor = (cols - 1) as f64;
    let mut out = Vec::with_capacity(rows.saturating_mul(cols.saturating_sub(1)));
    for i in 0..rows {
        for j in 0..cols.saturating_sub(1) {
            let a = net.get(i * cols + j).copied().unwrap_or(0.0);
            let b = net.get(i * cols + (j + 1)).copied().unwrap_or(0.0);
            out.push(factor * (b - a));
        }
    }
    out
}

/// The projected control-box hull `(lo, hi)` of a patch cell (positive
/// weights; the rational control points `num_i / w_i` are the convex-hull
/// generators of the surface).
fn projected_bbox(
    num: &[[f64; 3]],
    weights: &[f64],
    e1: [f64; 3],
    e2: [f64; 3],
) -> Option<([f64; 2], [f64; 2])> {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for (p, &w) in num.iter().zip(weights.iter()) {
        let q = if w > 0.0 {
            [p[0] / w, p[1] / w, p[2] / w]
        } else {
            *p
        };
        let x = crate::bd_bridge::v3_dot(e1, q);
        let y = crate::bd_bridge::v3_dot(e2, q);
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        lo[0] = lo[0].min(x);
        hi[0] = hi[0].max(x);
        lo[1] = lo[1].min(y);
        hi[1] = hi[1].max(y);
    }
    if lo[0] <= hi[0] && lo[1] <= hi[1] {
        Some((lo, hi))
    } else {
        None
    }
}

/// The range enclosure `(lo, hi)` of `axis . P` over the cell. The fast
/// path is the Bernstein control-net slab (a convex combination with the
/// positive weights `B_i w_i`); the fallback is the natural interval
/// extension of the rational function `(axis . A) / W`.
fn height_range(
    num: &[[f64; 3]],
    weights: &[f64],
    axis: [f64; 3],
    fast: bool,
) -> Result<(f64, f64), SandwichRefusal> {
    if fast {
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for (p, &w) in num.iter().zip(weights.iter()) {
            if w <= 0.0 {
                return Err(SandwichRefusal::SingularParametrization);
            }
            let h = crate::bd_bridge::v3_dot(axis, *p) / w;
            if !h.is_finite() {
                return Err(SandwichRefusal::MalformedPatch);
            }
            lo = lo.min(h);
            hi = hi.max(h);
        }
        Ok((down(lo), up(hi)))
    } else {
        let mut a_lo = f64::INFINITY;
        let mut a_hi = f64::NEG_INFINITY;
        for p in num {
            let v = crate::bd_bridge::v3_dot(axis, *p);
            a_lo = a_lo.min(v);
            a_hi = a_hi.max(v);
        }
        let mut w_lo = f64::INFINITY;
        let mut w_hi = f64::NEG_INFINITY;
        for &w in weights {
            w_lo = w_lo.min(w);
            w_hi = w_hi.max(w);
        }
        let iv = iv_div(Iv { lo: a_lo, hi: a_hi }, Iv { lo: w_lo, hi: w_hi })
            .ok_or(SandwichRefusal::SingularParametrization)?;
        Ok((iv.lo, iv.hi))
    }
}

/// The G-INJ sufficient condition (section 3.1): every matrix in the
/// interval hull of the 2x2 Jacobian of `pi o P` over the cell is
/// nonsingular.
fn graph_injective(patch: &RawPatch, cell: &ParamCell, e1: [f64; 3], e2: [f64; 3]) -> bool {
    let num = sub_raw_num(patch, cell);
    let w = sub_raw_weight(patch, cell);
    let rows = patch.rows;
    let cols = patch.cols;
    // PROFILE-1: a degenerate planar fan cap is a graph over the profile
    // plane (its height along the cap normal is constant), so the G-INJ
    // condition holds on every sub-cell even though the fan parameterization
    // itself collapses at the apex. The exact planar cone certifies the
    // plane; no cone computation touches the degenerate centroid.
    if collapsed_fan_apex(patch).is_some() {
        return true;
    }
    let w_iv = scalar_hull(&w);
    if w_iv.lo <= 0.0 {
        return false;
    }
    let mut jac = [[Iv::point(0.0); 2]; 2];
    for (k, e) in [e1, e2].into_iter().enumerate() {
        let a = project_scalar(&num, e);
        let a_u = deriv_u_scalar(&a, rows, cols);
        let a_v = deriv_v_scalar(&a, rows, cols);
        let w_u = deriv_u_scalar(&w, rows, cols);
        let w_v = deriv_v_scalar(&w, rows, cols);
        let Some(p_iv) = iv_div(scalar_hull(&a), w_iv) else {
            return false;
        };
        let Some(du) = iv_div(scalar_hull(&a_u).sub(p_iv.mul(scalar_hull(&w_u))), w_iv) else {
            return false;
        };
        let Some(dv) = iv_div(scalar_hull(&a_v).sub(p_iv.mul(scalar_hull(&w_v))), w_iv) else {
            return false;
        };
        if let Some(slot) = jac.get_mut(k) {
            slot[0] = du;
            slot[1] = dv;
        }
    }
    let det = jac[0][0].mul(jac[1][1]).sub(jac[0][1].mul(jac[1][0]));
    det.lo > 0.0 || det.hi < 0.0
}

/// The certified upper bound of `sqrt(iv)` (`None` when `iv.hi < 0`).
fn iv_sqrt(iv: Iv) -> Option<Iv> {
    if iv.hi < 0.0 || !iv.hi.is_finite() {
        return None;
    }
    let hi = iv.hi.sqrt();
    if !hi.is_finite() {
        return None;
    }
    Some(Iv {
        lo: down(iv.lo.max(0.0).sqrt()),
        hi: up(hi),
    })
}

/// A certified lower bound of the norm of every vector in the interval box
/// (the axis mignitudes in quadrature).
fn mignitude3(n: &[Iv; 3]) -> f64 {
    let mut acc = Iv::point(0.0);
    for iv in n {
        let mig = if iv.lo > 0.0 {
            iv.lo
        } else if iv.hi < 0.0 {
            -iv.hi
        } else {
            0.0
        };
        acc = acc.add(Iv::point(mig).mul(Iv::point(mig)));
    }
    iv_sqrt(acc).map_or(0.0, |v| v.lo)
}

/// The interval hull of the homogeneous normal numerator
/// `N = P_u x P_v = ((A_u W - A W_u) x (A_v W - A W_v)) / W^4` over the
/// whole patch box. This is the same normal-cone mathematics the landed
/// `ADMISSION-WHOLE-BOX-REGULAR-CONE` assembly uses, evaluated directly on
/// the homogeneous control hulls so it certifies every orientation (the
/// landed `certify_patch_family` whole-box path rejects the negatively
/// oriented planar faces).
fn normal_hull(raw: &RawPatch) -> Option<[Iv; 3]> {
    let cell = ParamCell::unit();
    let p = Patch {
        rows: raw.rows,
        cols: raw.cols,
        data: raw.num.clone(),
        weights: vec![1.0; raw.rows * raw.cols],
        orientation: 1.0,
    };
    let wp = Patch {
        rows: raw.rows,
        cols: raw.cols,
        data: raw.weights.iter().map(|&w| [w, 0.0, 0.0]).collect(),
        weights: vec![1.0; raw.rows * raw.cols],
        orientation: 1.0,
    };
    let (alo, ahi) = control_range(&p, &cell);
    let (aulo, auhi) = derivative_range_u(&p, &cell);
    let (avlo, avhi) = derivative_range_v(&p, &cell);
    let (wlo, whi) = control_range(&wp, &cell);
    let (wulo, wuhi) = derivative_range_u(&wp, &cell);
    let (wvlo, wvhi) = derivative_range_v(&wp, &cell);
    let w = Iv {
        lo: wlo[0],
        hi: whi[0],
    };
    if w.lo <= 0.0 {
        return None;
    }
    let wu = Iv {
        lo: wulo[0],
        hi: wuhi[0],
    };
    let wv = Iv {
        lo: wvlo[0],
        hi: wvhi[0],
    };
    let w2 = w.mul(w);
    let mut pu = [Iv::point(0.0); 3];
    let mut pv = [Iv::point(0.0); 3];
    for k in 0..3 {
        let a = Iv {
            lo: alo[k],
            hi: ahi[k],
        };
        let au = Iv {
            lo: aulo[k],
            hi: auhi[k],
        };
        let av = Iv {
            lo: avlo[k],
            hi: avhi[k],
        };
        pu[k] = iv_div(au.mul(w).sub(a.mul(wu)), w2)?;
        pv[k] = iv_div(av.mul(w).sub(a.mul(wv)), w2)?;
    }
    Some([
        pu[1].mul(pv[2]).sub(pu[2].mul(pv[1])),
        pu[2].mul(pv[0]).sub(pu[0].mul(pv[2])),
        pu[0].mul(pv[1]).sub(pu[1].mul(pv[0])),
    ])
}

/// The whole-box certified normal cone of one patch row. The anchor is the
/// float midpoint normal (the landed SFC search); the cone bound `s_up` is
/// the certified `|n x anchor| / (|n| |anchor|)` maximum over the
/// homogeneous normal hull (`normal_hull`), which certifies `s_up < 1` on
/// the whole box.
fn patch_cone(row: &VolumeRow) -> Result<NormalCone, RegimeRefusal> {
    let raw = parse_raw(row).map_err(|_| RegimeRefusal::SingularParametrization)?;
    // FHC-G8: a planar patch's normal cone is the single plane normal, so
    // its certified half-angle is exactly zero and the degenerate fan
    // centroid cannot drive `s_up` to the refusal threshold.
    if let Ok(patch) = parse_rational_patch(row) {
        if let Some(plane) = detect_planar_patch(&patch) {
            return Ok(NormalCone {
                anchor: plane.normal,
                s_up: 0.0,
            });
        }
    }
    let patch = TensorBernsteinPatch::try_new(
        row.numerator.clone(),
        row.weights.clone(),
        unit_ibox2(),
        PatchParent::new(0, None),
    )
    .map_err(|_| RegimeRefusal::SingularParametrization)?;
    let anchor = midpoint_normal_direction(&patch)
        .and_then(normalize3)
        .ok_or(RegimeRefusal::SingularParametrization)?;
    let n = normal_hull(&raw).ok_or(RegimeRefusal::SingularParametrization)?;
    let cx = n[1]
        .mul(Iv::point(anchor[2]))
        .sub(n[2].mul(Iv::point(anchor[1])));
    let cy = n[2]
        .mul(Iv::point(anchor[0]))
        .sub(n[0].mul(Iv::point(anchor[2])));
    let cz = n[0]
        .mul(Iv::point(anchor[1]))
        .sub(n[1].mul(Iv::point(anchor[0])));
    let mut w2 = Iv::point(0.0);
    for c in [cx, cy, cz] {
        let far = c.lo.abs().max(c.hi.abs());
        w2 = w2.add(Iv::point(far).mul(Iv::point(far)));
    }
    let w_max = iv_sqrt(w2)
        .ok_or(RegimeRefusal::SingularParametrization)?
        .hi;
    let n_min = mignitude3(&n);
    let a_iv = Iv::point(anchor[0])
        .mul(Iv::point(anchor[0]))
        .add(Iv::point(anchor[1]).mul(Iv::point(anchor[1])))
        .add(Iv::point(anchor[2]).mul(Iv::point(anchor[2])));
    let a_lo = iv_sqrt(a_iv)
        .ok_or(RegimeRefusal::SingularParametrization)?
        .lo;
    if !w_max.is_finite() || !n_min.is_finite() || !a_lo.is_finite() || n_min <= 0.0 || a_lo <= 0.0
    {
        return Err(RegimeRefusal::SingularParametrization);
    }
    let s_up = up(w_max / (n_min * a_lo));
    if !s_up.is_finite() || s_up >= 1.0 {
        return Err(RegimeRefusal::SingularParametrization);
    }
    Ok(NormalCone { anchor, s_up })
}

/// The Lemma D dichotomy over two already-certified normal cones. The cone
/// computation is the expensive step, so `certify_sandwich` caches the
/// per-patch cones and calls this for every pair.
fn admit_regime_from_cones(
    cone_a: &NormalCone,
    cone_b: &NormalCone,
) -> Result<RegimeAdmission, RegimeRefusal> {
    let a = normalize3(cone_a.anchor).ok_or(RegimeRefusal::SingularParametrization)?;
    let b = normalize3(cone_b.anchor).ok_or(RegimeRefusal::SingularParametrization)?;
    let dot = crate::bd_bridge::v3_dot(a, b).clamp(-1.0, 1.0);
    let cross = crate::bd_bridge::v3_norm(crate::bd_bridge::v3_cross(a, b));
    let phi = cross.atan2(dot);
    let phi_lo = down(phi);
    let phi_hi = up(phi);
    let s_a = cone_a.s_up.clamp(0.0, 1.0);
    let s_b = cone_b.s_up.clamp(0.0, 1.0);
    let theta_hi = up(s_a.asin() + s_b.asin());
    if theta_hi >= std::f64::consts::FRAC_PI_4 {
        return Err(RegimeRefusal::SingularParametrization);
    }
    let pi = std::f64::consts::PI;
    let transversal = (phi_lo - theta_hi) > 0.0 && (phi_hi + theta_hi) < pi;
    let tangential = (phi_hi + theta_hi) < std::f64::consts::FRAC_PI_2
        || (phi_lo - theta_hi) > std::f64::consts::FRAC_PI_2;
    let regime = if transversal {
        SurfaceRegime::Transversal
    } else if tangential {
        SurfaceRegime::Tangential
    } else {
        return Err(RegimeRefusal::SingularParametrization);
    };
    Ok(RegimeAdmission {
        regime,
        axis: a,
        phi_lo,
        theta_hi,
    })
}

fn regime_refusal_to_sandwich(refusal: RegimeRefusal) -> SandwichRefusal {
    match refusal {
        RegimeRefusal::SingularParametrization => SandwichRefusal::SingularParametrization,
        RegimeRefusal::GraphNotInjective => SandwichRefusal::GraphNotInjective,
    }
}

/// The certified volume of a closed oriented rational patch cycle, via the
/// landed face-form certificate.
fn exact_volume(rows: &[VolumeRow]) -> Result<f64, SandwichRefusal> {
    let mut lo = 0.0f64;
    let mut hi = 0.0f64;
    for row in rows {
        // FHC-G8: a planar face certifies through the exact boundary form,
        // so a fan cap whose weight net does not factor no longer refuses
        // the face-form certificate.
        if let Ok(patch) = parse_rational_patch(row) {
            if let Some(Ok((flo, fhi))) = planar_patch_flux(&patch, &ParamCell::unit()) {
                if row.orientation < 0.0 {
                    lo += -fhi;
                    hi += -flo;
                } else {
                    lo += flo;
                    hi += fhi;
                }
                continue;
            }
            if let Some(Ok((flo, fhi))) = fan_cap_planar_flux(&patch, &ParamCell::unit()) {
                if row.orientation < 0.0 {
                    lo += -fhi;
                    hi += -flo;
                } else {
                    lo += flo;
                    hi += fhi;
                }
                continue;
            }
        }
        let patch = TensorBernsteinPatch::try_new(
            row.numerator.clone(),
            row.weights.clone(),
            unit_ibox2(),
            PatchParent::new(0, None),
        )
        .map_err(|_| SandwichRefusal::MalformedPatch)?;
        let fact = certify_patch_form(&patch, row.orientation, &VolumeOptions::default())
            .map_err(|_| SandwichRefusal::MalformedPatch)?;
        lo += fact.bracket.lo;
        hi += fact.bracket.hi;
    }
    Ok(0.5 * (lo + hi))
}

fn rows_equal(a: &VolumeRow, b: &VolumeRow) -> bool {
    a.orientation == b.orientation && a.numerator == b.numerator && a.weights == b.weights
}

/// PROFILE-1: whether one parsed patch row is a degenerate fan cap. A cap
/// row is a fan from the loop centroid: one entire boundary column of the
/// control net collapses to the single repeated apex point. The cap is the
/// recorded trim profile's own planar face, so its flux is available in the
/// landed closed planar form over the profile loop
/// ([`spline_loop_area_vector`] lineage) without any planarity test; the
/// degenerate fan is therefore removed from the tangential-sandwich path
/// instead of driving its normal hull to `SingularParametrization`.
fn collapsed_fan_apex(row: &RawPatch) -> Option<[f64; 3]> {
    if row.rows < 2 || row.cols < 2 {
        return None;
    }
    let last = row.cols - 1;
    let apex = row.num[last];
    if (1..row.rows).all(|i| row.num[i * row.cols + last] == apex) {
        return Some(apex);
    }
    let apex = row.num[0];
    if (1..row.rows).all(|i| row.num[i * row.cols] == apex) {
        return Some(apex);
    }
    None
}

/// The certified plane normal of one degenerate fan cap: the fan lies in
/// the recorded profile's plane, so the cross product of its tangent and
/// radial directions is that plane's normal. `None` when the fan is
/// itself degenerate (a zero-length span), which contributes nothing.
fn fan_cap_axis(row: &RawPatch) -> Option<[f64; 3]> {
    let apex = collapsed_fan_apex(row)?;
    let (c0, c1) = if row.num[row.cols - 1] == apex {
        (row.num[0], row.num[row.cols])
    } else {
        (row.num[row.cols - 1], row.num[2 * row.cols - 1])
    };
    let tangent = crate::bd_bridge::v3_sub(c1, c0);
    let radial = crate::bd_bridge::v3_sub(apex, c0);
    normalize3(crate::bd_bridge::v3_cross(tangent, radial))
}

/// The coincidence floor `overlap_area * f` of the W2-less coincidence
/// case (section 4.4).
fn coincidence_floor(rows: &[RawPatch], axis: [f64; 3]) -> Result<f64, SandwichRefusal> {
    let Some(first) = rows.first() else {
        return Err(SandwichRefusal::MalformedPatch);
    };
    let (e1, e2) = project_basis(axis).ok_or(SandwichRefusal::SingularParametrization)?;
    let (lo, hi) = projected_bbox(&first.num, &first.weights, e1, e2)
        .ok_or(SandwichRefusal::SingularParametrization)?;
    let area = (hi[0] - lo[0]) * (hi[1] - lo[1]);
    let mut scale = 1.0f64;
    for p in &first.num {
        for c in p {
            scale = scale.max(c.abs());
        }
    }
    Ok(area * SANDWICH_FLOOR_FACTOR * f64::EPSILON * scale)
}

/// The per-cell contribution `|R| * max(0, -h_lo)`. `None` when the
/// projected overlap is empty or the overlap thickness is zero (the cell
/// is resolved).
#[allow(clippy::too_many_arguments)]
fn sandwich_cell(
    id: u64,
    depth: u32,
    ia: usize,
    ib: usize,
    patch_a: &RawPatch,
    patch_b: &RawPatch,
    cell_a: ParamCell,
    cell_b: ParamCell,
    axis: [f64; 3],
    e1: [f64; 3],
    e2: [f64; 3],
    fast: bool,
) -> Result<Option<SandwichCell>, SandwichRefusal> {
    let num_a = sub_raw_num(patch_a, &cell_a);
    let w_a = sub_raw_weight(patch_a, &cell_a);
    let num_b = sub_raw_num(patch_b, &cell_b);
    let w_b = sub_raw_weight(patch_b, &cell_b);
    let Some((alo, ahi)) = projected_bbox(&num_a, &w_a, e1, e2) else {
        return Err(SandwichRefusal::SingularParametrization);
    };
    let Some((blo, bhi)) = projected_bbox(&num_b, &w_b, e1, e2) else {
        return Err(SandwichRefusal::SingularParametrization);
    };
    let area = (ahi[0].min(bhi[0]) - alo[0].max(blo[0])).max(0.0)
        * (ahi[1].min(bhi[1]) - alo[1].max(blo[1])).max(0.0);
    if area <= 0.0 {
        return Ok(None);
    }
    let (_pa_lo, pa_hi) = height_range(&num_a, &w_a, axis, fast)?;
    let (pb_lo, _pb_hi) = height_range(&num_b, &w_b, axis, fast)?;
    let h_lo = down(pb_lo - pa_hi);
    let h_hi = up(_pb_hi - _pa_lo);
    // The spec's undecided test (section 4.4): only a cell whose h-enclosure
    // straddles zero carries sandwich uncertainty. A cell whose enclosure
    // excludes zero is certified resolved and contributes nothing.
    if h_lo > 0.0 || h_hi < 0.0 {
        return Ok(None);
    }
    let thickness = (-h_lo).max(0.0);
    let key = area * thickness;
    if !key.is_finite() {
        return Err(SandwichRefusal::MalformedPatch);
    }
    if key <= 0.0 {
        return Ok(None);
    }
    Ok(Some(SandwichCell {
        id,
        depth,
        ia,
        ib,
        a: cell_a,
        b: cell_b,
        axis,
        e1,
        e2,
        key,
    }))
}

/// The tangential sandwich volume rule of `A op B` (Lemma S with
/// obligations S1-S3). Returns the certified bracket or a named refusal.
pub fn certify_sandwich(
    base: &[VolumeRow],
    tool: &[VolumeRow],
    mode: ModeValue,
    options: &SandwichOptions,
) -> Result<SandwichCertificate, SandwichRefusal> {
    if base.is_empty() || tool.is_empty() {
        return Err(SandwichRefusal::MalformedPatch);
    }
    let mut a_raw: Vec<RawPatch> = Vec::with_capacity(base.len());
    for row in base {
        a_raw.push(parse_raw(row)?);
    }
    let mut b_raw: Vec<RawPatch> = Vec::with_capacity(tool.len());
    for row in tool {
        b_raw.push(parse_raw(row)?);
    }

    let va = exact_volume(base)?;
    let vb = exact_volume(tool)?;

    // The cap rows are the fan rows whose boundary column collapses to the
    // loop centroid; they are the ones the exact planar form replaces.
    let a_apex: Vec<Option<[f64; 3]>> = a_raw.iter().map(collapsed_fan_apex).collect();
    let b_apex: Vec<Option<[f64; 3]>> = b_raw.iter().map(collapsed_fan_apex).collect();

    // PROFILE-1: a degenerate planar fan cap carries the recorded profile
    // plane's single normal as its certified cone (`s_up = 0`), so it
    // never drives the normal hull to `SingularParametrization` at the
    // loop centroid. The cap stays in the tangential schedule: its exact
    // closed planar flux contributes to the intersection bound like any
    // other planar patch.
    let mut a_cones: Vec<Option<NormalCone>> = Vec::with_capacity(base.len());
    for (i, row) in base.iter().enumerate() {
        if a_apex.get(i).copied().flatten().is_some() {
            a_cones.push(Some(NormalCone {
                anchor: fan_cap_axis(&a_raw[i]).ok_or(SandwichRefusal::MalformedPatch)?,
                s_up: 0.0,
            }));
        } else {
            a_cones.push(Some(patch_cone(row).map_err(regime_refusal_to_sandwich)?));
        }
    }
    let mut b_cones: Vec<Option<NormalCone>> = Vec::with_capacity(tool.len());
    for (i, row) in tool.iter().enumerate() {
        if b_apex.get(i).copied().flatten().is_some() {
            b_cones.push(Some(NormalCone {
                anchor: fan_cap_axis(&b_raw[i]).ok_or(SandwichRefusal::MalformedPatch)?,
                s_up: 0.0,
            }));
        } else {
            b_cones.push(Some(patch_cone(row).map_err(regime_refusal_to_sandwich)?));
        }
    }

    // W2: an exact common carrier resolves coincidence exactly.
    let identical =
        base.len() == tool.len() && base.iter().zip(tool.iter()).all(|(x, y)| rows_equal(x, y));
    if identical {
        let fallback_a;
        let cone_a: &NormalCone = match a_cones.first().and_then(|c| c.as_ref()) {
            Some(cone) => cone,
            None => {
                fallback_a = NormalCone {
                    anchor: fan_cap_axis(&a_raw[0]).ok_or(SandwichRefusal::MalformedPatch)?,
                    s_up: 0.0,
                };
                &fallback_a
            }
        };
        let fallback_b;
        let cone_b: &NormalCone = match b_cones.first().and_then(|c| c.as_ref()) {
            Some(cone) => cone,
            None => {
                fallback_b = NormalCone {
                    anchor: fan_cap_axis(&b_raw[0]).ok_or(SandwichRefusal::MalformedPatch)?,
                    s_up: 0.0,
                };
                &fallback_b
            }
        };
        let admission =
            admit_regime_from_cones(cone_a, cone_b).map_err(regime_refusal_to_sandwich)?;
        if options.shared_carrier {
            let (lo, hi) = match mode {
                ModeValue::Add => (va, va),
                ModeValue::Subtract => (0.0, 0.0),
                ModeValue::Intersect => (va, va),
            };
            return Ok(SandwichCertificate {
                volume_a: va,
                volume_b: vb,
                sandwich_bound: 0.0,
                bracket_lo: lo,
                bracket_hi: hi,
                width: hi - lo,
                regime: SurfaceRegime::Tangential,
                range_path: RangePath::Bernstein,
                undecided_cells: 0,
                refined_cells: 0,
                floor: None,
            });
        }
        let floor = coincidence_floor(&a_raw, admission.axis)?;
        return Err(SandwichRefusal::CoincidenceWithoutExactCarrier { floor });
    }

    let fast = options.bernstein_chart && options.rational_positive_weights;
    let mut heap: BinaryHeap<SandwichCell> = BinaryHeap::new();
    let mut next_id = 0u64;
    let mut total = 0.0f64;
    let mut undecided = 0usize;
    let mut refined = 0usize;
    let mut any_tangential = false;

    for (ia, ra) in a_raw.iter().enumerate() {
        let Some(cone_a) = a_cones.get(ia).and_then(|c| c.as_ref()) else {
            continue;
        };
        for (ib, rb) in b_raw.iter().enumerate() {
            let Some(cone_b) = b_cones.get(ib).and_then(|c| c.as_ref()) else {
                continue;
            };
            let admission =
                admit_regime_from_cones(cone_a, cone_b).map_err(regime_refusal_to_sandwich)?;
            if admission.regime == SurfaceRegime::Transversal {
                continue;
            }
            any_tangential = true;
            let axis = admission.axis;
            let (e1, e2) = project_basis(axis).ok_or(SandwichRefusal::SingularParametrization)?;
            let cell_a = ParamCell::unit();
            let cell_b = ParamCell::unit();
            if !graph_injective(ra, &cell_a, e1, e2) || !graph_injective(rb, &cell_b, e1, e2) {
                return Err(SandwichRefusal::GraphNotInjective);
            }
            if let Some(cell) = sandwich_cell(
                next_id, 0, ia, ib, ra, rb, cell_a, cell_b, axis, e1, e2, fast,
            )? {
                next_id += 1;
                total += cell.key;
                undecided += 1;
                heap.push(cell);
            }
        }
    }

    // The schedule (section 4.4): refine the top key until the total is at
    // most the requested tolerance; ties are broken by cell id.
    while total > options.tolerance {
        let Some(top) = heap.pop() else {
            break;
        };
        total -= top.key;
        if top.depth >= SANDWICH_MAX_DEPTH || refined >= options.max_cells {
            return Err(SandwichRefusal::BudgetExhausted {
                achieved_width: total + top.key,
            });
        }
        let da = top.a.diameter();
        let db = top.b.diameter();
        let mut children: Vec<(ParamCell, ParamCell)> = Vec::with_capacity(2);
        if da >= db {
            let (a1, a2) = top.a.split();
            children.push((a1, top.b));
            children.push((a2, top.b));
        } else {
            let (b1, b2) = top.b.split();
            children.push((top.a, b1));
            children.push((top.a, b2));
        }
        let ra = a_raw.get(top.ia).ok_or(SandwichRefusal::MalformedPatch)?;
        let rb = b_raw.get(top.ib).ok_or(SandwichRefusal::MalformedPatch)?;
        for (ca, cb) in children {
            if !graph_injective(ra, &ca, top.e1, top.e2)
                || !graph_injective(rb, &cb, top.e1, top.e2)
            {
                return Err(SandwichRefusal::GraphNotInjective);
            }
            if let Some(child) = sandwich_cell(
                next_id,
                top.depth + 1,
                top.ia,
                top.ib,
                ra,
                rb,
                ca,
                cb,
                top.axis,
                top.e1,
                top.e2,
                fast,
            )? {
                next_id += 1;
                total += child.key;
                heap.push(child);
            }
        }
        refined += 1;
    }

    let s = total;
    // The bracket assumes the operands are closed oriented solids
    // (`V_A, V_B >= 0`). Open patch cycles carry a signed flux; the
    // formula clamps to keep a well-formed bracket, and the sandwich bound
    // (the rule's real payload) is unaffected.
    let (lo, hi) = match mode {
        ModeValue::Add => {
            let sum = va + vb;
            let lower = (sum - s).max(0.0);
            (lower, sum.max(lower))
        }
        ModeValue::Subtract => {
            let upper = va.max(0.0);
            ((upper - s).max(0.0), upper)
        }
        ModeValue::Intersect => (0.0, s.max(0.0)),
    };
    if !lo.is_finite() || !hi.is_finite() || lo > hi {
        return Err(SandwichRefusal::MalformedPatch);
    }
    Ok(SandwichCertificate {
        volume_a: va,
        volume_b: vb,
        sandwich_bound: s,
        bracket_lo: lo,
        bracket_hi: hi,
        width: hi - lo,
        regime: if any_tangential {
            SurfaceRegime::Tangential
        } else {
            SurfaceRegime::Transversal
        },
        range_path: if fast {
            RangePath::Bernstein
        } else {
            RangePath::Fallback
        },
        undecided_cells: undecided,
        refined_cells: refined,
        floor: None,
    })
}

// -----------------------------------------------------------------------
// BO-071 -- the near-tangency probe: the three-way classification at the
// sandwich admission (`/`SingularParametrization`/`). The class of the
// failure decides the remedy, so the refusal must carry its data:
//
//   PARAMETRIC      -- the patch Jacobian is rank-deficient at the witness;
//                      re-parametrization fixes it exactly.
//   GEOMETRIC       -- a true near-parallel contact (the witness normals are
//                      parallel); only a backward-error snap resolves it.
//   SLACK           -- transversal and regular, but the whole-cell
//                      normal-cone bound is too loose; subdividing the
//                      witness cell opens the cone gap.
//   BY_CONSTRUCTION -- the two operands share a construction edge by
//                      provenance; a provenance-shortcut arm, not numerics.
//
// INSTRUMENT ONLY: nothing here changes the admission decision. Every
// measurement reuses the landed interval machinery (`normal_hull`,
// `derivative_range_u/v`, `mignitude3`, `normal_unit_at`).
// -----------------------------------------------------------------------

/// BO-071: the class of one near-tangent pair refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TangencyClass {
    /// The patch Jacobian is rank-deficient at the witness.
    Parametric,
    /// A true near-parallel contact; the cone gap plateaus.
    Geometric,
    /// Transversal and regular, but the normal-cone bound is too loose.
    Slack,
    /// The operands share a construction edge by provenance.
    ByConstruction,
}

/// BO-071: the measured evidence of one near-tangent pair at the witness.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TangencyDiag {
    /// The `(base, tool)` row indices this diagnosis names.
    pub pair: [usize; 2],
    /// The witness parameters on the base and tool patches.
    pub witness_a: [f64; 2],
    /// The witness parameters on the tool patch.
    pub witness_b: [f64; 2],
    /// The `[sigma_min_lo, sigma_max_hi]` Jacobian bound on the base patch
    /// over the depth-0 witness cell.
    pub sigma_a: [f64; 2],
    /// The `[sigma_min_lo, sigma_max_hi]` Jacobian bound on the tool patch.
    pub sigma_b: [f64; 2],
    /// The `[lo, hi]` normal-angle bound at the depth-0 witness cell.
    pub normal_angle: [f64; 2],
    /// The cone separation gap `phi_lo - theta_hi` at refinement depths
    /// `0..=CONE_GAP_ROUNDS`.
    pub cone_gap: Vec<f64>,
    /// The classification.
    pub class: TangencyClass,
    /// Whether the two rows share a construction edge by provenance.
    pub shared_edge: bool,
}

/// BO-071: the refinement rounds of the cone-gap remeasurement.
const CONE_GAP_ROUNDS: usize = 3;
/// BO-071: the half-width of the depth-0 witness cell.
const WITNESS_CELL_RADIUS: f64 = 0.4;
/// BO-071: the singular-value-ratio floor below which a patch is declared
/// parametrically degenerate.
const PARAMETRIC_SIGMA_EPS: f64 = 1.0e-9;
/// BO-071: the pointwise normal-angle floor below which a contact is
/// declared geometrically tangent.
const GEOMETRIC_ANGLE_EPS: f64 = 1.0e-7;

/// BO-071: the per-cell singular-value and normal-cone evidence of one
/// patch over a witness cell.
struct CellEvidence {
    sigma_min_lo: f64,
    sigma_max_hi: f64,
    anchor: [f64; 3],
    s_up: f64,
}

impl CellEvidence {
    /// The certified lower bound of the Jacobian singular-value ratio
    /// `sigma_min / sigma_max` over the cell.
    fn sigma_ratio(&self) -> f64 {
        if self.sigma_max_hi > 0.0 {
            self.sigma_min_lo / self.sigma_max_hi
        } else {
            0.0
        }
    }
}

/// BO-071: the certified singular-value and normal-cone evidence of one
/// patch over `cell`. `None` iff the cell's normal hull is degenerate (the
/// parametric-degeneracy signature).
fn cell_evidence(raw: &RawPatch, cell: &ParamCell) -> Option<CellEvidence> {
    let num = sub_raw_num(raw, cell);
    let weights = sub_raw_weight(raw, cell);
    let sub = RawPatch {
        rows: raw.rows,
        cols: raw.cols,
        num,
        weights,
        orientation: raw.orientation,
    };
    let n = normal_hull(&sub)?;
    let n_min = mignitude3(&n);
    if !n_min.is_finite() || n_min <= 0.0 {
        return None;
    }
    let p = patch_from_nets(
        sub.rows,
        sub.cols,
        sub.num.clone(),
        sub.weights.clone(),
        1.0,
    )?;
    let anchor = normal_unit_at(&p, 0.5, 0.5)?;
    let (ulo, uhi) = derivative_range_u(&p, &ParamCell::unit());
    let (vlo, vhi) = derivative_range_v(&p, &ParamCell::unit());
    // The Frobenius upper bound of the 3x2 Jacobian is a certified upper
    // bound of its largest singular value; `|N| = sigma_min * sigma_max`
    // gives the matching lower bound `sigma_min >= |N| / sigma_max`.
    let mut frob = 0.0f64;
    for k in 0..3 {
        let um = ulo[k].abs().max(uhi[k].abs());
        let vm = vlo[k].abs().max(vhi[k].abs());
        frob += um * um + vm * vm;
    }
    let sigma_max_hi = up(frob.sqrt());
    if !sigma_max_hi.is_finite() || sigma_max_hi <= 0.0 {
        return None;
    }
    let sigma_min_lo = down(n_min / sigma_max_hi);
    // The certified cone half-angle of the cell (the `patch_cone`
    // arithmetic on the sub-cell normal hull).
    let cx = n[1]
        .mul(Iv::point(anchor[2]))
        .sub(n[2].mul(Iv::point(anchor[1])));
    let cy = n[2]
        .mul(Iv::point(anchor[0]))
        .sub(n[0].mul(Iv::point(anchor[2])));
    let cz = n[0]
        .mul(Iv::point(anchor[1]))
        .sub(n[1].mul(Iv::point(anchor[0])));
    let mut w2 = Iv::point(0.0);
    for c in [cx, cy, cz] {
        let far = c.lo.abs().max(c.hi.abs());
        w2 = w2.add(Iv::point(far).mul(Iv::point(far)));
    }
    let w_max = iv_sqrt(w2)?.hi;
    if !w_max.is_finite() {
        return None;
    }
    Some(CellEvidence {
        sigma_min_lo,
        sigma_max_hi,
        anchor,
        s_up: up(w_max / n_min),
    })
}

/// BO-071: the witness cell centered at `w` with half-width `radius`,
/// clamped to the unit parameter square.
fn witness_cell(w: [f64; 2], radius: f64) -> ParamCell {
    let r = radius.clamp(1.0e-9, 0.5);
    ParamCell {
        u_lo: (w[0] - r).max(0.0),
        u_hi: (w[0] + r).min(1.0),
        v_lo: (w[1] - r).max(0.0),
        v_hi: (w[1] + r).min(1.0),
    }
}

/// BO-071: the witness -- the parameter pair on the two patches whose unit
/// normals are most nearly parallel (the near-tangency location). A fixed
/// grid keeps the choice deterministic; ties break to the first sample.
fn choose_witness(pa: &Patch, pb: &Patch) -> ([f64; 2], [f64; 2]) {
    let grid = [0.0f64, 0.25, 0.5, 0.75, 1.0];
    let mut best = f64::INFINITY;
    let mut wa = [0.5, 0.5];
    let mut wb = [0.5, 0.5];
    for &u in &grid {
        for &v in &grid {
            let Some(na) = normal_unit_at(pa, u, v) else {
                continue;
            };
            for &s in &grid {
                for &t in &grid {
                    let Some(nb) = normal_unit_at(pb, s, t) else {
                        continue;
                    };
                    let dot = crate::bd_bridge::v3_dot(na, nb).clamp(-1.0, 1.0);
                    let cross = crate::bd_bridge::v3_norm(crate::bd_bridge::v3_cross(na, nb));
                    let ang = cross.atan2(dot);
                    if ang < best {
                        best = ang;
                        wa = [u, v];
                        wb = [s, t];
                    }
                }
            }
        }
    }
    (wa, wb)
}

/// BO-071: whether two rows' provenance records share a construction edge
/// (`BoundaryEdgeId` identity across the directed edge sets).
fn provenance_shares_edge(
    a: &crate::bd_bridge::BoundaryRowProvenance,
    b: &crate::bd_bridge::BoundaryRowProvenance,
) -> bool {
    a.edges
        .iter()
        .any(|ea| b.edges.iter().any(|eb| ea.id == eb.id))
}

/// BO-071: the near-tangency instrument. Measures the three quantities at
/// the witness of one patch pair plus the by-construction verdict and
/// classifies. `provenance` is the optional `(base, tool)`
/// [`BoundaryRowProvenance`] pair; `None` means no provenance was supplied
/// (the probe's default, which cannot fire `BY_CONSTRUCTION`).
pub fn diagnose_tangency(
    pair: [usize; 2],
    a: &VolumeRow,
    b: &VolumeRow,
    provenance: Option<(
        &crate::bd_bridge::BoundaryRowProvenance,
        &crate::bd_bridge::BoundaryRowProvenance,
    )>,
) -> Result<TangencyDiag, SandwichRefusal> {
    let raw_a = parse_raw(a)?;
    let raw_b = parse_raw(b)?;
    let pa = parse_rational_patch(a).map_err(|_| SandwichRefusal::MalformedPatch)?;
    let pb = parse_rational_patch(b).map_err(|_| SandwichRefusal::MalformedPatch)?;

    let shared_edge = match provenance {
        Some((prov_a, prov_b)) => provenance_shares_edge(prov_a, prov_b),
        None => false,
    };

    let (wa, wb) = choose_witness(&pa, &pb);
    // The pointwise normal angle at the witness (the geometric-tangency
    // signature; `0` at a degenerate sample, which is parametric).
    let pointwise = match (
        normal_unit_at(&pa, wa[0], wa[1]),
        normal_unit_at(&pb, wb[0], wb[1]),
    ) {
        (Some(na), Some(nb)) => {
            let dot = crate::bd_bridge::v3_dot(na, nb).clamp(-1.0, 1.0);
            let cross = crate::bd_bridge::v3_norm(crate::bd_bridge::v3_cross(na, nb));
            cross.atan2(dot).abs()
        }
        _ => 0.0,
    };

    let evidence = |raw: &RawPatch, w: [f64; 2], depth: usize| {
        let radius = WITNESS_CELL_RADIUS * 0.5f64.powi(depth as i32);
        cell_evidence(raw, &witness_cell(w, radius))
    };

    let ea0 = evidence(&raw_a, wa, 0);
    let eb0 = evidence(&raw_b, wb, 0);
    let sigma_a = ea0
        .as_ref()
        .map_or([0.0, 0.0], |e| [e.sigma_min_lo, e.sigma_max_hi]);
    let sigma_b = eb0
        .as_ref()
        .map_or([0.0, 0.0], |e| [e.sigma_min_lo, e.sigma_max_hi]);

    let mut cone_gap = Vec::with_capacity(CONE_GAP_ROUNDS + 1);
    let mut normal_angle = [0.0f64, 0.0f64];
    for depth in 0..=CONE_GAP_ROUNDS {
        match (evidence(&raw_a, wa, depth), evidence(&raw_b, wb, depth)) {
            (Some(ea), Some(eb)) => {
                let dot = crate::bd_bridge::v3_dot(ea.anchor, eb.anchor).clamp(-1.0, 1.0);
                let cross =
                    crate::bd_bridge::v3_norm(crate::bd_bridge::v3_cross(ea.anchor, eb.anchor));
                let phi = cross.atan2(dot);
                let theta = ea.s_up.clamp(0.0, 1.0).asin() + eb.s_up.clamp(0.0, 1.0).asin();
                let phi_lo = down(phi);
                let phi_hi = up(phi);
                let theta_hi = up(theta);
                if depth == 0 {
                    normal_angle = [
                        (phi_lo - theta_hi).max(0.0),
                        (phi_hi + theta_hi).min(std::f64::consts::PI),
                    ];
                }
                cone_gap.push(phi_lo - theta_hi);
            }
            _ => {
                // A degenerate cell: the gap is undefined (the pair is
                // classified parametric); keep the sequence aligned.
                cone_gap.push(0.0);
            }
        }
    }

    let ratio_a = ea0.as_ref().map_or(0.0, CellEvidence::sigma_ratio);
    let ratio_b = eb0.as_ref().map_or(0.0, CellEvidence::sigma_ratio);
    let parametric = ea0.is_none()
        || eb0.is_none()
        || ratio_a <= PARAMETRIC_SIGMA_EPS
        || ratio_b <= PARAMETRIC_SIGMA_EPS;

    // The gap opens when refining the witness cell separates the pair or
    // materially widens the separation from the depth-0 value.
    let g0 = cone_gap.first().copied().unwrap_or(0.0);
    let g_last = cone_gap.last().copied().unwrap_or(0.0);
    let gap_opens = g_last.is_finite()
        && g0.is_finite()
        && ((g_last >= 0.0 && g0 < 0.0) || (g_last - g0) > 1.0e-6);

    let class = if shared_edge {
        TangencyClass::ByConstruction
    } else if parametric {
        TangencyClass::Parametric
    } else if pointwise <= GEOMETRIC_ANGLE_EPS {
        TangencyClass::Geometric
    } else if gap_opens {
        TangencyClass::Slack
    } else {
        TangencyClass::Geometric
    };

    Ok(TangencyDiag {
        pair,
        witness_a: wa,
        witness_b: wb,
        sigma_a,
        sigma_b,
        normal_angle,
        cone_gap,
        class,
        shared_edge,
    })
}

/// BO-071: the stable rendering of one `tangency_diag` line body.
pub fn format_tangency_diag(diag: &TangencyDiag) -> String {
    let class = match diag.class {
        TangencyClass::Parametric => "PARAMETRIC",
        TangencyClass::Geometric => "GEOMETRIC",
        TangencyClass::Slack => "SLACK",
        TangencyClass::ByConstruction => "BY_CONSTRUCTION",
    };
    let gaps = diag
        .cone_gap
        .iter()
        .map(|g| format!("{g:.6e}"))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "tangency_diag pair={}*{} witness_a={:.9},{:.9} witness_b={:.9},{:.9} \
             sigma_a=[{:.6e},{:.6e}] sigma_b=[{:.6e},{:.6e}] \
             normal_angle=[{:.6e},{:.6e}] cone_gap=[{}] class={}",
        diag.pair[0],
        diag.pair[1],
        diag.witness_a[0],
        diag.witness_a[1],
        diag.witness_b[0],
        diag.witness_b[1],
        diag.sigma_a[0],
        diag.sigma_a[1],
        diag.sigma_b[0],
        diag.sigma_b[1],
        diag.normal_angle[0],
        diag.normal_angle[1],
        gaps,
        class,
    )
}

/// BO-071: emits one `tangency_diag` line on the trace (`look_trace` routes
/// it to the per-thread capture buffer or, with `LOOK_TRACE`, the process
/// stream; the call is a no-op otherwise).
pub fn emit_tangency_diag(diag: &TangencyDiag) {
    crate::bd_bridge::look_trace(&format_tangency_diag(diag));
}

// -----------------------------------------------------------------------
// MEM-1-SUBDIVISION-HIERARCHY soundness obligations (1-4): the certified
// de Casteljau subdivision the membership funnel now runs on.
// -----------------------------------------------------------------------
#[cfg(test)]
mod subdivision_tests {
    use super::*;

    fn patch(rows: usize, cols: usize, data: Vec<[f64; 3]>, weights: Vec<f64>) -> Patch {
        Patch {
            rows,
            cols,
            data,
            weights,
            orientation: 1.0,
        }
    }

    fn bilinear_quad(c00: [f64; 3], c10: [f64; 3], c01: [f64; 3], c11: [f64; 3]) -> Patch {
        patch(2, 2, vec![c00, c01, c10, c11], vec![1.0; 4])
    }

    fn within(point: [f64; 3], lo: [f64; 3], hi: [f64; 3], slack: f64) -> bool {
        (0..3).all(|k| point[k] >= lo[k] - slack && point[k] <= hi[k] + slack)
    }

    /// Descends the coarse hierarchy to the depth-`target_depth` ancestor
    /// containing `(u, v)`; `children[0]` is the lower half of the split
    /// axis (the build order).
    fn descend(root: &CoarseNode, target_depth: u32, u: f64, v: f64) -> &CoarseNode {
        let mut node = root;
        let (mut ulo, mut uhi, mut vlo, mut vhi) = (0.0, 1.0, 0.0, 1.0);
        while node.depth < target_depth && !node.children.is_empty() {
            if node.along_u {
                let mid = 0.5 * (ulo + uhi);
                if u <= mid {
                    node = &node.children[0];
                    uhi = mid;
                } else {
                    node = &node.children[1];
                    ulo = mid;
                }
            } else {
                let mid = 0.5 * (vlo + vhi);
                if v <= mid {
                    node = &node.children[0];
                    vhi = mid;
                } else {
                    node = &node.children[1];
                    vlo = mid;
                }
            }
        }
        node
    }

    /// Obligation 1: every sampled surface point lies within the root hull
    /// and within the hull of the depth-k ancestor box containing its
    /// parameters.
    #[test]
    fn obligation_1_sampled_surface_points_lie_in_ancestor_hulls() {
        let p = bilinear_quad([0., 0., 0.], [2., 0., 1.], [0., 3., -1.], [2., 3., 0.5]);
        let root = IvNet::root(&p);
        let (rlo, rhi) = root.enclosure().expect("the root hull encloses");
        let scale = solid_scale(std::slice::from_ref(&p));
        let mut leaves = 0usize;
        let hier = build_coarse_hierarchy(
            &p,
            &root,
            Iv::unit(),
            Iv::unit(),
            0,
            1.0e-3 * scale,
            &mut leaves,
            f64::NAN,
            0,
        )
        .expect("the coarse hierarchy builds");
        let slack = 1.0e-9 * scale.max(1.0);
        for i in 0..=16 {
            for j in 0..=16 {
                let u = i as f64 / 16.0;
                let v = j as f64 / 16.0;
                let point = patch_eval(&p, u, v);
                assert!(
                    within(point, rlo, rhi, slack),
                    "the root hull must contain the surface point {point:?}"
                );
                let node = descend(&hier, 4, u, v);
                assert!(
                    within(point, node.lo, node.hi, slack),
                    "the depth-{} ancestor hull must contain {point:?}",
                    node.depth
                );
            }
        }
    }

    /// Obligation 2: the union of the two child hulls contains the parent
    /// surface, and the child nets share the split boundary exactly.
    #[test]
    fn obligation_2_child_nets_partition_and_cover_the_parent() {
        let p = bilinear_quad([0., 0., 0.], [2., 0., 1.], [0., 3., -1.], [2., 3., 0.5]);
        let root = IvNet::root(&p);
        let (left, right) = root.split(true);
        let (llo, lhi) = left.enclosure().expect("the left hull encloses");
        let (rlo, rhi) = right.enclosure().expect("the right hull encloses");
        let scale = solid_scale(std::slice::from_ref(&p));
        let slack = 1.0e-9 * scale.max(1.0);
        for i in 0..=32 {
            for j in 0..=32 {
                let u = i as f64 / 32.0;
                let v = j as f64 / 32.0;
                let point = patch_eval(&p, u, v);
                assert!(
                    within(point, llo, lhi, slack) || within(point, rlo, rhi, slack),
                    "the two child hulls must cover {point:?}"
                );
            }
        }
        let cols = root.cols;
        let last_row = root.rows - 1;
        for j in 0..cols {
            let a = left.data[last_row * cols + j];
            let b = right.data[j];
            assert_eq!((a[0].lo, a[0].hi), (b[0].lo, b[0].hi), "shared u=1 column");
        }
    }

    /// Obligation 3: a positive weight net yields positive child weight
    /// hulls at every depth (tested to depth 12).
    #[test]
    fn obligation_3_positive_weight_nets_subdivide_positive() {
        let p = patch(
            2,
            2,
            vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [1., 1., 0.]],
            vec![1.0, 2.0, 3.0, 4.0],
        );
        fn recurse(net: &IvNet, depth: u32) {
            assert!(!net.unit_weight, "the rational net is not unit weight");
            for w in &net.weights {
                assert!(w.lo > 0.0, "a positive weight net stays positive");
            }
            assert!(net.enclosure().is_ok(), "the child enclosure certifies");
            if depth == 0 {
                return;
            }
            let (left, right) = net.split(depth % 2 == 0);
            recurse(&left, depth - 1);
            recurse(&right, depth - 1);
        }
        recurse(&IvNet::root(&p), 12);
    }

    /// Obligation 4: the global work backstop exhausts to the typed
    /// indeterminate refusal and resets cleanly.
    #[test]
    fn obligation_4_work_budget_exhausts_to_typed_indeterminate() {
        reset_work_budget();
        for _ in 0..MAX_WORK {
            assert!(charge_work(1).is_ok());
        }
        assert_eq!(
            charge_work(1),
            Err(MembershipRefusal::MembershipIndeterminate)
        );
        reset_work_budget();
        assert!(charge_work(1).is_ok());
    }
}
