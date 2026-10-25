#![allow(
    dead_code,
    unused_imports,
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::redundant_closure,
    clippy::approx_constant,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

//! RZ-72 — the coincidence diagnostic for the recorded mono frontier pair.
//!
//! Decision question: is the smallest certified pair (left leaf 0 face 1256,
//! right leaf 1 face 7) EXACTLY coincident on a positive-area region of the
//! shared domain, or are the two patches genuinely distinct with a certifiable
//! positive gap?
//!
//! The suite answers in two independent stages, both with exact/outward-rounded
//! arithmetic and no float equality in either decision:
//!
//! 1. **Exact functional identity.** Both patches are raised through the public
//!    `truck-geometry` NURBS surface API to a common degree and a common
//!    piecewise-Bernstein knot partition, then corresponding homogeneous
//!    control points are compared as exact dyadic rationals (normalized i128
//!    mantissa + exponent). `true` means the two maps are identical on every
//!    shared open region (the identity theorem); `false` means exact
//!    coincidence exists nowhere (they may still meet on curves/points).
//!    Known limit: this is DIRECT-parameterization identity only. Coincidence
//!    under a nontrivial reparameterization reads as `false`.
//!
//! 2. **Certified per-cell gap map.** On each common Bezier piece the residual
//!    components are `F_k = (N1_k * W2 - N2_k * W1) / (W1 * W2)`. All four
//!    factors are Bernstein polynomials with dyadic coefficients; the suite
//!    evaluates them with outward-rounded interval arithmetic (`next_down` /
//!    `next_up` implemented below, no dependencies, no nightly), certifies the
//!    weights positive first, and reports the squared lower and upper bounds of
//!    `|F|` per cell. A cell whose denominator cannot be certified positive is
//!    refused honestly rather than decided by a float.
//!
//! The measurement is run twice and the emitted JSON must be bit-identical
//! (L4). The result is written to `loop/results/RZ-72-COINCIDENCE.json`.
//!
//! `leaf::build_leaf` is `pub(crate)` inside the library, so the suite compiles
//! the crate's module tree directly with `#[path]` (the LP-ADM-1A / 2G
//! precedent); no source or vendor file is modified.

#[path = "../src/atlas/mod.rs"]
mod atlas;
#[path = "../src/bd_bridge.rs"]
mod bd_bridge;
#[path = "../src/bo020_shim.rs"]
mod bo020_shim;
#[path = "../src/csg/mod.rs"]
mod csg;
#[path = "../src/exceptions.rs"]
mod exceptions;
#[path = "../src/facade.rs"]
mod facade;
#[path = "../src/gil.rs"]
mod gil;
#[path = "../src/glb_emit.rs"]
mod glb_emit;
#[path = "../src/realize/leaf/mod.rs"]
mod leaf;
#[path = "../src/marshal.rs"]
mod marshal;
#[path = "../src/python.rs"]
mod python;
#[path = "../src/stitch.rs"]
mod stitch;

pub use bd_bridge::{PartSpec, ProfileEdge, SolidSpec, TreeNode};
pub use exceptions::{Refused, TruckError, Unresolved};
pub use marshal::ExceptionClass;

use std::path::PathBuf;

use serde::Serialize;
use truck_geometry::base::Vector4;
use truck_geometry::nurbs::{BSplineSurface, KnotVec};
use truck_shapeops::boolean::nary::RationalNet;

use crate::csg::{Placement, Recipe};

// ---------------------------------------------------------------------------
// Fixture load path (the same one the lib test uses).
// ---------------------------------------------------------------------------

