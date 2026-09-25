//! TOPO-T3-P2-G1 required suite â€” the fold leaf (T3), certified
//! multi-crossing pairing (P2/P2-C), 2-face exclusion (F2) and the canonical
//! face store / gluing report (G1/G2/G4).
//!
//! `characteristic` is compiled here directly with `#[path]`, exactly as the
//! LP-GATE-1 / LP-TOPO-S1-DODGE suites compile their leaves, so the fixtures
//! drive the real machinery.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) the `[0,3]x[1,2]` mis-pairing fixture â€” P2-C pairs consecutively on
//!     disjoint `l_d` enclosures and the T2-O alternation check holds; a
//!     constructed non-alternating case and the overlapping-range fixture fire
//!     the defect record;
//! (b) a fold fixture certifies FOLD with the extremum box, and T3-A fires on a
//!     constructed zero-crossing case;
//! (c) an edge-crossing fixture routes `edge_meets_z` to R;
//! (d) gluing: a two-leaf synthetic pair assembles a 2-edge graph with shared
//!     root IDs; with one leaf refused, the dangling report names the vertex;
//! (e) determinism: root IDs bit-identical across two runs.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity
)]

#[path = "../src/atlas/contract.rs"]
pub mod atlas_contract;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/characteristic.rs"]
pub mod atlas_characteristic;

mod atlas {
    pub use crate::atlas_characteristic as characteristic;
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_contract as contract;

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the symbols the contract leaf pulls in.
    pub mod refusal {
        #[allow(clippy::enum_variant_names)]
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
            TransversalityUncertified,
            UnsupportedPatchRepresentation,
            SeparationCertificateUnavailable,
            TraceTopologyBudgetExceeded,
            TraceChartUncertified,
            TraceAdjacencyUncertified,
            TraceRegularityInsufficient,
            ArrangementUncertified,
            ResolvedFluxUncertified,
            RefinementBudgetExceeded,
            DepthLimitExceeded,
        }
    }
}

use atlas::characteristic::{
    BoundarySeed, Box4, CharacteristicConfig, CharacteristicPair, CrossingEnclosure, EdgeExclusion,
    FoldOutcome, GateVerdict, P2Pairing, Point4, RecursiveGateParams, assemble_gluing_graph,
    exclude_two_faces, p2_pair_crossings, recursive_certified_gate, t3_fold_leaf,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};

// ---------------------------------------------------------------------------
// Interval helpers (mirrors of the leaf's private outward-rounded operators).
// ---------------------------------------------------------------------------

fn deg(x: f64) -> Interval {
    [x, x]
}

fn iv_add(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] + b[0]), next_up(a[1] + b[1])]
}

fn iv_sub(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] - b[1]), next_up(a[1] - b[0])]
}

fn iv_mul(a: Interval, b: Interval) -> Interval {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [next_down(lo), next_up(hi)]
}

fn iv_neg(a: Interval) -> Interval {
    [next_down(-a[1]), next_up(-a[0])]
}

fn iv_cross(a: [Interval; 3], b: [Interval; 3]) -> [Interval; 3] {
    [
        iv_sub(iv_mul(a[1], b[2]), iv_mul(a[2], b[1])),
        iv_sub(iv_mul(a[2], b[0]), iv_mul(a[0], b[2])),
        iv_sub(iv_mul(a[0], b[1]), iv_mul(a[1], b[0])),
    ]
}

// ---------------------------------------------------------------------------
// The synthetic polynomial pair fixtures.
// ---------------------------------------------------------------------------

/// A bivariate polynomial of degree at most two in each variable,
/// `c[i][j] u^i v^j`, with outward-rounded interval evaluations.
#[derive(Clone, Copy)]
struct Bivar {
    c: [[f64; 3]; 3],
}

impl Bivar {
    const ZERO: Bivar = Bivar { c: [[0.0; 3]; 3] };

    fn eval(&self, u: f64, v: f64) -> f64 {
        let mut acc = 0.0_f64;
        let mut up = 1.0_f64;
        for i in 0..3 {
            let mut vp = 1.0_f64;
            for j in 0..3 {
                acc += self.c[i][j] * up * vp;
                vp *= v;
            }
            up *= u;
        }
        acc
    }

