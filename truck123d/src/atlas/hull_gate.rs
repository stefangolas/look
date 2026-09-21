//! LP-W2-G2-HULL-HISTOGRAM: the G2' hull-separation depth histogram.
//!
//! The A1 identity (cleared coefficients `w_i w_j (p_i - q_j)`, homogeneous
//! form) makes the exclusion test 3D control-hull separation of two admitted
//! patches. The certified device already exists:
//! [`truck_certified::bvh::separation_certificate`] -- a deterministic float
//! direction search whose result is verified by the exact `Expansion` sign row
//! `min_a L.p_a > max_b L.q_b`, outward-rounded, heredity-tested.
//!
//! This leaf wires that device as a per-candidate-pair **counter**: starting
//! from the two patches' dehomogenized control nets, it subdivides the nets
//! adaptively (the `build_coarse_hierarchy` discipline) and records the depth at
//! which a *complete cover* of the pair certifies separated -- or a
//! distinguished never-separates marker. The histogram of those depths is the
//! G2' `phi` readout.
//!
//! **Counter plus gate.** The census stays a `LOOK_TRACE` instrument: every
//! recorded separation is one the exact certificate returned, and the counter
//! never records a separation the certificate did not certify. LP-WAVE2-HULL-GATE
//! promotes the same device to control flow through [`hull_gate_exit`]: a pair
//! whose adaptive complete cover certifies separation carries no characteristic
//! curve, so its seed stage exits before the leaf cover and the dovetail. The
//! exit is a certified-excluded pair, not a typed refusal.
//!
//! The subdivision is a de Casteljau split of the Euclidean control net at its
//! parameter midpoint (exact for the unit-weight polynomial carrier; a valid
//! convex-hull tightening for the rational carrier). A pair is certified
//! separated at depth `d` exactly when the root does not separate and, after
//! splitting, *both* halves separate at depth `d` -- the complete-cover
//! semantics that make an intersecting pair never separate.

use std::collections::BTreeMap;

use truck_certified::bvh::separation_certificate;

/// The adaptive subdivision depth ceiling, mirroring the landed
/// `build_coarse_hierarchy` coarse depth.
pub const HULL_SEP_MAX_DEPTH: u32 = 8;

/// One Euclidean control net: a row-major `rows x cols` grid of dehomogenized
/// control points. `rows` counts the `u` control positions and `cols` the `v`
/// positions, exactly the `Patch` layout the glue dehomogenizes.
#[derive(Debug, Clone, PartialEq)]
pub struct HullControlNet {
    rows: usize,
    cols: usize,
    points: Vec<[f64; 3]>,
}

impl HullControlNet {
    /// Build a control net from a row-major point grid. Refuses a zero-sized
    /// grid, a ragged grid, and any non-finite coordinate.
    pub fn new(rows: usize, cols: usize, points: Vec<[f64; 3]>) -> Option<Self> {
        if rows == 0 || cols == 0 {
            return None;
        }
        if points.len() != rows.checked_mul(cols)? {
            return None;
        }
        if points
            .iter()
            .any(|point| point.iter().any(|coordinate| !coordinate.is_finite()))
        {
            return None;
        }
        Some(Self { rows, cols, points })
    }

    /// The `u` control count.
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// The `v` control count.
    pub fn cols(&self) -> usize {
        self.cols
    }

    /// The row-major control points.
    pub fn points(&self) -> &[[f64; 3]] {
        &self.points
    }

    /// The Euclidean diameter of the control-point axis box.
    fn diameter(&self) -> f64 {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for point in &self.points {
            for axis in 0..3 {
                lo[axis] = lo[axis].min(point[axis]);
                hi[axis] = hi[axis].max(point[axis]);
            }
        }
        let span = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
        (span[0] * span[0] + span[1] * span[1] + span[2] * span[2]).sqrt()
    }