fn placement() -> Placement {
    let value = serde_json::json!({
        "m": {"rows": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                        [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
        "det_sign": 1
    });
    serde_json::from_value(value).expect("identity placement")
}

fn corpus_part(name: &str) -> PartSpec {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("corpus")
        .join("ttc")
        .join("trees")
        .join("f1")
        .join("fixtures")
        .join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    match serde_json::from_str::<TreeNode>(&text).expect("a recorded corpus tree parses") {
        TreeNode::Part { part } => part,
        other => panic!("{name} is not a single part: {other:?}"),
    }
}

fn recorded_mono_pair() -> [leaf::LeafSolid; 2] {
    let skin = corpus_part("mono_skin.json").solid;
    let cavity = corpus_part("mono_cavity.json").solid;
    [
        leaf::build_leaf(&Recipe::Solid(skin), &placement()).expect("skin leaf"),
        leaf::build_leaf(&Recipe::Solid(cavity), &placement()).expect("cavity leaf"),
    ]
}

// ---------------------------------------------------------------------------
// A rational tensor-product patch in homogeneous control form.
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Patch {
    degree_u: usize,
    degree_v: usize,
    knots_u: Vec<f64>,
    knots_v: Vec<f64>,
    /// `h[i][j] = (w*x, w*y, w*z, w)`, ordered `i` (u) then `j` (v).
    h: Vec<Vec<[f64; 4]>>,
}

impl Patch {
    fn from_net(net: &RationalNet) -> Self {
        let (degree_u, degree_v) = net.degrees();
        let control_u = net.knots_u().len() - degree_u - 1;
        let control_v = net.knots_v().len() - degree_v - 1;
        let points = net.points();
        let weights = net.weights();
        let mut h = vec![vec![[0.0; 4]; control_v]; control_u];
        for i in 0..control_u {
            for j in 0..control_v {
                let index = i + control_u * j;
                let point = points[index];
                let weight = weights[index];
                h[i][j] = [
                    point[0] * weight,
                    point[1] * weight,
                    point[2] * weight,
                    weight,
                ];
            }
        }
        Self {
            degree_u,
            degree_v,
            knots_u: net.knots_u().to_vec(),
            knots_v: net.knots_v().to_vec(),
            h,
        }
    }

    fn control_counts(&self) -> (usize, usize) {
        (self.h.len(), self.h.first().map(Vec::len).unwrap_or(0))
    }

    fn to_surface(&self) -> BSplineSurface<Vector4> {
        let rows = self
            .h
            .iter()
            .map(|row| {
                row.iter()
                    .map(|value| Vector4::new(value[0], value[1], value[2], value[3]))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        BSplineSurface::new(
            (
                KnotVec::from(self.knots_u.clone()),
                KnotVec::from(self.knots_v.clone()),
            ),
            rows,
        )
    }
}

#[derive(Clone, Debug)]
struct Piece {
    degree_u: usize,
    degree_v: usize,
    h: Vec<Vec<[f64; 4]>>,
}

impl Piece {
    fn control_count(&self) -> usize {
        self.h.len() * self.h.first().map(Vec::len).unwrap_or(0)
    }
}

#[derive(Clone, Debug)]
struct CommonForm {
    degree_u: usize,
    degree_v: usize,
    knots_u: Vec<f64>,
    knots_v: Vec<f64>,
    breaks_u: Vec<f64>,
    breaks_v: Vec<f64>,
    left: Vec<Piece>,
    right: Vec<Piece>,
}

fn sorted_unique(values: &[f64]) -> Vec<f64> {
    let mut out = values.to_vec();
    out.sort_by(f64::total_cmp);
    out.dedup_by(|a, b| a.to_bits() == b.to_bits());
    out
}

fn multiplicity(knots: &[f64], value: f64) -> usize {
    knots
        .iter()
        .filter(|knot| knot.to_bits() == value.to_bits())
        .count()
}

/// Raise both patches to the same degree and insert every knot value of the
/// union to the target degree's multiplicity, using only the public
/// `truck-geometry` surface API. The result is a common piecewise-Bernstein
/// partition: each span between distinct knots is one Bezier piece.
fn common_form(left: &Patch, right: &Patch) -> CommonForm {
    let degree_u = left.degree_u.max(right.degree_u);
    let degree_v = left.degree_v.max(right.degree_v);
    let mut a = left.to_surface();
    let mut b = right.to_surface();
    while a.udegree() < degree_u {
        a.elevate_udegree();
    }
    while b.udegree() < degree_u {
        b.elevate_udegree();
    }
    while a.vdegree() < degree_v {
        a.elevate_vdegree();
    }
    while b.vdegree() < degree_v {
        b.elevate_vdegree();
    }

    let mut union_u = a.uknot_vec().to_vec();
    union_u.extend_from_slice(b.uknot_vec());
    let union_u = sorted_unique(&union_u);
    let lo_u = union_u.first().copied().expect("a non-empty u knot vector");
    let hi_u = union_u.last().copied().expect("a non-empty u knot vector");
    for &knot in &union_u {
        if knot.to_bits() == lo_u.to_bits() || knot.to_bits() == hi_u.to_bits() {
            continue;
        }
        for surface in [&mut a, &mut b] {
            while multiplicity(surface.uknot_vec(), knot) < degree_u {
                surface.add_uknot(knot);
            }
        }
    }

    let mut union_v = a.vknot_vec().to_vec();
    union_v.extend_from_slice(b.vknot_vec());
    let union_v = sorted_unique(&union_v);
    let lo_v = union_v.first().copied().expect("a non-empty v knot vector");
    let hi_v = union_v.last().copied().expect("a non-empty v knot vector");
    for &knot in &union_v {
        if knot.to_bits() == lo_v.to_bits() || knot.to_bits() == hi_v.to_bits() {
            continue;
        }
        for surface in [&mut a, &mut b] {
            while multiplicity(surface.vknot_vec(), knot) < degree_v {
                surface.add_vknot(knot);
            }
        }
    }

    assert_eq!(
        a.uknot_vec().len(),
        b.uknot_vec().len(),
        "common u knot vectors must have the same length"
    );
    assert_eq!(
        a.vknot_vec().len(),
        b.vknot_vec().len(),
        "common v knot vectors must have the same length"
    );
    for (ka, kb) in a.uknot_vec().iter().zip(b.uknot_vec().iter()) {
        assert_eq!(ka.to_bits(), kb.to_bits(), "common u knot value");
    }
    for (ka, kb) in a.vknot_vec().iter().zip(b.vknot_vec().iter()) {
        assert_eq!(ka.to_bits(), kb.to_bits(), "common v knot value");
    }

    let breaks_u = breaks(&a.uknot_vec().to_vec(), lo_u, hi_u);
    let breaks_v = breaks(&a.vknot_vec().to_vec(), lo_v, hi_v);
    let left = pieces(&a, degree_u, degree_v, &breaks_u, &breaks_v);
    let right = pieces(&b, degree_u, degree_v, &breaks_u, &breaks_v);
    CommonForm {
        degree_u,
        degree_v,
        knots_u: a.uknot_vec().to_vec(),
        knots_v: a.vknot_vec().to_vec(),
        breaks_u,
        breaks_v,
        left,
        right,
    }
}

fn breaks(knots: &[f64], lo: f64, hi: f64) -> Vec<f64> {
    let mut out = vec![lo];
    out.extend(
        sorted_unique(knots)
            .into_iter()
            .filter(|knot| knot.to_bits() != lo.to_bits() && knot.to_bits() != hi.to_bits()),
    );
    out.push(hi);
    out
}

fn pieces(
    surface: &BSplineSurface<Vector4>,
    degree_u: usize,
    degree_v: usize,
    breaks_u: &[f64],
    breaks_v: &[f64],
) -> Vec<Piece> {
    let spans_u = breaks_u.len() - 1;
    let spans_v = breaks_v.len() - 1;
    assert_eq!(
        surface.uknot_vec().len(),
        spans_u * degree_u + degree_u + 2,
        "a full-multiplicity partition has one Bezier block per span (u)"
    );
    assert_eq!(
        surface.vknot_vec().len(),
        spans_v * degree_v + degree_v + 2,
        "a full-multiplicity partition has one Bezier block per span (v)"
    );
    let mut out = Vec::with_capacity(spans_u * spans_v);
    for span_u in 0..spans_u {
        for span_v in 0..spans_v {
            let start_u = span_u * degree_u;
            let start_v = span_v * degree_v;
            let mut h = vec![vec![[0.0; 4]; degree_v + 1]; degree_u + 1];
            for i in 0..=degree_u {
                for j in 0..=degree_v {
                    let point = surface.control_point(start_u + i, start_v + j);
                    h[i][j] = [point[0], point[1], point[2], point[3]];
                }
            }
            out.push(Piece {
                degree_u,
                degree_v,
                h,
            });
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Stage 1 — exact dyadic identity of the homogeneous control nets.
// ---------------------------------------------------------------------------

/// The exact dyadic representation `mantissa * 2^exponent` of a finite f64,
/// with trailing powers of two removed. Every finite f64 is exactly a dyadic
/// rational; `|mantissa| < 2^53` before normalization.
fn dyadic(value: f64) -> (i128, i32) {
    let bits = value.to_bits();
    let exponent_bits = ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & ((1u64 << 52) - 1);
    let negative = (bits >> 63) != 0;
    if exponent_bits == 0x7ff {
        panic!("non-finite coordinate in the identity comparison");
    }
    let (mut mantissa, mut exponent) = if exponent_bits == 0 {
        if fraction == 0 {
            return (0, 0);
        }
        (fraction as i128, -1074)
    } else {
        (((1u64 << 52) | fraction) as i128, exponent_bits - 1075)
    };
    if negative {
        mantissa = -mantissa;
    }
    while mantissa & 1 == 0 {
        mantissa >>= 1;
        exponent += 1;
    }
    (mantissa, exponent)
}

fn exact_equal(a: f64, b: f64) -> bool {
    dyadic(a) == dyadic(b)
}

#[derive(Clone, Debug, Serialize)]
struct IdentityReport {
    pieces: usize,
    control_points_compared: usize,
    components_compared: usize,
    control_points_differing: usize,
    components_differing: usize,
    first_difference: Option<Difference>,
    functional_identity: bool,
}

#[derive(Clone, Debug, Serialize)]
struct Difference {
    piece: usize,
    index_u: usize,
    index_v: usize,
    component: usize,
    left: String,
    right: String,
}

fn identity(left: &[Piece], right: &[Piece]) -> IdentityReport {
    assert_eq!(left.len(), right.len(), "the common partition is aligned");
    let mut points = 0usize;
    let mut components = 0usize;
    let mut points_differing = 0usize;
    let mut components_differing = 0usize;
    let mut first = None;
    for (piece_index, (a, b)) in left.iter().zip(right.iter()).enumerate() {
        assert_eq!((a.degree_u, a.degree_v), (b.degree_u, b.degree_v));
        for i in 0..=a.degree_u {
            for j in 0..=a.degree_v {
                points += 1;
                let mut point_differs = false;
                for component in 0..4 {
                    components += 1;
                    if !exact_equal(a.h[i][j][component], b.h[i][j][component]) {
                        components_differing += 1;
                        point_differs = true;
                        if first.is_none() {
                            first = Some(Difference {
                                piece: piece_index,
                                index_u: i,
                                index_v: j,
                                component,
                                left: format!(
                                    "{}*2^{}",
                                    dyadic(a.h[i][j][component]).0,
                                    dyadic(a.h[i][j][component]).1
                                ),
                                right: format!(
                                    "{}*2^{}",
                                    dyadic(b.h[i][j][component]).0,
                                    dyadic(b.h[i][j][component]).1
                                ),
                            });
                        }
                    }
                }
                if point_differs {
                    points_differing += 1;
                }
            }
        }
    }
    IdentityReport {
        pieces: left.len(),
        control_points_compared: points,
        components_compared: components,
        control_points_differing: points_differing,
        components_differing,
        first_difference: first,
        functional_identity: points_differing == 0,
    }
}

// ---------------------------------------------------------------------------
// Stage 2 — certified outward-rounded gap map.
// ---------------------------------------------------------------------------

fn next_up(value: f64) -> f64 {
    if value.is_nan() || value == f64::INFINITY {
        return value;
    }
    if value == 0.0 {
        return f64::from_bits(1);
    }
    let bits = value.to_bits();
    if value > 0.0 {
        f64::from_bits(bits + 1)
    } else {
        f64::from_bits(bits - 1)
    }
}

fn next_down(value: f64) -> f64 {
    -next_up(-value)
}

#[derive(Clone, Copy, Debug)]
struct Iv {
    lo: f64,
    hi: f64,
}

impl Iv {
    fn point(value: f64) -> Self {
        Self {
            lo: value,
            hi: value,
        }
    }

    fn zero() -> Self {
        Self::point(0.0)
    }

    fn add(self, other: Self) -> Self {
        Self {
            lo: next_down(self.lo + other.lo),
            hi: next_up(self.hi + other.hi),
        }
    }

    fn sub(self, other: Self) -> Self {
        Self {
            lo: next_down(self.lo - other.hi),
            hi: next_up(self.hi - other.lo),
        }
    }

    fn mul(self, other: Self) -> Self {
        let products = [
            self.lo * other.lo,
            self.lo * other.hi,
            self.hi * other.lo,
            self.hi * other.hi,
        ];
        let mut lo = products[0];
        let mut hi = products[0];
        for product in &products[1..] {
            if *product < lo {
                lo = *product;
            }
            if *product > hi {
                hi = *product;
            }
        }
        Self {
            lo: next_down(lo),
            hi: next_up(hi),
        }
    }

    /// Division by an interval certified strictly positive.
    fn div_positive(self, divisor: Self) -> Self {
        assert!(divisor.lo > 0.0, "positive denominator was not certified");
        let quotients = [
            self.lo / divisor.lo,
            self.lo / divisor.hi,
            self.hi / divisor.lo,
            self.hi / divisor.hi,
        ];
        let mut lo = quotients[0];
        let mut hi = quotients[0];
        for quotient in &quotients[1..] {
            if *quotient < lo {
                lo = *quotient;
            }
            if *quotient > hi {
                hi = *quotient;
            }
        }
        Self {
            lo: next_down(lo),
            hi: next_up(hi),
        }
    }
}

type Matrix = Vec<Vec<Iv>>;

fn split_1d(coefficients: &[Iv]) -> (Vec<Iv>, Vec<Iv>) {
    let n = coefficients.len();
    let mut triangle = coefficients.to_vec();
    let mut left = vec![coefficients[0]; n];
    let mut right = vec![coefficients[n - 1]; n];
    let half = Iv::point(0.5);
    for level in 1..n {
        for i in 0..(n - level) {
            triangle[i] = triangle[i].mul(half).add(triangle[i + 1].mul(half));
        }
        left[level] = triangle[0];
        right[n - 1 - level] = triangle[n - 1 - level];
    }
    (left, right)
}

fn split_u(matrix: &Matrix) -> (Matrix, Matrix) {
    let rows = matrix.len();
    let cols = matrix[0].len();
    let mut left = vec![vec![Iv::zero(); cols]; rows];
    let mut right = vec![vec![Iv::zero(); cols]; rows];
    for j in 0..cols {
        let column = (0..rows).map(|i| matrix[i][j]).collect::<Vec<_>>();
        let (left_column, right_column) = split_1d(&column);
        for i in 0..rows {
            left[i][j] = left_column[i];
            right[i][j] = right_column[i];
        }
    }
    (left, right)
}

fn split_v(matrix: &Matrix) -> (Matrix, Matrix) {
    let mut left = Vec::with_capacity(matrix.len());
    let mut right = Vec::with_capacity(matrix.len());
    for row in matrix {
        let (left_row, right_row) = split_1d(row);
        left.push(left_row);
        right.push(right_row);
    }
    (left, right)
}

fn split_axis(matrix: &Matrix, axis_u: bool, depth: usize) -> Vec<Matrix> {
    if depth == 0 {
        return vec![matrix.clone()];
    }
    let (head, tail) = if axis_u {
        split_u(matrix)
    } else {
        split_v(matrix)
    };
    let mut out = split_axis(&head, axis_u, depth - 1);
    out.extend(split_axis(&tail, axis_u, depth - 1));
    out
}

fn binom(n: usize, k: usize) -> u128 {
    if k > n {
        return 0;
    }
    let k = k.min(n - k);
    let mut value = 1u128;
    for i in 0..k {
        value = value * (n - i) as u128 / (i + 1) as u128;
    }
    value
}

fn ratio_interval(numerator: u128, denominator: u128) -> Iv {
    let value = numerator as f64 / denominator as f64;
    Iv {
        lo: next_down(value),
        hi: next_up(value),
    }
}

/// Bernstein-product coefficients of two scalar polynomials of the same
/// bidegree `(p, q)`: `B_i^p B_k^p = C(p,i) C(p,k) / C(2p,i+k) B_{i+k}^{2p}`.
fn bernstein_product(a: &Matrix, b: &Matrix) -> Matrix {
    let p = a.len() - 1;
    let q = a[0].len() - 1;
    assert_eq!((b.len() - 1, b[0].len() - 1), (p, q));
    let mut out = vec![vec![Iv::zero(); 2 * q + 1]; 2 * p + 1];
    for i in 0..=p {
        for j in 0..=q {
            for k in 0..=p {
                for l in 0..=q {
                    let m = i + k;
                    let n = j + l;
                    let factor_u = ratio_interval(binom(p, i) * binom(p, k), binom(2 * p, m));
                    let factor_v = ratio_interval(binom(q, j) * binom(q, l), binom(2 * q, n));
                    let term = a[i][j].mul(b[k][l]).mul(factor_u).mul(factor_v);
                    out[m][n] = out[m][n].add(term);
                }
            }
        }
    }
    out
}

fn matrix_sub(a: &Matrix, b: &Matrix) -> Matrix {
    let mut out = Vec::with_capacity(a.len());
    for (row_a, row_b) in a.iter().zip(b.iter()) {
        let mut row = Vec::with_capacity(row_a.len());
        for (value_a, value_b) in row_a.iter().zip(row_b.iter()) {
            row.push(value_a.sub(*value_b));
        }
        out.push(row);
    }
    out
}

fn bernstein_hull(matrix: &Matrix) -> Iv {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for row in matrix {
        for value in row {
            if value.lo < lo {
                lo = value.lo;
            }
            if value.hi > hi {
                hi = value.hi;
            }
        }
    }
    Iv { lo, hi }
}

fn abs_bounds(value: Iv) -> (f64, f64) {
    let lo = if value.lo > 0.0 {
        value.lo
    } else if value.hi < 0.0 {
        -value.hi
    } else {
        0.0
    };
    let hi = value.lo.abs().max(value.hi.abs());
    (lo, hi)
}

#[derive(Clone, Debug, Serialize)]
struct CellRecord {
    piece: usize,
    cell_u: usize,
    cell_v: usize,
    gap_sq_lo: f64,
    gap_sq_hi: f64,
    w1_lo: f64,
    w2_lo: f64,
}

#[derive(Clone, Debug, Serialize)]
struct PieceSummary {
    piece: usize,
    degree_u: usize,
    degree_v: usize,
    control_points: usize,
    functional_identity: bool,
    cells: usize,
    cells_refused: usize,
    min_certified_gap_sq: Option<f64>,
    max_certified_gap_sq: Option<f64>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
struct HistogramBucket {
    lower: f64,
    upper: f64,
    cells: usize,
}

#[derive(Clone, Debug, Serialize)]
struct GapReport {
    cells: Vec<CellRecord>,
    pieces: Vec<PieceSummary>,
    cells_evaluated: usize,
    cells_refused: usize,
    min_certified_gap_sq: Option<f64>,
    max_certified_gap_sq: Option<f64>,
    histogram: Vec<HistogramBucket>,
    subdivision_depth_u: usize,
    subdivision_depth_v: usize,
}

const SUBDIVISION_DEPTH_U: usize = 4;
const SUBDIVISION_DEPTH_V: usize = 4;

fn gap_map(left: &[Piece], right: &[Piece], identity_by_piece: &[bool]) -> GapReport {
    assert_eq!(left.len(), right.len());
    let mut cells = Vec::new();
    let mut pieces = Vec::new();
    let mut refused_total = 0usize;
    let mut global_min: Option<f64> = None;
    let mut global_max: Option<f64> = None;

    for (piece_index, (a, b)) in left.iter().zip(right.iter()).enumerate() {
        assert_eq!((a.degree_u, a.degree_v), (b.degree_u, b.degree_v));
        let degree_u = a.degree_u;
        let degree_v = a.degree_v;
        let scalar = |piece: &Piece, component: usize| -> Matrix {
            piece
                .h
                .iter()
                .map(|row| row.iter().map(|h| Iv::point(h[component])).collect())
                .collect()
        };
        let w1_full = scalar(a, 3);
        let w2_full = scalar(b, 3);
        let mut n1 = Vec::with_capacity(3);
        let mut n2 = Vec::with_capacity(3);
        for component in 0..3 {
            n1.push(scalar(a, component));
            n2.push(scalar(b, component));
        }

        let w1_u = split_axis(&w1_full, true, SUBDIVISION_DEPTH_U);
        let w2_u = split_axis(&w2_full, true, SUBDIVISION_DEPTH_U);
        let n1_u = n1
            .iter()
            .map(|matrix| split_axis(matrix, true, SUBDIVISION_DEPTH_U))
            .collect::<Vec<_>>();
        let n2_u = n2
            .iter()
            .map(|matrix| split_axis(matrix, true, SUBDIVISION_DEPTH_U))
            .collect::<Vec<_>>();

        let mut piece_cells = 0usize;
        let mut piece_refused = 0usize;
        let mut piece_min: Option<f64> = None;
        let mut piece_max: Option<f64> = None;

        for (cell_u, (w1_slab, w2_slab)) in w1_u.iter().zip(w2_u.iter()).enumerate() {
            let w1_cells = split_axis(w1_slab, false, SUBDIVISION_DEPTH_V);
            let w2_cells = split_axis(w2_slab, false, SUBDIVISION_DEPTH_V);
            let n1_cells = n1_u
                .iter()
                .map(|slabs| split_axis(&slabs[cell_u], false, SUBDIVISION_DEPTH_V))
                .collect::<Vec<_>>();
            let n2_cells = n2_u
                .iter()
                .map(|slabs| split_axis(&slabs[cell_u], false, SUBDIVISION_DEPTH_V))
                .collect::<Vec<_>>();

            for cell_v in 0..w1_cells.len() {
                piece_cells += 1;
                let w1_cell = &w1_cells[cell_v];
                let w2_cell = &w2_cells[cell_v];
                let w1 = bernstein_hull(w1_cell);
                let w2 = bernstein_hull(w2_cell);
                if !(w1.lo > 0.0 && w2.lo > 0.0 && w1.hi.is_finite() && w2.hi.is_finite()) {
                    piece_refused += 1;
                    refused_total += 1;
                    continue;
                }
                let denominator = Iv {
                    lo: next_down(w1.lo * w2.lo),
                    hi: next_up(w1.hi * w2.hi),
                };

                let mut gap_lo = 0.0f64;
                let mut gap_hi = 0.0f64;
                for component in 0..3 {
                    let numerator_1 = bernstein_product(&n1_cells[component][cell_v], w2_cell);
                    let numerator_2 = bernstein_product(&n2_cells[component][cell_v], w1_cell);
                    let difference = matrix_sub(&numerator_1, &numerator_2);
                    let residual = bernstein_hull(&difference).div_positive(denominator);
                    let (min_abs, max_abs) = abs_bounds(residual);
                    gap_lo = next_down(gap_lo + next_down(min_abs * min_abs));
                    gap_hi = next_up(gap_hi + next_up(max_abs * max_abs));
                }
                if piece_min.is_none_or(|current| gap_lo < current) {
                    piece_min = Some(gap_lo);
                }
                if piece_max.is_none_or(|current| gap_hi > current) {
                    piece_max = Some(gap_hi);
                }
                if global_min.is_none_or(|current| gap_lo < current) {
                    global_min = Some(gap_lo);
                }
                if global_max.is_none_or(|current| gap_hi > current) {
                    global_max = Some(gap_hi);
                }
                cells.push(CellRecord {
                    piece: piece_index,
                    cell_u,
                    cell_v,
                    gap_sq_lo: gap_lo,
                    gap_sq_hi: gap_hi,
                    w1_lo: w1.lo,
                    w2_lo: w2.lo,
                });
            }
        }

        pieces.push(PieceSummary {
            piece: piece_index,
            degree_u,
            degree_v,
            control_points: a.control_count(),
            functional_identity: identity_by_piece[piece_index],
            cells: piece_cells,
            cells_refused: piece_refused,
            min_certified_gap_sq: piece_min,
            max_certified_gap_sq: piece_max,
        });
    }

    let histogram = histogram(&cells);
    let cells_evaluated = cells.len();
    GapReport {
        cells,
        pieces,
        cells_evaluated,
        cells_refused: refused_total,
        min_certified_gap_sq: global_min,
        max_certified_gap_sq: global_max,
        histogram,
        subdivision_depth_u: SUBDIVISION_DEPTH_U,
        subdivision_depth_v: SUBDIVISION_DEPTH_V,
    }
}

fn histogram(cells: &[CellRecord]) -> Vec<HistogramBucket> {
    if cells.is_empty() {
        return Vec::new();
    }
    let mut buckets: Vec<HistogramBucket> = Vec::new();
    for cell in cells {
        let value = cell.gap_sq_lo;
        let exponent = if value <= 0.0 {
            0i32
        } else {
            value.log10().floor() as i32
        };
        if let Some(bucket) = buckets
            .iter_mut()
            .find(|bucket| bucket.lower == 10f64.powi(exponent))
        {
            bucket.cells += 1;
        } else {
            let lower = 10f64.powi(exponent);
            let upper = 10f64.powi(exponent + 1);
            buckets.push(HistogramBucket {
                lower,
                upper,
                cells: 1,
            });
        }
    }
    buckets.sort_by(|a, b| a.lower.total_cmp(&b.lower));
    buckets
}

// ---------------------------------------------------------------------------
// The measurement.
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize)]
struct PatchRecord {
    leaf: usize,
    face: usize,
    degree_u: usize,
    degree_v: usize,
    control_u: usize,
    control_v: usize,
    knots_u: Vec<f64>,
    knots_v: Vec<f64>,
}

#[derive(Clone, Debug, Serialize)]
struct Measurement {
    pair: [PatchRecord; 2],
    common_degree_u: usize,
    common_degree_v: usize,
    common_knots_u: Vec<f64>,
    common_knots_v: Vec<f64>,
    common_spans_u: usize,
    common_spans_v: usize,
    coordinate_scale: f64,
    identity: IdentityReport,
    gap: GapReport,
    verdict: Verdict,
}

#[derive(Clone, Debug, Serialize)]
struct Verdict {
    functional_identity: bool,
    min_certified_gap_sq: Option<f64>,
    max_certified_gap_sq: Option<f64>,
    cells_evaluated: usize,
    cells_refused: usize,
    interpretation: &'static str,
}

fn measure(pair: [PatchRecord; 2], left: &Patch, right: &Patch) -> Measurement {
    let common = common_form(left, right);
    let identity = identity(&common.left, &common.right);
    let identity_by_piece = common
        .left
        .iter()
        .zip(common.right.iter())
        .map(|(a, b)| {
            let mut equal = true;
            for i in 0..=a.degree_u {
                for j in 0..=a.degree_v {
                    for component in 0..4 {
                        equal &= exact_equal(a.h[i][j][component], b.h[i][j][component]);
                    }
                }
            }
            equal
        })
        .collect::<Vec<_>>();
    let gap = gap_map(&common.left, &common.right, &identity_by_piece);
    let evaluated = gap.cells.len();
    let functional_identity = identity.functional_identity;
    let min_certified_gap_sq = gap.min_certified_gap_sq;
    let max_certified_gap_sq = gap.max_certified_gap_sq;
    let cells_refused = gap.cells_refused;
    let interpretation = if functional_identity {
        "exactly coincident on every shared open region; TT-7 snap machinery applies"
    } else if min_certified_gap_sq.is_some_and(|gap| gap > 0.0) {
        "distinct on the direct parameterization with a certified positive gap; the squared \
         magnitude decides LARGE vs TINY (the known reparameterization limit applies)"
    } else {
        "indistinguishable at this dyadic subdivision; owner tolerance-semantics decision"
    };
    let coordinate_scale = left
        .h
        .iter()
        .chain(right.h.iter())
        .flatten()
        .map(|h| {
            let weight = h[3];
            (h[0] / weight)
                .abs()
                .max((h[1] / weight).abs())
                .max((h[2] / weight).abs())
        })
        .fold(0.0f64, f64::max);
    Measurement {
        common_degree_u: common.degree_u,
        common_degree_v: common.degree_v,
        common_knots_u: common.knots_u,
        common_knots_v: common.knots_v,
        common_spans_u: common.breaks_u.len() - 1,
        common_spans_v: common.breaks_v.len() - 1,
        coordinate_scale,
        pair,
        identity,
        gap,
        verdict: Verdict {
            functional_identity,
            min_certified_gap_sq,
            max_certified_gap_sq,
            cells_evaluated: evaluated,
            cells_refused,
            interpretation,
        },
    }
}

fn patch_record(leaf: usize, face: usize, net: &RationalNet) -> PatchRecord {
    let (degree_u, degree_v) = net.degrees();
    PatchRecord {
        leaf,
        face,
        degree_u,
        degree_v,
        control_u: net.knots_u().len() - degree_u - 1,
        control_v: net.knots_v().len() - degree_v - 1,
        knots_u: net.knots_u().to_vec(),
        knots_v: net.knots_v().to_vec(),
    }
}

#[test]
fn the_recorded_mono_frontier_pair_is_measured_exactly() {
    let started = std::time::Instant::now();
    let leaves = recorded_mono_pair();

    // L1: the recorded evidence pair.
    let left_face = &leaves[0].boundary().faces()[1256];
    let right_face = &leaves[1].boundary().faces()[7];
    let left_net = left_face
        .net()
        .expect("leaf 0 face 1256 carries its authored net");
    let right_net = right_face
        .net()
        .expect("leaf 1 face 7 carries its authored net");

    let left_patch = Patch::from_net(left_net);
    let right_patch = Patch::from_net(right_net);
    let pair = [
        patch_record(0, 1256, left_net),
        patch_record(1, 7, right_net),
    ];
    eprintln!(
        "RZ-72 L1 pair: left leaf 0 face 1256 degrees={:?} controls={:?} knots_u={:?} knots_v={:?}",
        left_net.degrees(),
        left_patch.control_counts(),
        left_net.knots_u(),
        left_net.knots_v()
    );
    eprintln!(
        "RZ-72 L1 pair: right leaf 1 face 7 degrees={:?} controls={:?} knots_u={:?} knots_v={:?}",
        right_net.degrees(),
        right_patch.control_counts(),
        right_net.knots_u(),
        right_net.knots_v()
    );

    // The whole measurement runs twice; the JSON must be bit-identical (L4).
    let first = measure(pair.clone(), &left_patch, &right_patch);
    let second = measure(pair, &left_patch, &right_patch);
    let first_json = serde_json::to_string_pretty(&first).expect("the measurement serializes");
    let second_json = serde_json::to_string_pretty(&second).expect("the measurement serializes");
    assert_eq!(
        first_json, second_json,
        "L4: the two gap maps must be bitwise identical"
    );

    // L2: exact identity verdict.
    eprintln!(
        "RZ-72 L2 functional_identity={} homogeneous_control_points_compared={} \
         homogeneous_components_compared={} points_differing={} components_differing={} \
         pieces={} common_degree=({},{}) common_spans=({},{})",
        first.identity.functional_identity,
        first.identity.control_points_compared,
        first.identity.components_compared,
        first.identity.control_points_differing,
        first.identity.components_differing,
        first.identity.pieces,
        first.common_degree_u,
        first.common_degree_v,
        first.common_spans_u,
        first.common_spans_v
    );
    if let Some(difference) = &first.identity.first_difference {
        eprintln!(
            "RZ-72 L2 first difference: piece={} uv=({},{}) component={} left={} right={}",
            difference.piece,
            difference.index_u,
            difference.index_v,
            difference.component,
            difference.left,
            difference.right
        );
    }

    // L3: certified gap map.
    let min_gap = first
        .gap
        .min_certified_gap_sq
        .map(|value| format!("{value:e}"))
        .unwrap_or_else(|| "none".to_string());
    let max_gap = first
        .gap
        .max_certified_gap_sq
        .map(|value| format!("{value:e}"))
        .unwrap_or_else(|| "none".to_string());
    eprintln!(
        "RZ-72 L3 min_certified_gap_sq={} max_certified_gap_sq={} cells={} refused={} \
         coordinate_scale={:e}",
        min_gap,
        max_gap,
        first.gap.cells.len(),
        first.gap.cells_refused,
        first.coordinate_scale
    );
    for piece in &first.gap.pieces {
        eprintln!(
            "RZ-72 L3 piece={} degree=({},{}) controls={} identity={} cells={} refused={} \
             min_gap_sq={:?} max_gap_sq={:?}",
            piece.piece,
            piece.degree_u,
            piece.degree_v,
            piece.control_points,
            piece.functional_identity,
            piece.cells,
            piece.cells_refused,
            piece.min_certified_gap_sq,
            piece.max_certified_gap_sq
        );
    }
    let histogram = first
        .gap
        .histogram
        .iter()
        .map(|bucket| format!("[{:e},{:e}):{}", bucket.lower, bucket.upper, bucket.cells))
        .collect::<Vec<_>>()
        .join(",");
    eprintln!("RZ-72 L3 gap_sq_lo_histogram={histogram}");

    // Write the full per-cell table + summary.
    let result_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("loop")
        .join("results")
        .join("RZ-72-COINCIDENCE.json");
    if let Some(parent) = result_path.parent() {
        std::fs::create_dir_all(parent).expect("the results directory exists");
    }
    std::fs::write(&result_path, &first_json).expect("the coincidence result writes");
    eprintln!(
        "RZ-72 wrote {} ({} bytes); wall={:.3}s",
        result_path.display(),
        first_json.len(),
        started.elapsed().as_secs_f64()
    );

    // The cost model: seconds to ~2 minutes. A 5x overrun is a STOP.
    assert!(
        started.elapsed().as_secs_f64() <= 600.0,
        "RZ-72 cost model exceeded 5x the ~2 minute prediction"
    );

    // The result must be internally consistent: the exact identity verdict and
    // the certified gap map cannot disagree (zero residual <=> identity).
    if first.verdict.functional_identity {
        assert!(
            first.verdict.min_certified_gap_sq == Some(0.0),
            "an exactly identical pair must have zero certified lower gap"
        );
    } else {
        assert!(
            first.identity.control_points_differing > 0,
            "the identity verdict is false only with a recorded difference"
        );
    }
    assert_eq!(first.verdict.cells_refused, first.gap.cells_refused);
    assert_eq!(first.verdict.cells_evaluated, first.gap.cells.len());
}