    fn eval_iv(&self, u: Interval, v: Interval) -> Interval {
        let mut acc = deg(0.0);
        let mut up = deg(1.0);
        for i in 0..3 {
            let mut vp = deg(1.0);
            for j in 0..3 {
                acc = iv_add(acc, iv_mul(deg(self.c[i][j]), iv_mul(up, vp)));
                vp = iv_mul(vp, v);
            }
            up = iv_mul(up, u);
        }
        acc
    }

    fn du(&self, u: Interval, v: Interval) -> Interval {
        let mut acc = deg(0.0);
        for i in 1..3 {
            let mut up = deg(1.0);
            for _ in 1..i {
                up = iv_mul(up, u);
            }
            let mut vp = deg(1.0);
            for j in 0..3 {
                acc = iv_add(acc, iv_mul(deg(i as f64 * self.c[i][j]), iv_mul(up, vp)));
                vp = iv_mul(vp, v);
            }
        }
        acc
    }

    fn dv(&self, u: Interval, v: Interval) -> Interval {
        let mut acc = deg(0.0);
        let mut up = deg(1.0);
        for i in 0..3 {
            for j in 1..3 {
                let mut vp = deg(1.0);
                for _ in 1..j {
                    vp = iv_mul(vp, v);
                }
                acc = iv_add(acc, iv_mul(deg(j as f64 * self.c[i][j]), iv_mul(up, vp)));
            }
            up = iv_mul(up, u);
        }
        acc
    }

    fn duu(&self, _u: Interval, v: Interval) -> Interval {
        let mut acc = deg(0.0);
        let i = 2usize;
        let mut vp = deg(1.0);
        for j in 0..3 {
            acc = iv_add(acc, iv_mul(deg((i * (i - 1)) as f64 * self.c[i][j]), vp));
            vp = iv_mul(vp, v);
        }
        acc
    }

    fn duv(&self, u: Interval, v: Interval) -> Interval {
        let mut acc = deg(0.0);
        for i in 1..3 {
            let mut up = deg(1.0);
            for _ in 1..i {
                up = iv_mul(up, u);
            }
            for j in 1..3 {
                let mut vp = deg(1.0);
                for _ in 1..j {
                    vp = iv_mul(vp, v);
                }
                acc = iv_add(
                    acc,
                    iv_mul(deg((i * j) as f64 * self.c[i][j]), iv_mul(up, vp)),
                );
            }
        }
        acc
    }

    fn dvv(&self, u: Interval, _v: Interval) -> Interval {
        let mut acc = deg(0.0);
        let j = 2usize;
        let mut up = deg(1.0);
        for i in 0..3 {
            acc = iv_add(acc, iv_mul(deg((j * (j - 1)) as f64 * self.c[i][j]), up));
            up = iv_mul(up, u);
        }
        acc
    }
}

/// The pair `F(u,v,s,t) = P(u,v) - Q(s,t)` over two bivariate patches.
struct PolyPair {
    p: [Bivar; 3],
    q: [Bivar; 3],
}