    /// Whether to split along `u`: the parameter direction with the larger
    /// adjacent-control-point spread, ties toward `u`. A degenerate `u` axis
    /// forces a `v` split.
    fn split_along_u(&self) -> bool {
        if self.rows < 2 {
            return false;
        }
        if self.cols < 2 {
            return true;
        }
        let cols = self.cols;
        let mut du = 0.0f64;
        for i in 0..(self.rows - 1) {
            for j in 0..cols {
                du = du.max(distance(
                    self.points[i * cols + j],
                    self.points[(i + 1) * cols + j],
                ));
            }
        }
        let mut dv = 0.0f64;
        for i in 0..self.rows {
            for j in 0..(cols - 1) {
                dv = dv.max(distance(
                    self.points[i * cols + j],
                    self.points[i * cols + j + 1],
                ));
            }
        }
        du >= dv
    }

    /// The de Casteljau split of the control net at its parameter midpoint:
    /// the two child nets are the exact restrictions to the lower and upper
    /// half of the current parameter box, same bidegree (the landed `IvNet`
    /// split discipline).
    pub fn split(&self) -> (Self, Self) {
        let along_u = self.split_along_u();
        let rows = self.rows;
        let cols = self.cols;
        let count = if along_u { rows } else { cols };
        let lines = if along_u { cols } else { rows };
        let index = |line: usize, position: usize| {
            if along_u {
                position * cols + line
            } else {
                line * cols + position
            }
        };
        let mut left = vec![[0.0f64; 3]; rows * cols];
        let mut right = vec![[0.0f64; 3]; rows * cols];
        for line in 0..lines {
            let mut work: Vec<[f64; 3]> = (0..count)
                .map(|position| self.points[index(line, position)])
                .collect();
            left[index(line, 0)] = work[0];
            right[index(line, count - 1)] = work[count - 1];
            for r in 1..count {
                for i in 0..(count - r) {
                    work[i] = midpoint(work[i], work[i + 1]);
                }
                let last = count - 1 - r;
                left[index(line, r)] = work[0];
                right[index(line, last)] = work[last];
            }
        }
        (
            Self {
                rows,
                cols,
                points: left,
            },
            Self {
                rows,
                cols,
                points: right,
            },
        )
    }
}

/// One candidate pair of Euclidean control nets.
#[derive(Debug, Clone, PartialEq)]
pub struct HullControlPair {
    a: HullControlNet,
    b: HullControlNet,
}

impl HullControlPair {
    /// Pair two control nets.
    pub fn new(a: HullControlNet, b: HullControlNet) -> Self {
        Self { a, b }
    }

    /// The first net.
    pub fn a(&self) -> &HullControlNet {
        &self.a
    }

    /// The second net.
    pub fn b(&self) -> &HullControlNet {
        &self.b
    }
}

/// The G2' separation-depth counter over one candidate pair, or the row-wide
/// aggregate of per-pair contributions.
///
/// `depths` is the histogram `depth -> count`; `never` counts the pairs that
/// never certified a complete cover within [`HULL_SEP_MAX_DEPTH`]; `nodes` is
/// the summed adaptive node-pair tests and `pairs` the contributing pairs.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HullSeparationCensus {
    /// The per-depth pair histogram.
    pub depths: BTreeMap<u32, usize>,
    /// The pairs that never certified a complete cover.
    pub never: usize,
    /// The summed adaptive node-pair tests.
    pub nodes: usize,
    /// The contributing pairs.
    pub pairs: usize,
}

impl HullSeparationCensus {
    /// Fold another census in (histogram-additive, counter-additive).
    pub fn merge(&mut self, other: &Self) {
        for (depth, count) in &other.depths {
            *self.depths.entry(*depth).or_insert(0) += count;
        }
        self.never += other.never;
        self.nodes += other.nodes;
        self.pairs += other.pairs;
    }

    /// The `hull_sep_hist=... hull_sep_never=...` aggregate trace body.
    pub fn format_aggregate(&self) -> String {
        format!(
            "hull_sep_hist={} hull_sep_never={}",
            format_hull_sep_hist(&self.depths),
            self.never
        )
    }
}