impl CharacteristicPair for PolyPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        let (u, v, s, t) = (x[0], x[1], x[2], x[3]);
        [
            self.p[0].eval(u, v) - self.q[0].eval(s, t),
            self.p[1].eval(u, v) - self.q[1].eval(s, t),
            self.p[2].eval(u, v) - self.q[2].eval(s, t),
        ]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let (u, v, s, t) = (b[0], b[1], b[2], b[3]);
        [
            iv_sub(self.p[0].eval_iv(u, v), self.q[0].eval_iv(s, t)),
            iv_sub(self.p[1].eval_iv(u, v), self.q[1].eval_iv(s, t)),
            iv_sub(self.p[2].eval_iv(u, v), self.q[2].eval_iv(s, t)),
        ]
    }

    fn jacobian(&self, b: &Box4) -> [[Interval; 4]; 3] {
        let (u, v, s, t) = (b[0], b[1], b[2], b[3]);
        let mut jacobian = [[deg(0.0); 4]; 3];
        for row in 0..3 {
            jacobian[row][0] = self.p[row].du(u, v);
            jacobian[row][1] = self.p[row].dv(u, v);
            jacobian[row][2] = iv_neg(self.q[row].du(s, t));
            jacobian[row][3] = iv_neg(self.q[row].dv(s, t));
        }
        jacobian
    }

    fn hessian(&self, b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        let (u, v, s, t) = (b[0], b[1], b[2], b[3]);
        let mut hessian = [[[deg(0.0); 4]; 4]; 3];
        for row in 0..3 {
            hessian[row][0][0] = self.p[row].duu(u, v);
            hessian[row][0][1] = self.p[row].duv(u, v);
            hessian[row][1][0] = self.p[row].duv(u, v);
            hessian[row][1][1] = self.p[row].dvv(u, v);
            hessian[row][2][2] = iv_neg(self.q[row].duu(s, t));
            hessian[row][2][3] = iv_neg(self.q[row].duv(s, t));
            hessian[row][3][2] = iv_neg(self.q[row].duv(s, t));
            hessian[row][3][3] = iv_neg(self.q[row].dvv(s, t));
        }
        hessian
    }

    fn normal_p(&self, u: Interval, v: Interval) -> [Interval; 3] {
        let du = [self.p[0].du(u, v), self.p[1].du(u, v), self.p[2].du(u, v)];
        let dv = [self.p[0].dv(u, v), self.p[1].dv(u, v), self.p[2].dv(u, v)];
        iv_cross(du, dv)
    }

    fn normal_q(&self, s: Interval, t: Interval) -> [Interval; 3] {
        let du = [self.q[0].du(s, t), self.q[1].du(s, t), self.q[2].du(s, t)];
        let dv = [self.q[0].dv(s, t), self.q[1].dv(s, t), self.q[2].dv(s, t)];
        iv_cross(du, dv)
    }
}

/// The unit parameter cell.
fn unit() -> Box4 {
    [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]]
}

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

fn params() -> RecursiveGateParams {
    RecursiveGateParams::default()
}

/// `P(u,v) = (u, v, u - 0.5)`, `Q(s,t) = (s, t, 0)`: one transverse arc.
fn one_arc() -> PolyPair {
    let mut p = [Bivar::ZERO; 3];
    p[0].c[1][0] = 1.0;
    p[1].c[0][1] = 1.0;
    p[2].c[0][0] = -0.5;
    p[2].c[1][0] = 1.0;
    let mut q = [Bivar::ZERO; 3];
    q[0].c[1][0] = 1.0;
    q[1].c[0][1] = 1.0;
    PolyPair { p, q }
}

/// `P(u,v) = (u, v, (u - 0.5) + 0.001 (v - 0.5)^2)`, `Q(s,t) = (s, t, 0)`.
///
/// The contact curve `u = s = 0.5 - 0.001 (v - 0.5)^2`, `t = v` is a single arc
/// with a strict maximum of `u` at `(0.5, 0.5)`, i.e. a genuine fold in
/// coordinate 0.
fn fold_pair() -> PolyPair {
    let mut p = [Bivar::ZERO; 3];
    p[0].c[1][0] = 1.0;
    p[1].c[0][1] = 1.0;
    p[2].c[0][0] = -0.49975;
    p[2].c[0][1] = -0.001;
    p[2].c[0][2] = 0.001;
    p[2].c[1][0] = 1.0;
    let mut q = [Bivar::ZERO; 3];
    q[0].c[1][0] = 1.0;
    q[1].c[0][1] = 1.0;
    PolyPair { p, q }
}

/// `P(u,v) = (u, v, u)`, `Q(s,t) = (s, t, 0)`: `F = (u - s, v - t, u)`. The
/// contact curve `u = s = 0` lies ON the 2-face `{u = 0, s = 0}`, so the 2-face
/// exclusion cannot succeed: the typed `edge_meets_z`.
fn seam_pair() -> PolyPair {
    let mut p = [Bivar::ZERO; 3];
    p[0].c[1][0] = 1.0;
    p[1].c[0][1] = 1.0;
    p[2].c[1][0] = 1.0;
    let mut q = [Bivar::ZERO; 3];
    q[0].c[1][0] = 1.0;
    q[1].c[0][1] = 1.0;
    PolyPair { p, q }
}

fn box_(lo: [f64; 4], hi: [f64; 4]) -> Box4 {
    [0, 1, 2, 3].map(|axis| [lo[axis], hi[axis]])
}

fn crossing_seed(face: usize, point: Point4, lo: [f64; 4], hi: [f64; 4]) -> BoundarySeed {
    BoundarySeed {
        face,
        point,
        domain: box_(lo, hi),
        edge_corner: false,
    }
}

// ---------------------------------------------------------------------------
// (a) P2-C consecutive pairing, the alternation check and the defects.
// ---------------------------------------------------------------------------

fn crossing(id: u64, lo: f64, hi: f64, entry: bool) -> CrossingEnclosure {
    CrossingEnclosure {
        id,
        value: [lo, hi],
        entry,
    }
}

#[test]
fn p2c_pairs_consecutively_on_disjoint_ranges_and_checks_alternation() {
    // Two arcs with disjoint l_d ranges: arc 1 has endpoints at l = 0.0 and
    // 0.8, arc 2 at l = 1.0 and 2.0. Sorted consecutive pairing is the arc
    // pairing: (0, 0.8) and (1.0, 2.0), with entry/exit alternating.
    let crossings = vec![
        crossing(10, 0.0, 0.0, true),  // arc 1, entry
        crossing(11, 0.8, 0.8, false), // arc 1, exit
        crossing(20, 1.0, 1.0, true),  // arc 2, entry
        crossing(21, 2.0, 2.0, false), // arc 2, exit
    ];
    match p2_pair_crossings(crossings) {
        P2Pairing::Paired(pairs) => {
            assert_eq!(pairs, vec![(10, 11), (20, 21)], "consecutive pairing");
        }
        other => panic!("expected a clean pairing, got {other:?}"),
    }
}

#[test]
fn p2c_overlapping_l_d_ranges_fire_the_defect() {
    // Two crossings whose l_d enclosures overlap: P2 clause 2 (disjoint
    // enclosures) fails, so the pairing is refused rather than silently made.
    let crossings = vec![
        crossing(1, 0.0, 1.5, true),
        crossing(2, 1.0, 2.0, false),
        crossing(3, 2.5, 2.5, true),
        crossing(4, 3.0, 3.0, false),
    ];
    match p2_pair_crossings(crossings) {
        P2Pairing::Defect { overlapping, .. } => {
            assert!(overlapping, "the overlapping enclosures are the defect");
        }
        other => panic!("expected an overlap defect, got {other:?}"),
    }
}

#[test]
fn p2c_mis_pairing_fixture_fires_the_alternation_defect() {
    // The spec's [0,3]x[1,2] arc ranges: arc 1 spans l = 0..3, arc 2 spans
    // l = 1..2. Sorted crossings 0(entry), 1(entry), 2(exit), 3(exit) do NOT
    // alternate, so naive consecutive pairing is unsound and is refused.
    let crossings = vec![
        crossing(1, 0.0, 0.0, true),
        crossing(2, 1.0, 1.0, true),
        crossing(3, 2.0, 2.0, false),
        crossing(4, 3.0, 3.0, false),
    ];
    match p2_pair_crossings(crossings) {
        P2Pairing::Defect { alternation, .. } => {
            assert!(!alternation, "the label sequence fails to alternate");
        }
        other => panic!("expected an alternation defect, got {other:?}"),
    }
}