/// The compact `depth:count,depth:count` encoding of a separation histogram.
pub fn format_hull_sep_hist(depths: &BTreeMap<u32, usize>) -> String {
    depths
        .iter()
        .map(|(depth, count)| format!("{depth}:{count}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// The per-pair `hull_sep_diag candidate=... depth=... nodes=...` trace body.
/// A pair that never separated records the distinguished `depth=never` marker.
pub fn format_hull_sep_diag(candidate: usize, depth: Option<u32>, nodes: usize) -> String {
    match depth {
        Some(depth) => {
            format!("hull_sep_diag candidate={candidate} depth={depth} nodes={nodes}")
        }
        None => format!("hull_sep_diag candidate={candidate} depth=never nodes={nodes}"),
    }
}

/// LP-WAVE2-HULL-GATE: the per-pair `hull_sep_diag ... gate=...` trace body.
/// The landed [`format_hull_sep_diag`] shape with the gate verdict appended
/// LAST, per the frozen append-only trace rule.
pub fn format_hull_sep_diag_gate(
    candidate: usize,
    depth: Option<u32>,
    nodes: usize,
    gate: bool,
) -> String {
    format!(
        "{} gate={gate}",
        format_hull_sep_diag(candidate, depth, nodes)
    )
}

/// The G2' hull-separation depth histogram of one candidate pair.
///
/// The adaptive complete-cover proof: at each node pair the exact
/// [`separation_certificate`] is consulted first; a certified pair returns its
/// depth immediately (a child inherits its parent's certificate, so no descent
/// happens under a certified node). An uncertified pair is split -- the larger
/// net by control-hull diameter -- and both halves must certify, so an
/// intersecting pair never separates. The result is a one-pair census whose
/// `depths` holds the single first-fires depth or whose `never` is one.
pub fn separation_depth_histogram(pair: &HullControlPair) -> HullSeparationCensus {
    let mut nodes = 0usize;
    let depth = prove_cover(pair.a(), pair.b(), 0, &mut nodes);
    let mut census = HullSeparationCensus {
        pairs: 1,
        nodes,
        ..HullSeparationCensus::default()
    };
    match depth {
        Some(depth) => {
            census.depths.insert(depth, 1);
        }
        None => census.never = 1,
    }
    census
}

/// LP-WAVE2-HULL-GATE: the certified no-curve exit of one candidate pair.
///
/// A pair whose adaptive complete cover certifies separation (`never == 0`)
/// carries no characteristic curve, so its seed stage exits before the leaf
/// cover and the dovetail. The verdict is the exact `Expansion` sign row inside
/// [`separation_certificate`]; the float direction search only proposes
/// candidate directions. This is control flow, not a refusal: an exited pair is
/// a certified-excluded pair, the same class as an excluded leaf.
pub fn hull_gate_exit(pair: &HullControlPair) -> bool {
    hull_gate_exit_from_census(&separation_depth_histogram(pair))
}

/// LP-WAVE2-HULL-GATE: the gate verdict of an already-computed separation
/// census, so a caller that also records the histogram evaluates the device
/// exactly once. A complete cover (`never == 0`) is the certified exit; any
/// other outcome (the never-separates marker) falls through to the landed
/// pipeline unchanged.
pub fn hull_gate_exit_from_census(census: &HullSeparationCensus) -> bool {
    census.never == 0
}

/// The recursive complete-cover proof of one net pair. Returns the maximum
/// depth over the cover (the depth at which the whole pair is certified
/// separated), or `None` when some cover cell never certifies.
fn prove_cover(
    a: &HullControlNet,
    b: &HullControlNet,
    depth: u32,
    nodes: &mut usize,
) -> Option<u32> {
    *nodes += 1;
    if separation_certificate(a.points(), b.points()).is_some() {
        return Some(depth);
    }
    if depth >= HULL_SEP_MAX_DEPTH {
        return None;
    }
    if a.diameter() >= b.diameter() {
        let (a0, a1) = a.split();
        let left = prove_cover(&a0, b, depth + 1, nodes)?;
        let right = prove_cover(&a1, b, depth + 1, nodes)?;
        Some(left.max(right))
    } else {
        let (b0, b1) = b.split();
        let left = prove_cover(a, &b0, depth + 1, nodes)?;
        let right = prove_cover(a, &b1, depth + 1, nodes)?;
        Some(left.max(right))
    }
}

/// The component-wise midpoint of two control points (exact in binary
/// floating point).
fn midpoint(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        0.5 * (a[0] + b[0]),
        0.5 * (a[1] + b[1]),
        0.5 * (a[2] + b[2]),
    ]
}

/// The Euclidean distance between two control points.
fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}