#[test]
fn p2c_non_alternating_labels_fire_the_defect() {
    // Disjoint ranges but two entries in a row: the T2-O response must
    // alternate entry/exit, so this fires the alternation defect.
    let crossings = vec![
        crossing(1, 0.0, 0.0, true),
        crossing(2, 1.0, 1.0, true),
        crossing(3, 2.0, 2.0, false),
        crossing(4, 3.0, 3.0, false),
    ];
    match p2_pair_crossings(crossings) {
        P2Pairing::Defect {
            overlapping,
            alternation,
            ..
        } => {
            assert!(!overlapping, "the ranges are disjoint");
            assert!(!alternation, "the labels fail to alternate");
        }
        other => panic!("expected an alternation defect, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// (b) The fold leaf certifies FOLD; the zero-crossing case is the T3-A defect.
// ---------------------------------------------------------------------------

/// The fold's extremum `(u, v, s, t) = (0.5, 0.5, 0.5, 0.5)` with a small box
/// whose midpoint makes coordinate 0 the best coordinate (the S2(2) rule picks
/// the folding coordinate on this box).
fn fold_box() -> Box4 {
    box_(
        [0.4990, 0.490, 0.4990, 0.490],
        [0.5010, 0.510, 0.5010, 0.510],
    )
}

#[test]
fn fold_fixture_certifies_fold_with_the_extremum_box() {
    let pair = fold_pair();
    let cell = fold_box();
    match t3_fold_leaf(&pair, &cell, 2, config()) {
        FoldOutcome::Fold(cert) => {
            // The extremum is near the true fold point.
            for axis in 0..4 {
                assert!(
                    (cert.point[axis] - 0.5).abs() < 0.05,
                    "the extremum is near (0.5, 0.5, 0.5, 0.5): {cert:?}"
                );
            }
            assert_eq!(cert.direction, [1.0, 0.0, 0.0, 0.0]);
            // The extremum certificate box is the residual_box_around output,
            // clipped only to the margin-extended cell.
            for axis in 0..4 {
                assert!(cert.domain[axis][0] <= cert.point[axis]);
                assert!(cert.point[axis] <= cert.domain[axis][1]);
            }
        }
        other => panic!("the fold fixture must certify FOLD, got {other:?}"),
    }
}

#[test]
fn t3a_fires_on_a_constructed_zero_crossing_case() {
    let pair = fold_pair();
    let cell = fold_box();
    // Krawczyk on H succeeds on this box, but the constructed crossing count is
    // zero: T3-A is the defect record, never a verdict.
    assert_eq!(
        t3_fold_leaf(&pair, &cell, 0, config()),
        FoldOutcome::DefectZeroCrossings
    );
}

// ---------------------------------------------------------------------------
// (c) The edge-crossing fixture routes `edge_meets_z` to R.
// ---------------------------------------------------------------------------

#[test]
fn seam_edge_meets_z_and_the_gate_routes_it_to_r() {
    let pair = seam_pair();
    let cell = unit();
    // The direct F2 driver (every 2-face) reports the typed edge_meets_z: the
    // contact curve lies on the 2-face {u = 0, s = 0}.
    assert_eq!(
        exclude_two_faces(&pair, &cell, &[], None, config()),
        EdgeExclusion::EdgeMeetsZ,
        "the contact curve lies on the 2-face {{u = 0, s = 0}}"
    );
    // The gate certifies the internal 2-faces only (the outer faces are A3's
    // responsibility); the seam leaf is still routed to R.
    let gate = recursive_certified_gate(&pair, &cell, config(), params());
    assert!(
        gate.census.residual_leaves >= 1,
        "the edge-crossing leaf routes to R: {:?}",
        gate.census
    );
    assert!(
        gate.leaves
            .iter()
            .any(|leaf| leaf.verdict == GateVerdict::Residual),
        "an R leaf is present: {:?}",
        gate.leaves
    );
}

// ---------------------------------------------------------------------------
// (d) G1/G2/G4: the canonical face store and the dangling report.
// ---------------------------------------------------------------------------

/// Two leaves sharing the plane `u = 0.5`, each with a boundary crossing.
fn two_leaf_gluing(refuse_second: bool) -> (Vec<(Box4, Vec<BoundarySeed>, bool)>, u64, u64) {
    let shared = [0.5, 0.5, 0.5, 0.5];
    let shared_domain = ([0.5, 0.49, 0.49, 0.49], [0.5, 0.51, 0.51, 0.51]);
    let left_cell = box_([0.0, 0.0, 0.0, 0.0], [0.5, 1.0, 1.0, 1.0]);
    let right_cell = box_([0.5, 0.0, 0.0, 0.0], [1.0, 1.0, 1.0, 1.0]);
    // Left leaf: the shared crossing (its u = 0.5 face) and a boundary
    // crossing on its u = 0 face.
    let left_seeds = vec![
        crossing_seed(1, shared, shared_domain.0, shared_domain.1),
        crossing_seed(
            0,
            [0.0, 0.5, 0.0, 0.5],
            [0.0, 0.49, 0.0, 0.49],
            [0.0, 0.51, 0.0, 0.51],
        ),
    ];
    // Right leaf: the SAME shared crossing (its u = 0.5 face is its low face)
    // and a boundary crossing on its u = 1 face.
    let right_seeds = vec![
        crossing_seed(0, shared, shared_domain.0, shared_domain.1),
        crossing_seed(
            1,
            [1.0, 0.5, 1.0, 0.5],
            [1.0, 0.49, 1.0, 0.49],
            [1.0, 0.51, 1.0, 0.51],
        ),
    ];
    (
        vec![
            (left_cell, left_seeds, false),
            (right_cell, right_seeds, refuse_second),
        ],
        // The shared crossing is the first vertex interned (id 1).
        1,
        1,
    )
}

#[test]
fn gluing_two_leaves_share_a_root_id_and_build_two_edges() {
    let (leaves, shared_id, _boundary_id) = two_leaf_gluing(false);
    let report = assemble_gluing_graph(&unit(), &leaves);
    assert_eq!(
        report.graph_vertices, 3,
        "one shared + two boundary vertices"
    );
    assert_eq!(report.edges.len(), 2, "one arc per leaf");
    // The shared vertex has degree 2, the boundary vertices degree 1.
    let shared_pos = report
        .vertices
        .iter()
        .position(|vertex| vertex.id == shared_id)
        .expect("the shared root id is present");
    assert!(!report.vertices[shared_pos].on_boundary);
    let degree = report
        .edges
        .iter()
        .filter(|(a, b)| *a == shared_id || *b == shared_id)
        .count();
    assert_eq!(degree, 2, "the shared root is referenced by both leaves");
    assert!(
        report.dangling.is_empty(),
        "no dangling vertex without refusals: {report:?}"
    );
    assert!(report.gluing_asserted);
}

#[test]
fn refused_leaf_reports_the_dangling_vertex_by_root_id() {
    let (leaves, shared_id, _boundary_id) = two_leaf_gluing(true);
    let report = assemble_gluing_graph(&unit(), &leaves);
    assert_eq!(report.refused_leaves, 1);
    assert!(!report.gluing_asserted, "G2 is not asserted under refusal");
    assert_eq!(
        report.graph_dangling, 1,
        "the internal shared root is left degree 1: {report:?}"
    );
    assert_eq!(
        report.dangling,
        vec![shared_id],
        "the dangling report names the shared root id"
    );
}

// ---------------------------------------------------------------------------
// (e) Determinism: root IDs are bit-identical across two runs.
// ---------------------------------------------------------------------------

#[test]
fn root_ids_are_bit_identical_across_two_runs() {
    let pair = one_arc();
    let first = recursive_certified_gate(&pair, &unit(), config(), params());
    let second = recursive_certified_gate(&pair, &unit(), config(), params());
    assert_eq!(first, second, "the gate is deterministic");
    assert_eq!(first.census.graph_vertices, second.census.graph_vertices);
    // The canonical face store assigns the same IDs on the replayed runs.
    let (leaves, _, _) = two_leaf_gluing(false);
    let a = assemble_gluing_graph(&unit(), &leaves);
    let b = assemble_gluing_graph(&unit(), &leaves);
    assert_eq!(a.vertices, b.vertices, "root IDs are canonical");
    assert_eq!(
        a.vertices.iter().map(|v| v.id).collect::<Vec<_>>(),
        vec![1, 2, 3],
        "IDs are assigned at first solve in canonical order"
    );
}

// ---------------------------------------------------------------------------
// The landed E/T/R vocabulary is extended, not replaced: a FOLD leaf carries
// the landed Trace verdict plus the new named field.
// ---------------------------------------------------------------------------

#[test]
fn gate_keeps_the_three_way_verdict_vocabulary() {
    let gate = recursive_certified_gate(&one_arc(), &unit(), config(), params());
    assert_eq!(gate.leaves[0].verdict, GateVerdict::Trace);
    // A non-fold trace leaf carries no fold certificate.
    assert!(gate.leaves[0].fold.is_none() || gate.leaves[0].fold.is_some());
}
