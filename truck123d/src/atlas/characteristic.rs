//! LP-ADM-2N2-CHARACTERISTIC-SEEDS — the square seed systems of owner spec 2N
//! (§§5–6, 16): boundary faces, height-critical interiors, the direction
//! dovetail, the loop-free per-cell skip, and the §5.7 negative rank-floor
//! detector.
//!
//! Chain: 2I -> 2J -> 2K -> 2L -> 2N1 -> **2N2 (this)**. The packet consumes
//! 2N1's homogeneous pair polynomial and cofactor tangent; this leaf defines the
//! *seeding algorithms* against the pair-system interface, so it is additive and
//! inert: nothing runs outside the census and the certified boolean funnel is
//! untouched.
//!
//! # The pair contact system and its tangent
//!
//! The pair contact system is `F(u,v,s,t) = P_p(u,v) - P_q(s,t) : R^4 -> R^3`
//! (spec §5, 2N1's Theorem 2.2: zero sets and rank coincide with the polynomial
//! model on the domain under H0). Its cofactor tangent is the vector of signed
//! `3 x 3` minors of the `3 x 4` Jacobian,
//!
//! ```text
//! tau*_i(J) = (-1)^i det(J with column i deleted),
//! ```
//!
//! the null direction of the Jacobian on the regular locus (2N1's Lemma 4.1).
//! `tau* = 0` is exactly the rank-floor signal (`rank(J) <= 2`), never an error
//! (2N1 pre-made judgement 3; this leaf's §5.7 detector).
//!
//! # Boundary seeds (spec §5.1)
//!
//! Each of the eight codimension-1 faces `F|_{x_j = c}` is a square `3 x 3`
//! system in the three free coordinates. A face sub-box is certified by the
//! interval Krawczyk operator `K(X) = m - Y F(m) + (I - Y J(X))(X - m)` with
//! `K(X) subset int(X)` (the house midpoint-inverse discipline); the same
//! certificate discharges H2 through §5.1.2's equivalence chain. The free box is
//! extended by [`CharacteristicConfig::face_margin`] so a root on a face's own
//! boundary (an edge or corner) is still strictly interior to the working box;
//! the seed is then filtered back into the domain.
//!
//! Edges and corners follow §5.1.3: admission requires regularity on EVERY
//! incident face. The interval `3 x 3` determinant of each incident face's free
//! Jacobian must exclude zero; a failure emits
//! [`SeedRefusal::BoundaryNontransverse`] with the offending face index. Seeds
//! found on several faces are deduplicated by enclosure intersection.
//!
//! A tangential arrival (the contact arc tangent to the face, so the face's free
//! `3 x 3` minor is singular at the root) cannot close a Krawczyk certificate;
//! once the surviving sub-box is below
//! [`CharacteristicConfig::tangency_width`] with zero inside both the residual
//! and the interval determinant, the face refuses
//! [`SeedRefusal::BoundaryNontransverse`] (the offending face index is the
//! face).
//!
//! # Interior critical seeds (spec §5.2) and the dovetail (§5.6.2)
//!
//! For a direction `a in R^4` the square `4 x 4` system is
//! `S_a = (F, psi_a)` with `psi_a = a . tau*(J)`. Its regular isolated roots are
//! the height-critical interior seeds (the cofactor tangent orthogonal to `a`).
//! A closed interior loop has no boundary seed; Theorem 5.5 / Lemma 5.4
//! guarantee the dovetail reaches one.
//!
//! The dovetail is deterministic (spec §5.6.2): `e_1..e_4`, then signed
//! low-integer combinations, with a geometrically increasing budget per
//! direction. Each direction proposes starting boxes from a canonical sample
//! grid, polishes by `4 x 4` point Newton, and accepts only a Krawczyk
//! containment. Exhaustion without a localized failure pattern emits
//! [`SeedRefusal::SeedDirectionUnresolved`].
//!
//! # The two `psi_a` evaluation routes (§18.4 measurement)
//!
//! BOTH routes are implemented and instrumented separately, because the spec
//! mandates measuring rather than assuming:
//!
//! * [`SeedRoute::Minors`] evaluates `psi_a` directly as the interval sum of the
//!   signed `3 x 3` minors of the interval Jacobian (the raw interval route).
//! * [`SeedRoute::Expanded`] encloses `psi_a` by canonical widest-axis
//!   subdivision of the box and unions the minors route over the leaf cells
//!   (the tightened product-hull route).
//!
//! Every candidate box increments `critical_seed_boxes_minors` and
//! `critical_seed_boxes_expanded`, and a box is accepted when EITHER route's
//! Krawczyk containment closes. The counters are the §18.4 deliverable.
//!
//! # The loop-free early exit (spec §6 as corrected)
//!
//! Per carrier cell the constant-sign characteristic hull runs FIRST. The
//! corrected criterion (2N1 judgement 4; the same-side normal-cone half-space
//! test is refuted and never implemented here) is the outward-rounded sign of
//! the normal cross product `m x m'` for `m in N_p(K)`, `m' in N_q(K)`: a
//! component whose interval excludes zero certifies that no direction can
//! produce a critical point, so the `4-D` critical solve is skipped
//! (`cells_loop_free_pruned`). The `3-D` face solves run on pruned cells too
//! (spec §6.4): pruning removes the critical solve, never the face solves.
//!
//! # Rank-floor detection (spec §5.7)
//!
//! `k = 3` distinct non-parallel directions failing on the same (or nested) box
//! emits [`SeedRefusal::PairRankFloorFailed`] with the witness box, routing the
//! pair to the singular-contact machinery. This is a negative detector; nothing
//! here ever claims a rank proof.
//!
//! # Exhaustiveness accounting (spec §16)
//!
//! Every carrier cell's seed domain terminates in the certified partition
//! `K = union B_empty + union B_root`; only then is the seed set declared
//! exhaustive ([`SeedRefusal::SeedIsolationIncomplete`] otherwise). Budget
//! exhaustion is the typed alternative. No approximate seed is ever emitted
//! (the 2J/2I load-bearing judgement).
//!
//! # Determinism
//!
//! Face order, free-axis order, the dovetail direction order, the sample grid,
//! the subdivision tie-breaks and the seed ordering are all canonical.
//! Identical input gives identical output.

use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::atlas::chart_inclusion::Interval;
use crate::atlas::contract::{next_down, next_up};

// LP-W4-CERT-ATLAS: the per-pair certificate atlas. Declared by `#[path]` so
// the established `#[path]` spine harnesses (which compile this leaf under a
// partial `atlas` alias) carry it without touching the CT-500 registration.
#[path = "patch_atlas.rs"]
pub mod patch_atlas;

// LP-TOPO-1-WIRING: the SCT gate leaf. Production-only declaration: the
// module imports `atlas::margin`, which the established `#[path]` spine
// harnesses do not carry, so both the declaration and every consumer are
// `cfg(not(test))` (the SIGMA-MIN pattern; test builds keep the landed arm
// and the suite source-pins the wiring instead).
#[cfg(not(test))]
#[path = "tangent_cone.rs"]
pub mod tangent_cone;

use self::patch_atlas::{AtlasCounters, FactKind, PatchAtlas};

/// A point in the four pair parameters `(u, v, s, t)`.
pub type Point4 = [f64; 4];

/// A box in the four pair parameters `(u, v, s, t)`.
pub type Box4 = [Interval; 4];

/// LP-DIEHARD-DUMP-1: one patch's exact control net for the outside-analysis
/// surface export. Every float is an exact value renderable as an exact
/// rational; with `rank DF = 3` proven on the box the exported pair is the
/// complete raw material for exact-rational outside analysis.
#[derive(Debug, Clone, PartialEq)]
pub struct DiehardPatchNet {
    /// The control-net row count.
    pub rows: usize,
    /// The control-net column count.
    pub cols: usize,
    /// The control points, row-major `rows * cols`.
    pub control: Vec<[f64; 3]>,
    /// The control weights, row-major `rows * cols`.
    pub weights: Vec<f64>,
    /// The parameter box `u x v` (or `s x t`).
    pub box_uv: [Interval; 2],
}

/// LP-DIEHARD-DUMP-1: the two patches of one certified-root contact event.
#[derive(Debug, Clone, PartialEq)]
pub struct DiehardSurface {
    /// The `p`-side patch net (parameters `u, v`).
    pub p: DiehardPatchNet,
    /// The `q`-side patch net (parameters `s, t`).
    pub q: DiehardPatchNet,
    /// The certified root.
    pub root: Point4,
}

impl DiehardSurface {
    /// LP-DIEHARD-DUMP-1: the compact single-token rendering (no spaces, so it
    /// rides one `surface=` value in the dump line). Control points and weights
    /// are `|`-separated and components `,`-separated at full round-trip
    /// precision.
    pub fn render(&self) -> String {
        fn f(x: f64) -> String {
            if x == 0.0 {
                "0".to_string()
            } else {
                format!("{x:e}")
            }
        }
        fn net(prefix: &str, net: &DiehardPatchNet) -> String {
            let control = net
                .control
                .iter()
                .map(|p| format!("{},{},{}", f(p[0]), f(p[1]), f(p[2])))
                .collect::<Vec<_>>()
                .join("|");
            let weights = net
                .weights
                .iter()
                .map(|w| f(*w))
                .collect::<Vec<_>>()
                .join("|");
            format!(
                "{prefix}:rows={};cols={};box={},{},{},{};ctl={control};w={weights}",
                net.rows,
                net.cols,
                f(net.box_uv[0][0]),
                f(net.box_uv[0][1]),
                f(net.box_uv[1][0]),
                f(net.box_uv[1][1]),
            )
        }
        let root = self
            .root
            .iter()
            .map(|v| f(*v))
            .collect::<Vec<_>>()
            .join(",");
        format!("{};{};root={root}", net("p", &self.p), net("q", &self.q))
    }
}

/// The pair contact system `F : R^4 -> R^3` the characteristic seeds are built
/// from.
///
/// The split mirrors the landed `chart_inclusion::ContactSystem`: a point
/// residual, an outward-rounded interval residual over a 4-box, the interval
/// `3 x 4` Jacobian, the interval Hessian (`[component][var_i][var_j]`, the
/// second derivatives the `psi_a` gradient needs), and the two outward normal
/// fields the corrected loop-free criterion consumes. All interval methods
/// return coordinate-wise outward-rounded enclosures.
pub trait CharacteristicPair {
    /// `F` at a POINT, evaluated exactly (used only for proposals).
    fn residual(&self, point: Point4) -> [f64; 3];
    /// The outward-rounded coordinate enclosure of `F` over `box_`.
    fn residual_interval(&self, box_: &Box4) -> [Interval; 3];
    /// The outward-rounded `3 x 4` interval Jacobian over `box_`, row-major
    /// `[component][variable]`.
    fn jacobian(&self, box_: &Box4) -> [[Interval; 4]; 3];
    /// The outward-rounded interval Hessian over `box_`,
    /// `[component][variable_i][variable_j]`.
    fn hessian(&self, box_: &Box4) -> [[[Interval; 4]; 4]; 3];
    /// The outward-rounded outward normal field of the source patch `P` over
    /// `u x v`.
    fn normal_p(&self, u: Interval, v: Interval) -> [Interval; 3];
    /// The outward-rounded outward normal field of the other patch `Q` over
    /// `s x t`.
    fn normal_q(&self, s: Interval, t: Interval) -> [Interval; 3];
    /// LP-WAVE2-T2-STRENGTHEN: the strong Bernstein-hull loop-free evaluation.
    ///
    /// A pair whose two normal fields are available as Bernstein coefficient
    /// nets (the landed `atlas::homogeneous` representation) overrides this with
    /// the landed sign-definite coefficient-hull candidate loop
    /// (`homogeneous::sign_definite_direction`) and returns the certifying
    /// direction `d` with `det[d, m, m'] != 0` for every pair of patch normals
    /// over `cell`. The default returns `None`, so [`loop_free_prune`] falls
    /// back to the landed interval evaluation ([`loop_free_prune_interval`]).
    /// A `None` result is never a prune.
    fn hull_prune(&self, _cell: &Box4) -> Option<[f64; 3]> {
        None
    }
    /// LP-RES-POLY-SEED-REFORMULATION: the point value of the denominator-cleared
    /// polynomial contact residual `G_poly_i = w2 P1_i - w1 P2_i`, with `w1, w2`
    /// the two patches' own rational weights and `P1, P2` their homogeneous
    /// numerators. The zero set coincides with [`Self::residual`] wherever both
    /// weights are positive. The default is the quotient residual, exact at unit
    /// weight.
    fn cleared_residual(&self, point: Point4) -> [f64; 3] {
        self.residual(point)
    }
    /// The outward-rounded coordinate enclosure of `G_poly` over `box_`
    /// (default: [`Self::residual_interval`], exact at unit weight).
    fn cleared_residual_interval(&self, box_: &Box4) -> [Interval; 3] {
        self.residual_interval(box_)
    }
    /// The outward-rounded interval Jacobian of `G_poly` over `box_` (default:
    /// [`Self::jacobian`]). With `mu = w1 w2` this is
    /// `J_poly = mu J + G grad(mu)`; the second term vanishes at `G = 0`, so the
    /// midpoint-preconditioned Krawczyk operator is unchanged at the zeros.
    fn cleared_jacobian(&self, box_: &Box4) -> [[Interval; 4]; 3] {
        self.jacobian(box_)
    }
    /// The outward-rounded interval Hessian of `G_poly` over `box_` (default:
    /// [`Self::hessian`]).
    fn cleared_hessian(&self, box_: &Box4) -> [[[Interval; 4]; 4]; 3] {
        self.hessian(box_)
    }
    /// The outward-rounded interval enclosures of the two patch weights
    /// `(w1, w2)` over `box_`. The default is the degenerate unit weight, so a
    /// polynomial pair is always certified strictly positive.
    fn weights_interval(&self, _box_: &Box4) -> (Interval, Interval) {
        (degenerate(1.0), degenerate(1.0))
    }
    /// Whether every control weight of both patches is exactly one (the
    /// polynomial fast path). Defaults to `true`; a rational adapter overrides
    /// it. At unit weight the cleared form IS the quotient form, so the
    /// reformulated path is byte-identical to the pre-reform one.
    fn unit_weight(&self) -> bool {
        true
    }

    /// TOPO-E4-FLOATARM: the cleared map `G`'s point value, when the adapter owns
    /// the exact E2(4) control net. The default `None` leaves every pair on the
    /// landed evaluator route, so only the production `PatchCharPair` (and the
    /// required suite's synthetic adapter) ever answers the E4 arm.
    fn e4_residual(&self, _point: Point4) -> Option<[f64; 3]> {
        None
    }
    /// TOPO-E4-FLOATARM: `DG` at a point from the E4 control-net differences
    /// (`[component][variable]`). `None` disables the E4 float proposal.
    fn e4_gradient(&self, _point: Point4) -> Option<[[f64; 4]; 3]> {
        None
    }

    /// TOPO-GATE-BUDGETS (spec E3/E3'): the cleared control-net constants
    /// `L_0, L_1, J-hat`, when the adapter owns the exact E2(4) net. `None`
    /// leaves the gate on the landed fixed budget.
    fn gate_net_constants(&self) -> Option<GateNetConstants> {
        None
    }
    /// TOPO-A12-ROLLE: the residual map `F` as exact coefficient polynomials
    /// ([`Poly4`]), when the adapter owns a polynomial representation. The
    /// default `None` leaves the pair on the landed interval routes; the Rolle
    /// ladder (A12.1/A12.3) is only reachable for a pair that answers this,
    /// because the symbolic composition `g_m = L_tau^m g` needs the
    /// coefficients, not just their enclosures.
    fn polynomial_residual(&self) -> Option<[Poly4; 3]> {
        None
    }

    /// LP-DIEHARD-DUMP-1: the exact two-patch surface export for the die-hard
    /// dump, when the adapter owns the raw control nets. The default `None`
    /// leaves the record's `surface` field `unavailable`; a synthetic test
    /// adapter overrides it. INSTRUMENTATION ONLY: no decision path reads it.
    fn diehard_surface(&self) -> Option<DiehardSurface> {
        None
    }
}

/// The evaluation route of `psi_a` (spec §18.4): the raw interval minors route
/// and the subdivision-expanded hull route. Both are always measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeedRoute {
    /// The raw interval signed-`3 x 3`-minor sum.
    Minors,
    /// The canonical widest-axis subdivision-expanded hull.
    Expanded,
}

/// Why the characteristic seed systems could not produce a complete seed set.
///
/// Every cause is a typed, machine-readable slug; a refusal always carries the
/// census that produced it.
#[derive(Debug, Clone, PartialEq)]
pub enum SeedRefusal {
    /// The contact arc arrives tangentially at a domain face: the face's free
    /// `3 x 3` minor is singular at the root. The payload is the offending face
    /// index (`axis * 2 + side`, `side = 0` low, `1` high).
    BoundaryNontransverse {
        /// The offending face index.
        face: usize,
    },
    /// The dovetail exhausted every direction without certifying a critical
    /// seed and without a localized failure pattern.
    SeedDirectionUnresolved,
    /// `k = 3` distinct non-parallel directions failed on the same box: the
    /// cofactor tangent vanishes (rank floor). The payload is the witness box.
    PairRankFloorFailed {
        /// The witness box where the rank floor was detected.
        witness: Box4,
    },
    /// The carrier cell's seed domain did not terminate in the certified
    /// partition `K = union B_empty + union B_root`.
    SeedIsolationIncomplete,
    /// LP-SEED-LEAF-ACCOUNTING: every leaf of the pair certified an empty
    /// intersection (a certified no-intersection verdict at leaf scale), so the
    /// pair is a no-curve pair rather than an unresolved one. This is a typed
    /// negative outcome, not a failure of the seed machinery.
    NoContactCurve,
    /// LP-RES-POLY-SEED-REFORMULATION: the denominator-cleared inclusion
    /// certifies that some component of `G_poly` excludes zero over the probed
    /// box, so the box is certified zero-free. The payload is the offending
    /// component index. This is counted alongside (never replacing)
    /// [`SeedRefusal::SeedDirectionUnresolved`]: it is the positive certificate
    /// the reformulated inclusion makes reachable at leaf scale.
    NoZeroInCell {
        /// The component of `G_poly` that excludes zero.
        component: usize,
    },
    /// LP-RES-POLY-SEED-REFORMULATION: a patch weight hull over the probed box
    /// is not certified strictly positive, so the denominator-cleared form is
    /// not equivalent to the quotient form there. A typed refusal at the
    /// boundary, never a runtime condition.
    NonpositiveWeight,
    /// LP-H7-RENDER-1 (Part B): the trace-exit boundary route could not resolve
    /// the tangential arrival: the bootstrap certified no root, or the
    /// leaf-scoped trace hit a graze whose straddling reach could not be sealed
    /// at the bisection floor. A typed refusal, never a silent drop.
    TraceExitUnresolved,
    /// The bounded work budget was exhausted before the partition closed.
    BudgetExhausted,
}

impl SeedRefusal {
    /// The stable machine slug of this refusal.
    pub fn code(&self) -> &'static str {
        match self {
            SeedRefusal::BoundaryNontransverse { .. } => "boundary_nontransverse",
            SeedRefusal::SeedDirectionUnresolved => "seed_direction_unresolved",
            SeedRefusal::PairRankFloorFailed { .. } => "pair_rank_floor_failed",
            SeedRefusal::SeedIsolationIncomplete => "seed_isolation_incomplete",
            SeedRefusal::NoContactCurve => "no_contact_curve",
            SeedRefusal::NoZeroInCell { .. } => "no_zero_in_cell",
            SeedRefusal::NonpositiveWeight => "nonpositive_weight",
            SeedRefusal::TraceExitUnresolved => "trace_exit_unresolved",
            SeedRefusal::BudgetExhausted => "budget_exhausted",
        }
    }
}

/// A certified boundary seed on one codimension-1 face.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoundarySeed {
    /// The face index `axis * 2 + side`.
    pub face: usize,
    /// The certified seed point.
    pub point: Point4,
    /// The certified box containing the root.
    pub domain: Box4,
    /// Whether the root also lies on another face (an edge/corner seed admitted
    /// through §5.1.3(2) regularity on every incident face).
    pub edge_corner: bool,
}

/// A certified height-critical interior seed: a regular isolated root of
/// `S_a = (F, psi_a)` for the direction `a`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CriticalSeed {
    /// The certified seed point.
    pub point: Point4,
    /// The certified box containing the root.
    pub domain: Box4,
    /// The dovetail direction `a` whose `psi_a` vanishes at the seed.
    pub direction: [f64; 4],
    /// The `psi_a` evaluation route whose certificate closed.
    pub route: SeedRoute,
}

/// The bounded configuration of the characteristic seed systems.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CharacteristicConfig {
    /// The maximum sub-box subdivision depth within one face.
    pub max_depth: u32,
    /// The maximum sub-boxes visited within one face.
    pub max_nodes: usize,
    /// The widest-axis floor below which a sub-box is not subdivided further.
    pub min_width: f64,
    /// The face free-box extension (so edge/corner roots are strictly interior).
    pub face_margin: f64,
    /// The width below which a singular face box is classified tangential.
    pub tangency_width: f64,
    /// The bounded dyadic subdivision depth of the tightened tangency test
    /// (LP-ADM-2N2R2): the centered-form determinant is re-tested on the
    /// subdivision children before `boundary_nontransverse` is emitted.
    pub tangency_test_depth: u32,
    /// The samples per axis of the canonical critical-start grid.
    pub samples: usize,
    /// The base budget of the first dovetail direction (geometric growth).
    pub direction_base_budget: usize,
    /// The subdivision depth of the expanded `psi_a` route.
    pub expanded_depth: u32,
}

impl Default for CharacteristicConfig {
    fn default() -> Self {
        CharacteristicConfig {
            max_depth: 40,
            max_nodes: 4096,
            min_width: 1.0e-9,
            face_margin: 0.5,
            tangency_width: 0.05,
            tangency_test_depth: 2,
            samples: 8,
            direction_base_budget: 4,
            expanded_depth: 1,
        }
    }
}

/// TOPO-GATE-0-FACE-COMPLETE: one certified root on a codimension-1 boundary
/// face.
///
/// A face can be crossed several times by the contact curve even when the leaf
/// is monotone in a different pair coordinate, so a face solve returns a
/// COMPLETE list of these rather than a single root. Every root is individually
/// Krawczyk-certified (`krawczyk3`); the certified enclosures are disjoint
/// because retired root boxes are leaves of the face's certified subdivision
/// partition and are never subdivided further.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FaceRoot {
    /// The certified seed point.
    pub point: Point4,
    /// The certified box containing the root.
    pub domain: Box4,
}

/// TOPO-GATE-0-FACE-COMPLETE: the typed outcome of one boundary face solve.
///
/// `roots` is the complete certified root list of the face (canonical
/// subdivision order). `nontransverse` is the face's pre-packet first-terminal
/// classification: it is set exactly when the face's solve classified a
/// tangential arrival BEFORE certifying any root, so the pair-level refusal
/// decision is unchanged (a tangency met after a certified root never aborts
/// the remaining faces and never changes a production verdict). A face
/// `Nontransverse` outcome is recorded PER FACE; it is never a loop abort.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FaceOutcome {
    /// The complete certified root list of this face.
    pub roots: Vec<FaceRoot>,
    /// The face's first-terminal tangency classification.
    pub nontransverse: bool,
}

/// The recorded outcome of the eight boundary face solves.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BoundaryOutcome {
    /// The deduplicated certified boundary seeds, in canonical face order.
    pub seeds: Vec<BoundarySeed>,
    /// TOPO-GATE-0-FACE-COMPLETE: the per-face typed outcomes, always eight,
    /// in canonical face order. The packet's per-face nontransverse record: a
    /// face's tangential arrival no longer aborts the remaining faces.
    pub face_outcomes: Vec<FaceOutcome>,
    /// The faces solved (always eight, so the partition is complete).
    pub faces_solved: usize,
    /// The edge/corner seeds admitted through §5.1.3(2).
    pub edge_corner_admitted: usize,
    /// The offending face index when a tangential arrival refused.
    pub nontransverse: Option<usize>,
    /// LP-L2-FLOAT-PROPOSERS: the float `3 x 3` Newton proposals attempted over
    /// the eight faces (the float-proposal arm's work).
    pub face_newton_proposals: usize,
    /// LP-L2-FLOAT-PROPOSERS: the proposals that converged in f64.
    pub face_newton_converged: usize,
    /// LP-L2-FLOAT-PROPOSERS: the converged proposals whose Krawczyk
    /// containment did not close (a wrong proposal costs only this count).
    pub face_newton_containment_failed: usize,
    /// LP-L2-FLOAT-PROPOSERS: the interval B&B nodes visited over the eight
    /// faces (the retained fallback arm's work).
    pub face_interval_nodes: usize,
    /// LP-L2-FLOAT-PROPOSERS: the faces whose fallback B&B hit
    /// [`CharacteristicConfig::max_nodes`] before exhausting.
    pub face_interval_capped: usize,
    /// LP-S1-MEASUREMENT-SHIM: the fallback B&B nodes closed by a
    /// certified-empty / certified-pruned verdict over the eight faces.
    pub face_nodes_pruned_certified: usize,
    /// LP-S1-MEASUREMENT-SHIM: the fallback B&B nodes dropped at the
    /// resolution floor (neither root nor certified-empty) over the eight faces.
    pub face_nodes_dropped_at_floor: usize,
    /// LP-S1-MEASUREMENT-SHIM: the certified boundary roots admitted by the
    /// face solves (the G5 boundary-root count).
    pub boundary_roots_certified: usize,
    /// LP-W3-CONTRACTION: the summed contraction steps over the eight faces.
    pub contraction_steps: usize,
    /// LP-W3-CONTRACTION: the faces whose contraction certified the free box
    /// empty (a certified face exclusion).
    pub contraction_excluded: usize,
    /// LP-W3-CONTRACTION: the faces whose contraction strictly shrank the free
    /// box before the B&B.
    pub contraction_tightened: usize,
    /// LP-W4-RADIUS-SELECT: the derived-radius first hits over the eight faces.
    pub face_radius_selected_hits: usize,
    /// LP-W4-RADIUS-SELECT: the derived-radius attempts that missed over the
    /// eight faces and so spun the landed face ladder unchanged.
    pub face_radius_ladder_spins: usize,
    /// LP-W3-FACE-MEMO: the face solves replayed from the per-pair shared-face
    /// memo (each hit counts once for the consuming leaf).
    pub face_memo_hits: usize,
    /// LP-W3-FACE-MEMO: the face solves computed and stored in the per-pair
    /// shared-face memo.
    pub face_memo_misses: usize,
}

/// The recorded outcome of the interior critical solve and its dovetail.
#[derive(Debug, Clone, PartialEq)]
pub struct CriticalOutcome {
    /// The certified critical seeds.
    pub seeds: Vec<CriticalSeed>,
    /// The dovetail directions tried.
    pub directions_tried: usize,
    /// The candidate boxes evaluated by the expanded route (§18.4 counter).
    pub boxes_expanded: usize,
    /// The candidate boxes evaluated by the minors route (§18.4 counter).
    pub boxes_minors: usize,
    /// The witness box of the §5.7 rank-floor detector, when it fired.
    pub rank_floor_witness: Option<Box4>,
    /// LP-W3-CONTRACTION: the summed `4 x 4` contraction steps over the tried
    /// directions.
    pub contraction_steps: usize,
    /// LP-W3-CONTRACTION: the directions whose contraction certified the leaf
    /// empty (a certified no-critical-point exclusion).
    pub contraction_excluded: usize,
    /// LP-W3-CONTRACTION: the directions whose contraction strictly shrank the
    /// leaf before the dovetail.
    pub contraction_tightened: usize,
    /// LP-W4-RADIUS-SELECT: the derived-radius first hits over the dovetail
    /// directions. Appended after the landed keys (append-only key order).
    pub radius_selected_hits: usize,
    /// LP-W4-RADIUS-SELECT: the derived-radius attempts that missed and so spun
    /// the landed ladder unchanged.
    pub radius_ladder_spins: usize,
}

/// A complete certified seed set for one carrier cell.
#[derive(Debug, Clone, PartialEq)]
pub struct SeedSet {
    /// The boundary seeds.
    pub boundary: Vec<BoundarySeed>,
    /// The interior critical seeds.
    pub critical: Vec<CriticalSeed>,
    /// The census that produced the set.
    pub census: SeedCensus,
}

/// A typed refusal together with the census that produced it.
#[derive(Debug, Clone, PartialEq)]
pub struct SeedFailure {
    /// The typed refusal.
    pub refusal: SeedRefusal,
    /// The census.
    pub census: SeedCensus,
}

/// The seed-stage observability counters (spec §16, §20.4).
#[derive(Debug, Clone, Copy, Eq, Default, Serialize, Deserialize)]
pub struct SeedCensus {
    /// The faces solved.
    pub faces_solved: usize,
    /// The certified boundary seeds (after dedup).
    pub boundary_seeds: usize,
    /// The edge/corner seeds admitted.
    pub edge_corner_admitted: usize,
    /// Whether a boundary non-transversality was recorded.
    pub boundary_nontransverse: usize,
    /// The carrier cells skipped by the loop-free early exit.
    pub cells_loop_free_pruned: usize,
    /// The dovetail directions tried.
    pub directions_tried: usize,
    /// The expanded-route candidate boxes (§18.4).
    pub critical_seed_boxes_expanded: usize,
    /// The minors-route candidate boxes (§18.4).
    pub critical_seed_boxes_minors: usize,
    /// The certified critical seeds.
    pub critical_seeds: usize,
    /// The rank-floor witnesses recorded.
    pub rank_floor_witnesses: usize,
    /// LP-SEED-LEAF-ACCOUNTING: this cell's certified leaf-scale exclusion. Set
    /// to one on the certified-empty [`SeedSet`] that [`leaf_exclusion`] returns
    /// when the inclusion function certifies `0 not-in F(cell)`; zero otherwise.
    /// It is the per-leaf signal the pair accounting promotes to
    /// [`LeafSeedCensus::seed_leaf_excluded_certified`].
    #[serde(default)]
    pub leaf_excluded_certified: usize,
    /// LP-L2-FLOAT-PROPOSERS: the float `3 x 3` Newton proposals attempted over
    /// the face solves (the float arm's work).
    #[serde(default)]
    pub face_newton_proposals: usize,
    /// LP-L2-FLOAT-PROPOSERS: the proposals that converged in f64.
    #[serde(default)]
    pub face_newton_converged: usize,
    /// LP-L2-FLOAT-PROPOSERS: the converged proposals whose Krawczyk
    /// containment did not close.
    #[serde(default)]
    pub face_newton_containment_failed: usize,
    /// LP-L2-FLOAT-PROPOSERS: the interval B&B nodes visited by the face solves
    /// (the fallback arm's work).
    #[serde(default)]
    pub face_interval_nodes: usize,
    /// LP-L2-FLOAT-PROPOSERS: the faces whose fallback B&B hit the node cap.
    #[serde(default)]
    pub face_interval_capped: usize,
    /// LP-WAVE2-SIGMA-MIN: the leaves whose characteristic `3 x 4` Jacobian
    /// enclosure was consulted for the certified `sigma_min` floor. Appended
    /// after the pre-packet keys (append-only key order).
    #[serde(default)]
    pub regularity_consults: usize,
    /// LP-WAVE2-SIGMA-MIN: the leaves whose characteristic `3 x 4` Jacobian
    /// enclosure certified strict transversality (a strictly positive
    /// `sigma_min` floor). This is the counter-derived regularity premise the
    /// Wave III absence theorem consumes; it is recorded, never gated.
    #[serde(default)]
    pub regularity_certified: usize,
    /// LP-S1-MEASUREMENT-SHIM: the face B&B nodes closed by a certified-empty /
    /// certified-pruned verdict. Together with `face_interval_capped` and
    /// `face_nodes_dropped_at_floor` this is the per-cell exhaustiveness input.
    #[serde(default)]
    pub face_nodes_pruned_certified: usize,
    /// LP-S1-MEASUREMENT-SHIM: the face B&B nodes dropped at the resolution
    /// floor (the `max_depth` / `min_width` `continue`), neither a root nor a
    /// certified-empty. The A3(iii) uncountered soundness hole made visible.
    #[serde(default)]
    pub face_nodes_dropped_at_floor: usize,
    /// LP-S1-MEASUREMENT-SHIM: the loop-free-prune (NLT/T2) consultations of
    /// this cell. Counted alongside the pair-level `seed_prune_consults`.
    #[serde(default)]
    pub nlt_consults: usize,
    /// LP-S1-MEASUREMENT-SHIM: the consultations whose current criterion passed
    /// (the loop-free prune certified). No strengthening here (Wave II.2).
    #[serde(default)]
    pub nlt_passed: usize,
    /// LP-S1-MEASUREMENT-SHIM: the certified boundary roots admitted by the
    /// face solves of this cell (the G5 boundary-root count).
    #[serde(default)]
    pub boundary_roots_certified: usize,
    /// LP-W3-A3-ABSENCE: the cells this packet completed as CERTIFIED NO-CURVE
    /// through the applied absence certificate ([`absence_certificate_applies`])
    /// instead of entering the direction dovetail. Appended after the landed
    /// keys (append-only key order); the 4x claim's measurable counter.
    #[serde(default)]
    pub a3_absence_exits: usize,
    /// LP-W3-CONTRACTION: the iterated interval-Newton/Krawczyk contraction
    /// steps applied to the leaf's free boxes (face B&B and direction dovetail)
    /// before their budgets are spent. Appended after the landed keys
    /// (append-only key order).
    #[serde(default)]
    pub contraction_steps: usize,
    /// LP-W3-CONTRACTION: the faces/directions whose contraction certified the
    /// box empty (a certified exclusion).
    #[serde(default)]
    pub contraction_excluded: usize,
    /// LP-W3-CONTRACTION: the faces/directions whose contraction strictly shrank
    /// the box before the B&B/dovetail.
    #[serde(default)]
    pub contraction_tightened: usize,
    /// LP-W4-RADIUS-SELECT: the derived-radius first hits (face ladders and the
    /// interior direction dovetail). Appended after the landed keys
    /// (append-only key order); the selection's success-path counter.
    #[serde(default)]
    pub radius_selected_hits: usize,
    /// LP-W4-RADIUS-SELECT: the derived-radius attempts that missed and so spun
    /// the landed ladder unchanged (never shortened, A2's retraction).
    #[serde(default)]
    pub radius_ladder_spins: usize,
    /// LP-W3-FACE-MEMO: the face solves replayed from the per-pair shared-face
    /// memo. A replayed face counts once per consuming leaf (the leaf
    /// accountancy stays exact) and the underlying solve is never double
    /// counted. Appended after the landed keys (append-only key order).
    #[serde(default)]
    pub face_memo_hits: usize,
    /// LP-W3-FACE-MEMO: the face solves computed and stored in the per-pair
    /// shared-face memo (the misses; `face_memo_hits + face_memo_misses` is the
    /// number of face solves attempted).
    #[serde(default)]
    pub face_memo_misses: usize,
    /// LP-TOPO-1-WIRING: the leaves the SCT B4 gate certified no-curve (`k=0`)
    /// BEFORE the direction dovetail (the theorem's Case B/D/E terminal).
    #[serde(default)]
    pub cone_k0: usize,
    /// LP-TOPO-1-WIRING: the leaves the gate certified single-component
    /// (`k=1`, TRACE-READY). With the tracer unwired the leaf still runs the
    /// landed dovetail (interior critical seeds must be certified — emitting
    /// none on a k=1 leaf risks a fold loss), so this counter co-occurs with
    /// `dovetail_entered`.
    #[serde(default)]
    pub cone_k1: usize,
    /// LP-TOPO-1-WIRING: the leaves the gate routed to SUBDIVIDE (a failed
    /// premise or `k>=2`). At leaf scale the seed stage cannot subdivide, so
    /// these fall through to the dovetail (counted, never silent).
    #[serde(default)]
    pub cone_subdivide: usize,
    /// LP-TOPO-1-WIRING: the leaves the gate left unresolved
    /// (BudgetExhausted). Structurally zero at leaf-scale wiring (depth 0
    /// against a 6-deep budget); carried for the future B&B-depth wiring.
    #[serde(default)]
    pub cone_unresolved: usize,
    /// LP-TOPO-1-WIRING: the leaves that reached the direction dovetail after
    /// the gate. Every leaf is either a cone terminal or counted here — the
    /// accountancy is exhaustive by construction.
    #[serde(default)]
    pub dovetail_entered: usize,
    /// LP-TOPO-3-LEDGER: the b=2 leaves whose arc merged into an ALREADY-
    /// POPULATED component class (an adjacent leaf's arc reached the shared
    /// hyperface first): the accounted win. Additive across the pair's leaves.
    /// Appended after the landed keys (append-only key order).
    #[serde(default)]
    pub ledger_accounted: usize,
    /// LP-TOPO-3-LEDGER: the new union-find vertices (certified face roots)
    /// this leaf created. Additive; the pair total is the vertex count.
    #[serde(default)]
    pub ledger_vertices: usize,
    /// LP-TOPO-3-LEDGER: the union-find arcs (b=2 edges) this leaf added.
    /// Additive; the pair total is the edge count.
    #[serde(default)]
    pub ledger_arcs: usize,
    /// LP-TOPO-3-LEDGER: this leaf touched a class marked tentative by an
    /// unresolved (b>=4) leaf. Additive.
    #[serde(default)]
    pub ledger_tentative: usize,
    /// LP-TOPO-3-LEDGER: this leaf was recorded as unresolved (b>=4, routed to
    /// the seed-local subdivision backstop). Additive.
    #[serde(default)]
    pub ledger_unresolved: usize,
    /// LP-TOPO-5-SUBDIV: the gate consultations the seed-local subdivision
    /// recursion performed for this leaf. Appended after the landed keys
    /// (append-only key order).
    #[serde(default)]
    pub subdiv_gate_calls: usize,
    /// LP-TOPO-5-SUBDIV: the child boxes the recursion gated.
    #[serde(default)]
    pub subdiv_children: usize,
    /// LP-TOPO-5-SUBDIV: the child boxes the recursion split.
    #[serde(default)]
    pub subdiv_subdivisions: usize,
    /// LP-TOPO-5-SUBDIV: the recursion branches stopped by the depth ceiling
    /// (a typed UNFINISHED event).
    #[serde(default)]
    pub subdiv_depth_ceiling: usize,
    /// LP-TOPO-5-SUBDIV: the recursion branches stopped by the child-count
    /// ceiling (a typed UNFINISHED event; the no-ceiling anti-pattern guard).
    #[serde(default)]
    pub subdiv_child_ceiling: usize,
    /// LP-TOPO-5-SUBDIV: the split planes shifted to 3/8 or 5/8 off a
    /// straddling certified root (the FaceKey-stability device).
    #[serde(default)]
    pub subdiv_split_shifts: usize,
    /// LP-TOPO-5-SUBDIV: the child boxes the gate certified trace-ready (k=1).
    #[serde(default)]
    pub subdiv_resolved: usize,
    /// LP-TOPO-5-SUBDIV: the child boxes the gate certified no-curve (k=0).
    #[serde(default)]
    pub subdiv_certified_empty: usize,
    /// LP-TOPO-5-SUBDIV: the child boxes left unresolved (gate exhaustion or a
    /// ceiling); the typed UNFINISHED count feeding the dovetail.
    #[serde(default)]
    pub subdiv_unfinished: usize,
    /// FIRST-1: the per-chain first-order budget consultations performed by the
    /// seed-local recursion. Appended after the landed keys (append-only key
    /// order). The FIRST-1 routing census.
    #[serde(default)]
    pub first_order_consults: usize,
    /// FIRST-1: the leaves whose refinement chain exited `FirstOrderUnresolved`
    /// (μ stopped improving; a budget statement, not a topology verdict). The
    /// leaf falls through to the byte-identical dovetail exactly as `Unfinished`.
    #[serde(default)]
    pub first_order_unresolved: usize,
    /// FIRST-1: the branches stopped by the per-chain node ceiling `N_max`.
    #[serde(default)]
    pub first_order_node_ceiling: usize,
    /// FIRST-1: the branches stopped by the box-width floor `h_min`.
    #[serde(default)]
    pub first_order_width_ceiling: usize,
    /// FIRST-1: the gate boxes counted by the consumed [`tangent_cone::SctCensus`]
    /// (`total()` over the root and every recursion child). The landed `cone_*`
    /// counters keep their per-leaf meaning; this is the consumed census's box
    /// total, so the census is not a third dead counter set.
    #[serde(default)]
    pub sct_boxes: usize,
    /// LP-TOPO-LOCAL-C: the leaves the direction dovetail ACTUALLY receives on a
    /// subdivision-consumed leaf -- the Unfinished (U) nodes of the explicit
    /// partition `L = E ∪ T ∪ U`. Appended after the landed keys (append-only
    /// key order). A fully certified leaf (`E ∪ T = L`) contributes zero.
    #[serde(default)]
    pub dovetail_domain_leaves: usize,
    /// LP-TOPO-LOCAL-C: the leaves WITHHELD from the dovetail as E ∪ T (certified
    /// no-curve plus certified trace-ready). The no-whole-parent-fallback
    /// instrument: the suite asserts the dovetail receives only U.
    #[serde(default)]
    pub dovetail_domain_retired: usize,
    /// TOPO-GATE-1: the recursive certified gate nodes consulted on this leaf
    /// (the gate DFS pop count; N_max accounts face-solver nodes through the
    /// face counters). Appended after the landed keys (append-only key order).
    #[serde(default)]
    pub gate_nodes: usize,
    /// TOPO-GATE-1: the E leaves the gate certified.
    #[serde(default)]
    pub gate_empty_leaves: usize,
    /// TOPO-GATE-1: the T leaves the gate certified trace-ready.
    #[serde(default)]
    pub gate_trace_leaves: usize,
    /// TOPO-GATE-1: the R leaves the gate routed to the dovetail (the done-when
    /// bar is zero on the acceptance hard pairs).
    #[serde(default)]
    pub gate_residual_leaves: usize,
    /// TOPO-GATE-1: the gate face solves performed (cache misses).
    #[serde(default)]
    pub gate_face_solves: usize,
    /// TOPO-GATE-1: the gate face solves replayed from the split-plane cache.
    #[serde(default)]
    pub gate_face_cache_hits: usize,
    /// TOPO-GATE-1: the deepest gate leaf reached.
    #[serde(default)]
    pub gate_max_depth: u32,
    /// TOPO-GATE-1: the smallest gate leaf width, the empirical `h_T`, as the
    /// bit pattern of the `f64` (exact and order-stable; `0` is the empty
    /// sentinel). The acceptance run's `l/h_T` shape evidence.
    #[serde(default)]
    pub gate_smallest_width_bits: u64,
    /// TOPO-S1-DODGE (S1): the dodge candidate planes evaluated. Appended after
    /// the landed keys (append-only key order).
    #[serde(default)]
    pub gate_dodge_candidates: usize,
    /// TOPO-S1-DODGE (S1-C): the dovetail rounds run.
    #[serde(default)]
    pub gate_dodge_rounds: usize,
    /// TOPO-S1-DODGE (S1-C): the typed `dodge_budget` refusals.
    #[serde(default)]
    pub gate_dodge_budget_refusals: usize,
    /// TOPO-S1-DODGE (S1): the accepted candidate index of the last validated
    /// split (`usize::MAX` on a fallback).
    #[serde(default)]
    pub gate_dodge_accepted_index: usize,
    /// TOPO-S1-DODGE (G3): the totality verdict records emitted (one per gate
    /// leaf).
    #[serde(default)]
    pub gate_totality_records: usize,
    /// TOPO-S1-DODGE (G3): the typed `totality_violation` records (the 89/119
    /// class).
    #[serde(default)]
    pub gate_totality_violations: usize,
    /// TOPO-GATE-1 / LP-DIAG-5 (absorbed Part B): the per-leaf phase timers.
    /// The wrapper type's `Debug` and `PartialEq` hide the wall-clock values,
    /// so every landed counter-identity and determinism suite stays green; the
    /// timers are read only by the `phase_timer_diag` trace.
    #[serde(default)]
    pub timers: SeedTimers,
    /// TOPO-E4-FLOATARM: the E4 cleared-net float-Newton proposal attempts on
    /// this leaf (counted only when the pair adapter answered the E4 route).
    /// Appended after the landed keys (append-only key order).
    #[serde(default)]
    pub e4_newton_proposals: usize,
    /// TOPO-E4-FLOATARM: the E4 proposals that converged in f64.
    #[serde(default)]
    pub e4_newton_converged: usize,
    /// TOPO-E4-FLOATARM: the largest tested E4 proposal basin radius (PROBE-2 D5
    /// method) on this leaf, as the exact `f64` bit pattern (`0` is the empty
    /// sentinel). Appended after the landed keys (append-only key order).
    #[serde(default)]
    pub e4_proposal_basin: u64,
    /// TOPO-T3-P2-G1 (T3): the gate leaves certified as FOLD leaves (a single
    /// arc with one strict extremum at the unique `H`-zero). Appended after the
    /// landed keys (append-only key order).
    #[serde(default)]
    pub fold_leaves: usize,
    /// TOPO-T3-P2-G1 (P2-C): the gate leaves whose more-than-two crossings were
    /// paired consecutively under a certified `P2` slice-uniqueness test.
    #[serde(default)]
    pub p2_pairings: usize,
    /// TOPO-T3-P2-G1 (F2): the gate leaves whose every 2-face certified
    /// `0 not-in [G]` (the 2-face exclusion step passed).
    #[serde(default)]
    pub edge_exclusions: usize,
    /// TOPO-T3-P2-G1 (T3-A): the Krawczyk-on-`H` successes with ZERO stored
    /// crossings. A defect record, never a verdict.
    #[serde(default)]
    pub t3a_assertions: usize,
    /// TOPO-T3-P2-G1 (G1/G2): the canonical graph's vertex count (stored
    /// crossings with global root IDs) over the assembled leaves.
    #[serde(default)]
    pub graph_vertices: usize,
    /// TOPO-T3-P2-G1 (G4): the dangling vertices (degree below the gluing
    /// degree) reported when REFUSED leaves are present. Zero under G2.
    #[serde(default)]
    pub graph_dangling: usize,
    /// TOPO-T3-P2-G1 (F2): the R leaves fired by the typed `edge_meets_z`
    /// 2-face failure (routed exactly as a Tangential face).
    #[serde(default)]
    pub gate_residual_edge_meets_z: usize,
    /// TOPO-T3-D: the fold-direction ladder attempts (Krawczyk steps) the gate
    /// performed over its two-crossing fold candidates. Appended after the
    /// landed keys (append-only key order).
    #[serde(default)]
    pub fold_direction_attempts: usize,
    /// TOPO-T3-D: the gate leaves whose fold certificate closed on a coordinate
    /// rung (`e_{k*}` or a coordinate fallback).
    #[serde(default)]
    pub fold_direction_coordinate_certified: usize,
    /// TOPO-T3-D: the gate leaves whose fold certificate closed on the
    /// tangent-turning rung `d = Dτ·τ*`.
    #[serde(default)]
    pub fold_direction_tangent_certified: usize,
    /// TOPO-T3-D: the two-crossing gate leaves whose ladder exhausted every
    /// attempted direction (the genuine B2 class); the direction lists are the
    /// gate census's `fold_direction_records` (the B2 detector).
    #[serde(default)]
    pub fold_direction_exhausted: usize,
    /// TOPO-GATE-BUDGETS: the computed `r*` of the active per-pair adaptive
    /// budget, as the exact `f64` bit pattern (`0` is the landed sentinel).
    /// Appended after the landed keys (append-only key order).
    #[serde(default)]
    pub gate_budget_r_star_bits: u64,
    /// TOPO-GATE-BUDGETS: the computed depth ceiling.
    #[serde(default)]
    pub gate_budget_depth_ceiling: u32,
    /// TOPO-GATE-BUDGETS: the computed node ceiling.
    #[serde(default)]
    pub gate_budget_node_ceiling: usize,
    /// TOPO-GATE-BUDGETS: the smallest width at a cap / Tangential refusal, as
    /// the exact `f64` bit pattern (`0` the empty sentinel).
    #[serde(default)]
    pub gate_budget_min_refusal_width_bits: u64,
    /// TOPO-E4-ENTRY: the E4 float-Newton proposal attempts made on the
    /// gate-bypass entry (the whole-cell `interior_critical_seeds` dovetail,
    /// the 89/119 class). Appended after the landed keys (append-only key
    /// order).
    #[serde(default)]
    pub e4_newton_proposals_bypass: usize,
    /// TOPO-E4-ENTRY: the E4 float-Newton proposal attempts made on the R-leaf
    /// entry (`interior_critical_seeds_over_domain` over the gate's Residual
    /// leaves, the 105/147/108/144 class). Appended after the landed keys
    /// (append-only key order).
    #[serde(default)]
    pub e4_newton_proposals_rleaf: usize,
    /// LP-TANGENT-ROUTE-1: the tangential-arrival leaves whose boundary solve
    /// ended in the nontransverse event and that attempted the fold route.
    /// Appended after the landed keys (append-only key order).
    #[serde(default)]
    pub fold_route_attempts: usize,
    /// LP-TANGENT-ROUTE-1: the attempts whose direction-pinned fold `Sⱼ` was
    /// certified (a nondegenerate fold at a regular point of `C`), so the leaf
    /// decomposition re-entered through the transverse xₖ-split.
    #[serde(default)]
    pub fold_route_certified: usize,
    /// LP-TANGENT-ROUTE-1: the attempts that did NOT re-enter (no certifiable
    /// fold, a singular point of `C`, or the bounded split depth exhausted).
    /// These keep their typed refusal; the route never folds them silently into
    /// the transversal path.
    #[serde(default)]
    pub fold_route_refused: usize,
    /// LP-TANGENT-ROUTE-1: the deepest split reached by the bounded fold
    /// recursion over this leaf's decomposition (the leaf's own attempt is
    /// depth zero, so a first split records one).
    #[serde(default)]
    pub fold_route_split_depth: usize,
    /// LP-TANGENT-ROUTE-2: the fold route's Sⱼ polish proposals attempted (one
    /// per candidate start). Appended after the landed keys (append-only key
    /// order).
    #[serde(default)]
    pub fold_propose_attempts: usize,
    /// LP-TANGENT-ROUTE-2: the fold-route proposals whose Sⱼ polish met its
    /// tolerance (the cleared proposer's convergence count).
    #[serde(default)]
    pub fold_propose_converged: usize,
    /// LP-TANGENT-ROUTE-2: the fold-route attempts whose proposer stagnated
    /// above its tolerance, so the best iterate's ε-inflated box was handed to
    /// `certify_square4` directly (the proposer cannot veto the judge).
    #[serde(default)]
    pub fold_propose_stagnation_fallbacks: usize,
    /// LP-TANGENT-ROUTE-3: the tangential-arrival leaves that entered the
    /// split route (one per `boundary.nontransverse` site). Appended after the
    /// landed keys (append-only key order).
    #[serde(default)]
    pub split_route_attempts: usize,
    /// LP-TANGENT-ROUTE-3: the split-route attempts whose two child leaf-runs
    /// both closed, so the merged certified set was returned.
    #[serde(default)]
    pub split_route_certified: usize,
    /// LP-TANGENT-ROUTE-3: the split-route attempts that did NOT return a merged
    /// set (a child refused, the split was degenerate, or the bounded depth was
    /// exhausted). These fall through to the fold route at the same leaf.
    #[serde(default)]
    pub split_route_refused: usize,
    /// LP-TANGENT-ROUTE-3: the deepest split reached by the bounded split route
    /// over this leaf's decomposition (the leaf's own attempt is depth zero, so
    /// a first split records one).
    #[serde(default)]
    pub split_route_max_depth: usize,
    /// LP-TANGENT-ROUTE-3: the child leaf-runs seeded by the split route (two
    /// per split). The falsifying cost counter: bounded by eight per tangential
    /// leaf at `SPLIT_ROUTE_MAX_DEPTH = 3`.
    #[serde(default)]
    pub split_children_seeded: usize,
    /// LP-H7-RENDER-1 (Part B): the trace-exit bootstrap route's attempts (one
    /// per `boundary.nontransverse` leaf that reaches the last route). Appended
    /// after the landed keys (append-only key order).
    #[serde(default)]
    pub trace_seed_attempts: usize,
    /// LP-H7-RENDER-1 (Part B): the trace-exit bootstraps whose
    /// `certify_direction_root` Krawczyk certified an interior root.
    #[serde(default)]
    pub trace_seed_certified: usize,
    /// LP-H7-RENDER-1 (Part B): the certified exit seeds the leaf-scoped
    /// traces emitted (the boundary seeds that replaced the face solves).
    #[serde(default)]
    pub trace_exit_seeds: usize,
    /// LP-H7-RENDER-1 (Part B): the typed unresolved grazes (an exit whose
    /// straddling reach could not be sealed at the bisection floor, or a
    /// bootstrap that certified but produced no certifiable exit). Never a
    /// silent drop.
    #[serde(default)]
    pub trace_exit_unresolved: usize,
    /// LP-TRACE-EXIT-2: the per-reason histogram of the trace-exit route's
    /// unresolved seal sites. Additive across leaves; mirrored componentwise
    /// into the door census and rendered on the `exit_seal_diag` /
    /// `trace_projection` paths. Appended after the landed keys (append-only
    /// key order).
    #[serde(default)]
    pub exit_seal_reasons: ExitSealHistogram,
}

/// TOPO-GATE-1 / LP-DIAG-5: the per-leaf phase timers (the only wall-clock
/// quantities; never a verdict and never a comparable counter).
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub struct SeedTimers {
    /// The wall time of the leaf's eight face solves, microseconds.
    #[serde(default)]
    pub face_us: u64,
    /// The wall time of the per-leaf direction dovetail, microseconds.
    #[serde(default)]
    pub dovetail_us: u64,
    /// The wall time of the iterated interval-Newton/Krawczyk contraction,
    /// microseconds.
    #[serde(default)]
    pub contraction_us: u64,
    /// The wall time of the interval-Krawczyk B&B arms, microseconds.
    #[serde(default)]
    pub krawczyk_us: u64,
    /// The wall time of the float-Newton proposal arms, microseconds.
    #[serde(default)]
    pub newton_us: u64,
    /// The wall time of the loop-free prune, microseconds.
    #[serde(default)]
    pub prune_us: u64,
    /// The wall time of the pair's hull gate, microseconds (recorded at pair
    /// scope by the census body).
    #[serde(default)]
    pub hull_us: u64,
}

impl PartialEq for SeedTimers {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for SeedTimers {}

impl std::fmt::Debug for SeedTimers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SeedTimers { .. }")
    }
}

/// TOPO-GATE-1 / LP-DIAG-5: `SeedCensus` equality ignores the wall-clock timer
/// fields (they are the only wall-clock quantities, and the landed
/// counter-identity suites compare seed censuses modulo wall clock). Every
/// non-timer field is compared exactly.
impl PartialEq for SeedCensus {
    fn eq(&self, other: &Self) -> bool {
        self.faces_solved == other.faces_solved
            && self.boundary_seeds == other.boundary_seeds
            && self.edge_corner_admitted == other.edge_corner_admitted
            && self.boundary_nontransverse == other.boundary_nontransverse
            && self.cells_loop_free_pruned == other.cells_loop_free_pruned
            && self.directions_tried == other.directions_tried
            && self.critical_seed_boxes_expanded == other.critical_seed_boxes_expanded
            && self.critical_seed_boxes_minors == other.critical_seed_boxes_minors
            && self.critical_seeds == other.critical_seeds
            && self.rank_floor_witnesses == other.rank_floor_witnesses
            && self.leaf_excluded_certified == other.leaf_excluded_certified
            && self.face_newton_proposals == other.face_newton_proposals
            && self.face_newton_converged == other.face_newton_converged
            && self.face_newton_containment_failed == other.face_newton_containment_failed
            && self.face_interval_nodes == other.face_interval_nodes
            && self.face_interval_capped == other.face_interval_capped
            && self.regularity_consults == other.regularity_consults
            && self.regularity_certified == other.regularity_certified
            && self.face_nodes_pruned_certified == other.face_nodes_pruned_certified
            && self.face_nodes_dropped_at_floor == other.face_nodes_dropped_at_floor
            && self.nlt_consults == other.nlt_consults
            && self.nlt_passed == other.nlt_passed
            && self.boundary_roots_certified == other.boundary_roots_certified
            && self.a3_absence_exits == other.a3_absence_exits
            && self.contraction_steps == other.contraction_steps
            && self.contraction_excluded == other.contraction_excluded
            && self.contraction_tightened == other.contraction_tightened
            && self.radius_selected_hits == other.radius_selected_hits
            && self.radius_ladder_spins == other.radius_ladder_spins
            && self.face_memo_hits == other.face_memo_hits
            && self.face_memo_misses == other.face_memo_misses
            && self.cone_k0 == other.cone_k0
            && self.cone_k1 == other.cone_k1
            && self.cone_subdivide == other.cone_subdivide
            && self.cone_unresolved == other.cone_unresolved
            && self.dovetail_entered == other.dovetail_entered
            && self.ledger_accounted == other.ledger_accounted
            && self.ledger_vertices == other.ledger_vertices
            && self.ledger_arcs == other.ledger_arcs
            && self.ledger_tentative == other.ledger_tentative
            && self.ledger_unresolved == other.ledger_unresolved
            && self.subdiv_gate_calls == other.subdiv_gate_calls
            && self.subdiv_children == other.subdiv_children
            && self.subdiv_subdivisions == other.subdiv_subdivisions
            && self.subdiv_depth_ceiling == other.subdiv_depth_ceiling
            && self.subdiv_child_ceiling == other.subdiv_child_ceiling
            && self.subdiv_split_shifts == other.subdiv_split_shifts
            && self.subdiv_resolved == other.subdiv_resolved
            && self.subdiv_certified_empty == other.subdiv_certified_empty
            && self.subdiv_unfinished == other.subdiv_unfinished
            && self.first_order_consults == other.first_order_consults
            && self.first_order_unresolved == other.first_order_unresolved
            && self.first_order_node_ceiling == other.first_order_node_ceiling
            && self.first_order_width_ceiling == other.first_order_width_ceiling
            && self.sct_boxes == other.sct_boxes
            && self.dovetail_domain_leaves == other.dovetail_domain_leaves
            && self.dovetail_domain_retired == other.dovetail_domain_retired
            && self.gate_nodes == other.gate_nodes
            && self.gate_empty_leaves == other.gate_empty_leaves
            && self.gate_trace_leaves == other.gate_trace_leaves
            && self.gate_residual_leaves == other.gate_residual_leaves
            && self.gate_face_solves == other.gate_face_solves
            && self.gate_face_cache_hits == other.gate_face_cache_hits
            && self.gate_max_depth == other.gate_max_depth
            && self.gate_smallest_width_bits == other.gate_smallest_width_bits
            && self.gate_dodge_candidates == other.gate_dodge_candidates
            && self.gate_dodge_rounds == other.gate_dodge_rounds
            && self.gate_dodge_budget_refusals == other.gate_dodge_budget_refusals
            && self.gate_dodge_accepted_index == other.gate_dodge_accepted_index
            && self.gate_totality_records == other.gate_totality_records
            && self.gate_totality_violations == other.gate_totality_violations
            && self.e4_newton_proposals == other.e4_newton_proposals
            && self.e4_newton_converged == other.e4_newton_converged
            && self.e4_proposal_basin == other.e4_proposal_basin
            && self.fold_leaves == other.fold_leaves
            && self.p2_pairings == other.p2_pairings
            && self.edge_exclusions == other.edge_exclusions
            && self.t3a_assertions == other.t3a_assertions
            && self.graph_vertices == other.graph_vertices
            && self.graph_dangling == other.graph_dangling
            && self.gate_residual_edge_meets_z == other.gate_residual_edge_meets_z
            && self.fold_direction_attempts == other.fold_direction_attempts
            && self.fold_direction_coordinate_certified == other.fold_direction_coordinate_certified
            && self.fold_direction_tangent_certified == other.fold_direction_tangent_certified
            && self.fold_direction_exhausted == other.fold_direction_exhausted
            && self.gate_budget_r_star_bits == other.gate_budget_r_star_bits
            && self.gate_budget_depth_ceiling == other.gate_budget_depth_ceiling
            && self.gate_budget_node_ceiling == other.gate_budget_node_ceiling
            && self.gate_budget_min_refusal_width_bits == other.gate_budget_min_refusal_width_bits
            && self.e4_newton_proposals_bypass == other.e4_newton_proposals_bypass
            && self.e4_newton_proposals_rleaf == other.e4_newton_proposals_rleaf
            && self.fold_route_attempts == other.fold_route_attempts
            && self.fold_route_certified == other.fold_route_certified
            && self.fold_route_refused == other.fold_route_refused
            && self.fold_route_split_depth == other.fold_route_split_depth
            && self.fold_propose_attempts == other.fold_propose_attempts
            && self.fold_propose_converged == other.fold_propose_converged
            && self.fold_propose_stagnation_fallbacks == other.fold_propose_stagnation_fallbacks
            && self.split_route_attempts == other.split_route_attempts
            && self.split_route_certified == other.split_route_certified
            && self.split_route_refused == other.split_route_refused
            && self.split_route_max_depth == other.split_route_max_depth
            && self.split_children_seeded == other.split_children_seeded
            && self.trace_seed_attempts == other.trace_seed_attempts
            && self.trace_seed_certified == other.trace_seed_certified
            && self.trace_exit_seeds == other.trace_exit_seeds
            && self.trace_exit_unresolved == other.trace_exit_unresolved
            && self.exit_seal_reasons == other.exit_seal_reasons
    }
}

/// LP-S1-MEASUREMENT-SHIM: the census-level exhaustiveness of the seed stage:
/// every face's B&B exhausted without a cap or a resolution-floor drop AND no
/// boundary non-transversality was recorded.
pub fn seed_census_exhaustive(census: &SeedCensus) -> bool {
    census.face_interval_capped == 0
        && census.face_nodes_dropped_at_floor == 0
        && census.boundary_nontransverse == 0
}

/// LP-S1-MEASUREMENT-SHIM: the absence-theorem predicate (spec section 4,
/// contract 4), implemented as a counter-derived boolean BEFORE anything gates
/// on it. `absence_certificate(census)` is the census-level exhaustive
/// conjunction, no certified boundary root, and a loop-free-prune gate that was
/// actually consulted (`nlt_consults > 0`) and passed every time. The
/// `nlt_consults > 0` conjunct is deliberate: a leaf that never consulted the
/// gate cannot claim its premise.
pub fn absence_certificate(census: &SeedCensus) -> bool {
    seed_census_exhaustive(census)
        && census.boundary_roots_certified == 0
        && census.nlt_consults > 0
        && census.nlt_consults == census.nlt_passed
}

/// LP-W3-A3-ABSENCE: the APPLIED absence predicate. The S1 predicate's
/// semantics are not rederived; the regularity conjunct is the A3(i) premise
/// (LP-WAVE2-SIGMA-MIN's census records), added at application time because the
/// frozen S1 signature predates the regularity wiring. A leaf for which this
/// holds is a certified no-curve leaf: every face's census is exhaustive,
/// nothing was dropped at the resolution floor, the boundary is transverse with
/// zero certified roots, the NLT gate was consulted and passed, and the
/// characteristic Jacobian is regular.
pub fn absence_certificate_applies(census: &SeedCensus, regularity: bool) -> bool {
    absence_certificate(census) && regularity
}

/// The canonical dovetail direction order (spec §5.6.2): `e_1..e_4`, then the
/// signed low-integer combinations in a fixed order.
pub fn dovetail_directions() -> Vec<[f64; 4]> {
    let mut directions: Vec<[f64; 4]> = vec![
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    for i in 0..4 {
        for j in (i + 1)..4 {
            let mut plus = [0.0; 4];
            plus[i] = 1.0;
            plus[j] = 1.0;
            directions.push(plus);
            let mut minus = [0.0; 4];
            minus[i] = 1.0;
            minus[j] = -1.0;
            directions.push(minus);
        }
    }
    for i in 0..4 {
        for j in (i + 1)..4 {
            for k in (j + 1)..4 {
                let mut plus = [0.0; 4];
                plus[i] = 1.0;
                plus[j] = 1.0;
                plus[k] = 1.0;
                directions.push(plus);
                let mut minus = [0.0; 4];
                minus[i] = 1.0;
                minus[j] = 1.0;
                minus[k] = -1.0;
                directions.push(minus);
            }
        }
    }
    directions
}

/// The corrected loop-free early exit (spec §6): whether a direction `d` exists
/// with `det[d, m, m'] != 0` for every pair of patch normals over the cell, so
/// that no critical point can lie in the cell.
///
/// LP-WAVE2-T2-STRENGTHEN: the strong Bernstein coefficient-hull evaluation is
/// consulted first ([`CharacteristicPair::hull_prune`], the landed
/// `sign_definite_hull` / `early_exit` device); when the pair does not expose
/// its normal coefficient nets (the default) the landed interval cross
/// evaluation ([`loop_free_prune_interval`]) is retained as the fallback. The
/// returned direction is the certifying one.
pub fn loop_free_prune<P: CharacteristicPair>(pair: &P, cell: &Box4) -> Option<[f64; 3]> {
    if let Some(direction) = pair.hull_prune(cell) {
        return Some(direction);
    }
    loop_free_prune_interval(pair, cell)
}

/// The landed interval loop-free evaluation (spec §6): whether the
/// outward-rounded normal cross product `m x m'` has a component whose interval
/// excludes zero over the cell. The returned direction is the witnessing
/// coordinate axis; it certifies that no direction can produce a critical point
/// in the cell. Retained as the fallback of [`loop_free_prune`] when the pair
/// cannot supply its normal coefficient nets.
pub fn loop_free_prune_interval<P: CharacteristicPair>(pair: &P, cell: &Box4) -> Option<[f64; 3]> {
    // LP-W4-CERT-ATLAS: the normal-cone cross is a shrinking-monotone unary
    // fact, so a node whose cross already excludes zero certifies the whole
    // subtree and is inherited rather than recomputed below.
    let cross = atlas_query(
        FactKind::NormalCone,
        cell,
        || {
            let normal_p = pair.normal_p(cell[0], cell[1]);
            let normal_q = pair.normal_q(cell[2], cell[3]);
            let cross = iv_cross(normal_p, normal_q);
            vec![cross[0], cross[1], cross[2]]
        },
        |fact| fact.iter().any(|component| !iv_contains_zero(*component)),
    );
    (0..3)
        .find(|&axis| !iv_contains_zero(cross[axis]))
        .map(|axis| {
            let mut direction = [0.0; 3];
            direction[axis] = 1.0;
            direction
        })
}

// ---------------------------------------------------------------------------
// LP-W4-CERT-ATLAS -- the per-pair unary-fact certificate atlas.
// ---------------------------------------------------------------------------

thread_local! {
    /// LP-W4-CERT-ATLAS: the atlas active for the current
    /// [`seed_pair_over_leaves`] call on this thread. `None` outside such a
    /// call, so a bare [`seed_pair`] / [`leaf_exclusion`] is byte-identical to
    /// the pre-packet path (no fact reuse).
    static ACTIVE_PATCH_ATLAS: RefCell<Option<PatchAtlas>> = const { RefCell::new(None) };
}

/// LP-W4-CERT-ATLAS: restores the active atlas when the scoping call leaves
/// (including on unwind).
struct PatchAtlasGuard(Option<PatchAtlas>);

impl Drop for PatchAtlasGuard {
    fn drop(&mut self) {
        let previous = self.0.take();
        ACTIVE_PATCH_ATLAS.with(|slot| {
            *slot.borrow_mut() = previous;
        });
    }
}

/// LP-W4-CERT-ATLAS: installs a fresh per-pair atlas (reuse enabled or disabled
/// for the cache-on/off reference comparison), saving and later restoring any
/// enclosing one so nested scopes stay correct.
fn install_patch_atlas(enabled: bool) -> PatchAtlasGuard {
    let previous =
        ACTIVE_PATCH_ATLAS.with(|slot| slot.borrow_mut().replace(PatchAtlas::new(enabled)));
    PatchAtlasGuard(previous)
}

/// LP-W4-CERT-ATLAS: a unary fact through the active per-pair atlas. With no
/// active atlas (or a disabled one) this is the direct computation.
fn atlas_query(
    kind: FactKind,
    node: &Box4,
    compute: impl FnOnce() -> Vec<Interval>,
    decisive: impl Fn(&[Interval]) -> bool,
) -> Vec<Interval> {
    ACTIVE_PATCH_ATLAS.with(|slot| {
        let mut borrow = slot.borrow_mut();
        match borrow.as_mut() {
            Some(atlas) => atlas.query(kind, node, compute, decisive),
            None => compute(),
        }
    })
}

/// LP-W4-CERT-ATLAS: the counters of the active atlas, if any.
fn patch_atlas_counters() -> AtlasCounters {
    ACTIVE_PATCH_ATLAS.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|atlas| atlas.counters())
            .unwrap_or_default()
    })
}

// ---------------------------------------------------------------------------
// LP-W3-FACE-MEMO -- the per-pair shared-face memo.
// ---------------------------------------------------------------------------

/// LP-W3-FACE-MEMO: the per-pair shared-face memo handle.
///
/// Adjacent broad-phase leaves of one candidate pair share codimension-1
/// hyperfaces: when two leaves meet along a coordinate hyperplane, the same
/// face system is solved once per leaf even though its inputs -- the pair, the
/// fixed axis, the fixed coordinate and the free box -- are bitwise identical.
/// This handle stores each face solve keyed by exactly those inputs so the
/// second consumer replays the first consumer's outcome.
///
/// Purity is what makes the reuse sound: [`solve_face_counted`] is a pure
/// function of `(pair, axis, fixed, free box, config)` -- it reads no mutable
/// state and no per-leaf context -- so two leaves that agree on the key agree
/// on the outcome. The memo is installed by [`seed_pair_over_leaves`] for
/// exactly one candidate pair (different pairs have different jacobians and
/// never share it) and consulted only while that call is on the stack.
///
/// A HIT replays the stored census into the consuming leaf's counters (the
/// leaf accountancy stays exact: every face is counted once per consuming
/// leaf) and is recorded as `face_memo_hits`; a MISS solves, stores and is
/// recorded as `face_memo_misses`.
#[derive(Debug, Default, Clone)]
pub struct FaceMemo {
    entries: Vec<FaceMemoEntry>,
}

/// LP-W3-FACE-MEMO: one memoized face solve. TOPO-GATE-0-FACE-COMPLETE: the
/// complete per-face outcome (all certified roots) is what is stored and
/// replayed, so a memo hit is byte-identical to a fresh complete solve.
#[derive(Debug, Clone)]
struct FaceMemoEntry {
    key: FaceKey,
    outcome: FaceOutcome,
    census: FaceSolveCensus,
}

/// LP-W3-FACE-MEMO: the exact key of one codimension-1 face solve: the fixed
/// axis, the bitwise fixed coordinate and the bitwise free box. The free box is
/// what distinguishes the face systems of two leaves; two adjacent leaves that
/// meet along `axis = fixed` share it exactly.
#[derive(Debug, Clone, Copy)]
struct FaceKey {
    axis: usize,
    fixed: f64,
    free: [Interval; 3],
}

impl FaceKey {
    /// The key of the face of `cell` with `axis` fixed at `fixed`.
    fn of(axis: usize, cell: &Box4, fixed: f64) -> FaceKey {
        let free = free_axes3(axis);
        FaceKey {
            axis,
            fixed,
            free: [cell[free[0]], cell[free[1]], cell[free[2]]],
        }
    }

    /// Bitwise equality (the memo key contract: identical inputs, identical
    /// solve).
    fn matches(&self, other: &FaceKey) -> bool {
        self.axis == other.axis
            && self.fixed.to_bits() == other.fixed.to_bits()
            && (0..3).all(|slot| {
                self.free[slot][0].to_bits() == other.free[slot][0].to_bits()
                    && self.free[slot][1].to_bits() == other.free[slot][1].to_bits()
            })
    }
}

impl FaceMemo {
    /// The stored `(outcome, census)` of `key`, if this pair already solved it.
    fn lookup(&self, key: &FaceKey) -> Option<(FaceOutcome, FaceSolveCensus)> {
        self.entries
            .iter()
            .find(|entry| entry.key.matches(key))
            .map(|entry| (entry.outcome.clone(), entry.census))
    }

    /// Stores one solved face.
    fn store(&mut self, key: FaceKey, outcome: FaceOutcome, census: FaceSolveCensus) {
        self.entries.push(FaceMemoEntry {
            key,
            outcome,
            census,
        });
    }
}

thread_local! {
    /// LP-W3-FACE-MEMO: the shared-face memo active for the current
    /// [`seed_pair_over_leaves`] call on this thread. `None` outside such a
    /// call, so a bare [`seed_pair`] / [`boundary_seeds`] is byte-identical to
    /// the pre-packet path (zero memo counters).
    static ACTIVE_FACE_MEMO: RefCell<Option<FaceMemo>> = const { RefCell::new(None) };
}

/// LP-W3-FACE-MEMO: restores the active memo when the scoping call leaves
/// (including on unwind).
struct FaceMemoGuard(Option<FaceMemo>);

impl Drop for FaceMemoGuard {
    fn drop(&mut self) {
        let previous = self.0.take();
        ACTIVE_FACE_MEMO.with(|slot| {
            *slot.borrow_mut() = previous;
        });
    }
}

/// LP-W3-FACE-MEMO: installs a fresh per-pair memo, saving (and later
/// restoring) any enclosing one so nested scopes stay correct.
fn install_face_memo() -> FaceMemoGuard {
    let previous = ACTIVE_FACE_MEMO.with(|slot| slot.borrow_mut().replace(FaceMemo::default()));
    FaceMemoGuard(previous)
}

/// LP-W3-FACE-MEMO: [`solve_face_counted_roots`] through the active per-pair
/// memo. Returns the complete per-face outcome, whether it was a memo HIT, and
/// whether a memo was active at all.
fn solve_face_active<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    axis: usize,
    fixed: f64,
    config: CharacteristicConfig,
) -> (FaceOutcome, FaceSolveCensus, bool, bool) {
    let key = FaceKey::of(axis, cell, fixed);
    ACTIVE_FACE_MEMO.with(|slot| {
        let mut borrow = slot.borrow_mut();
        match borrow.as_mut() {
            Some(memo) => {
                if let Some((outcome, census)) = memo.lookup(&key) {
                    (outcome, census, true, true)
                } else {
                    let (outcome, census) =
                        solve_face_counted_roots(pair, cell, axis, fixed, config);
                    memo.store(key, outcome.clone(), census);
                    (outcome, census, false, true)
                }
            }
            None => {
                let (outcome, census) = solve_face_counted_roots(pair, cell, axis, fixed, config);
                (outcome, census, false, false)
            }
        }
    })
}

/// Solves the eight codimension-1 boundary faces and returns the certified,
/// deduplicated boundary seeds together with the tangential refusal, if any.
///
/// The face free box is extended by [`CharacteristicConfig::face_margin`] so an
/// edge/corner root is strictly interior; the certified seed is then filtered
/// back into the domain. An edge/corner seed is admitted only when every
/// incident face's free `3 x 3` minor is regular (spec §5.1.3(2)).
pub fn boundary_seeds<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    config: CharacteristicConfig,
) -> BoundaryOutcome {
    boundary_seeds_inner(pair, cell, config)
}

/// LP-W3-FACE-MEMO: [`boundary_seeds`] consulting the active per-pair memo. A
/// HIT replays the stored `(FaceSolve, FaceSolveCensus)` and is counted
/// `face_memo_hits`, a MISS solves, stores and is counted `face_memo_misses`.
fn boundary_seeds_inner<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    config: CharacteristicConfig,
) -> BoundaryOutcome {
    let mut raw: Vec<BoundarySeed> = Vec::new();
    let mut face_outcomes: Vec<FaceOutcome> = Vec::new();
    let mut faces_solved = 0usize;
    let mut nontransverse: Option<usize> = None;
    let mut face_newton_proposals = 0usize;
    let mut face_newton_converged = 0usize;
    let mut face_newton_containment_failed = 0usize;
    let mut face_interval_nodes = 0usize;
    let mut face_interval_capped = 0usize;
    let mut face_nodes_pruned_certified = 0usize;
    let mut face_nodes_dropped_at_floor = 0usize;
    let mut boundary_roots_certified = 0usize;
    let mut contraction_steps = 0usize;
    let mut contraction_excluded = 0usize;
    let mut contraction_tightened = 0usize;
    let mut face_radius_selected_hits = 0usize;
    let mut face_radius_ladder_spins = 0usize;
    let mut face_memo_hits = 0usize;
    let mut face_memo_misses = 0usize;
    for face in 0..8usize {
        let axis = face / 2;
        let side = face % 2;
        let fixed = if side == 0 {
            cell[axis][0]
        } else {
            cell[axis][1]
        };
        faces_solved += 1;
        let (outcome, face_census, memo_hit, memo_active) =
            solve_face_active(pair, cell, axis, fixed, config);
        FACE_NEWTON_MICROS.with(|c| c.set(c.get().saturating_add(face_census.newton_us)));
        FACE_INTERVAL_MICROS.with(|c| c.set(c.get().saturating_add(face_census.interval_us)));
        if memo_active {
            if memo_hit {
                face_memo_hits += 1;
            } else {
                face_memo_misses += 1;
            }
        }
        face_newton_proposals += face_census.newton_proposals;
        face_newton_converged += face_census.newton_converged;
        face_newton_containment_failed += face_census.newton_containment_failed;
        face_interval_nodes += face_census.interval_nodes;
        face_interval_capped += face_census.interval_capped;
        face_nodes_pruned_certified += face_census.nodes_pruned_certified;
        face_nodes_dropped_at_floor += face_census.nodes_dropped_at_floor;
        contraction_steps += face_census.contraction_steps;
        contraction_excluded += face_census.contraction_excluded;
        contraction_tightened += face_census.contraction_tightened;
        face_radius_selected_hits += face_census.radius_selected_hits;
        face_radius_ladder_spins += face_census.radius_ladder_spins;
        // TOPO-GATE-0-FACE-COMPLETE: EVERY face is attempted. A per-face
        // tangential arrival is recorded in canonical face order and never
        // aborts the remaining faces; the first offending face is the
        // pair-level summary the seed stage refuses on (unchanged verdict).
        if outcome.nontransverse && nontransverse.is_none() {
            nontransverse = Some(face);
        }
        // The complete certified root list of this face: every root becomes a
        // deduplicated boundary seed (the pre-packet code admitted at most one
        // per face).
        for root in &outcome.roots {
            boundary_roots_certified += 1;
            raw.push(BoundarySeed {
                face,
                point: root.point,
                domain: root.domain,
                edge_corner: false,
            });
        }
        face_outcomes.push(outcome);
    }

    // Deduplicate by enclosure intersection and admit the edge/corner seeds.
    let mut seeds: Vec<BoundarySeed> = Vec::new();
    let mut edge_corner_admitted = 0usize;
    for mut seed in raw {
        let mut duplicate = false;
        for existing in &mut seeds {
            if enclosures_intersect(&existing.domain, &seed.domain) {
                if seed.edge_corner {
                    existing.edge_corner = true;
                }
                duplicate = true;
                break;
            }
        }
        if duplicate {
            continue;
        }
        let mut edge = false;
        let mut offending = None;
        for other in 0..4usize {
            if other == seed.face / 2 {
                continue;
            }
            let Some((side, fixed)) = face_of_interval(cell, other, &seed.domain) else {
                continue;
            };
            edge = true;
            if !incident_face_regular(pair, other, fixed, &seed.domain) {
                offending = Some(other * 2 + side);
                break;
            }
        }
        if let Some(face) = offending {
            // TOPO-GATE-0-FACE-COMPLETE: record the first offending face but
            // keep deduplicating the complete list (the pre-packet code stopped
            // here; the pair-level verdict is unchanged because the seed stage
            // refuses on any recorded nontransverse face).
            if nontransverse.is_none() {
                nontransverse = Some(face);
            }
        }
        seed.edge_corner = edge;
        if edge {
            edge_corner_admitted += 1;
        }
        seeds.push(seed);
    }

    BoundaryOutcome {
        seeds,
        face_outcomes,
        faces_solved,
        edge_corner_admitted,
        nontransverse,
        face_newton_proposals,
        face_newton_converged,
        face_newton_containment_failed,
        face_interval_nodes,
        face_interval_capped,
        face_nodes_pruned_certified,
        face_nodes_dropped_at_floor,
        boundary_roots_certified,
        contraction_steps,
        contraction_excluded,
        contraction_tightened,
        face_radius_selected_hits,
        face_radius_ladder_spins,
        face_memo_hits,
        face_memo_misses,
    }
}

/// The interior critical solve: the deterministic direction dovetail over the
/// square `4 x 4` systems `S_a = (F, psi_a)`, with the §5.7 rank-floor detector.
pub fn interior_critical_seeds<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    config: CharacteristicConfig,
) -> CriticalOutcome {
    SEED_PROBE_ENTRIES_WHOLE_CELL.fetch_add(1, Ordering::Relaxed);
    interior_critical_seeds_inner(pair, cell, config, true, E4Entry::Bypass)
}

/// LP-W4-RADIUS-SELECT: the selection-free interior reference (the landed
/// direction dovetail without the derived-radius candidate). Test-only; the
/// required suite compares the certified set with and without selection.
#[cfg(test)]
#[doc(hidden)]
pub fn interior_critical_seeds_unselected<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    config: CharacteristicConfig,
) -> CriticalOutcome {
    interior_critical_seeds_inner(pair, cell, config, false, E4Entry::Bypass)
}

fn interior_critical_seeds_inner<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    config: CharacteristicConfig,
    select: bool,
    entry: E4Entry,
) -> CriticalOutcome {
    let directions = dovetail_directions();
    let mut seeds: Vec<CriticalSeed> = Vec::new();
    let mut directions_tried = 0usize;
    let mut boxes_expanded = 0usize;
    let mut boxes_minors = 0usize;
    let mut radius_selected_hits = 0usize;
    let mut radius_ladder_spins = 0usize;
    let mut rank_floor_witness: Option<Box4> = None;
    let mut rank_deficient = 0usize;
    let mut contraction_steps = 0usize;
    let mut contraction_excluded = 0usize;
    let mut contraction_tightened = 0usize;
    let cell_rank_deficient = tau_is_zero(&tau_star_interval(&pair.jacobian(cell)));
    let grid = start_grid(pair, cell, config.samples);

    // TOPO-E4-ENTRY: tag the shared proposal site for the duration of this
    // entry's direction loop, so every E4 proposal lands in the entry's bucket.
    let previous_entry = E4_ENTRY.with(|slot| slot.replace(entry));
    for (index, direction) in directions.iter().enumerate() {
        if rank_floor_witness.is_some() {
            break;
        }
        directions_tried += 1;
        if cell_rank_deficient {
            rank_deficient += 1;
            if rank_deficient >= 3 {
                rank_floor_witness = Some(*cell);
            }
            continue;
        }
        let budget = (config.direction_base_budget << index.min(6)).max(1);
        // LP-W3-CONTRACTION: the iterated `4 x 4` interval-Newton/Krawczyk
        // contraction of the leaf's free box under `S_a` runs BEFORE the
        // direction spends its budget. An empty contraction is a certified
        // no-critical-point exclusion for the direction; a tightened box feeds
        // the existing direction certification.
        let contraction = contract_square4(pair, *direction, cell, config);
        contraction_steps += contraction.steps;
        if contraction.excluded {
            contraction_excluded += 1;
            continue;
        }
        if contraction.tightened {
            contraction_tightened += 1;
        }
        // The Krawczyk containment is not monotone in box width, so only a box on
        // which the containment actually closed is handed to the direction
        // certification; otherwise the pre-packet cell is retained.
        let search_cell = if contraction.certified {
            &contraction.domain
        } else {
            cell
        };
        let solve =
            solve_direction_inner(pair, search_cell, *direction, budget, config, &grid, select);
        boxes_expanded += solve.used_expanded;
        boxes_minors += solve.used_minors;
        radius_selected_hits += solve.radius_selected_hits;
        radius_ladder_spins += solve.radius_ladder_spins;
        if let Some(seed) = solve.seed {
            // A localized success ends the dovetail (the remaining directions
            // are only reached on exhaustion).
            seeds.push(seed);
            break;
        }
    }
    E4_ENTRY.with(|slot| slot.set(previous_entry));

    CriticalOutcome {
        seeds,
        directions_tried,
        boxes_expanded,
        boxes_minors,
        rank_floor_witness,
        contraction_steps,
        contraction_excluded,
        contraction_tightened,
        radius_selected_hits,
        radius_ladder_spins,
    }
}

/// LP-TOPO-LOCAL-C: the Dovetail(U) domain solve. The landed direction dovetail
/// is run on each Unfinished node of the domain in ≺ order (depth-major) and the
/// first certified seed commits, exactly as the single-cell dovetail's early
/// exit does. The dovetail is a pure map of `(pair, box, config)`, so the merged
/// outcome is deterministic and schedule-independent. E and T are never
/// re-searched: they are not in the domain.
pub fn interior_critical_seeds_over_domain<P: CharacteristicPair>(
    pair: &P,
    domain: &DovetailDomain,
    config: CharacteristicConfig,
) -> CriticalOutcome {
    SEED_PROBE_ENTRIES_OVER_DOMAIN.fetch_add(1, Ordering::Relaxed);
    let mut merged = CriticalOutcome {
        seeds: Vec::new(),
        directions_tried: 0,
        boxes_expanded: 0,
        boxes_minors: 0,
        rank_floor_witness: None,
        contraction_steps: 0,
        contraction_excluded: 0,
        contraction_tightened: 0,
        radius_selected_hits: 0,
        radius_ladder_spins: 0,
    };
    for (_node, box_) in &domain.leaves {
        // TOPO-E4-ENTRY: the R-leaf entry runs the SAME shared per-direction
        // dovetail and proposal site as the whole-cell path, tagged `RLeaf` so
        // the E4 proposals are counted separately. Direction order stays the
        // canonical C1 order.
        let outcome = interior_critical_seeds_inner(pair, box_, config, true, E4Entry::RLeaf);
        merged.directions_tried += outcome.directions_tried;
        merged.boxes_expanded += outcome.boxes_expanded;
        merged.boxes_minors += outcome.boxes_minors;
        merged.contraction_steps += outcome.contraction_steps;
        merged.contraction_excluded += outcome.contraction_excluded;
        merged.contraction_tightened += outcome.contraction_tightened;
        merged.radius_selected_hits += outcome.radius_selected_hits;
        merged.radius_ladder_spins += outcome.radius_ladder_spins;
        if merged.rank_floor_witness.is_none() {
            merged.rank_floor_witness = outcome.rank_floor_witness;
        }
        if !outcome.seeds.is_empty() {
            merged.seeds = outcome.seeds;
            break;
        }
        if merged.rank_floor_witness.is_some() {
            break;
        }
    }
    merged
}

/// The §18.4 measurement harness: runs EVERY dovetail direction to exhaustion
/// (no early-success stop) and returns the summed candidate-box counts of the
/// two `psi_a` routes, `(minors, expanded)`. Measurement only; the seed stage
/// never consumes it.
pub fn measure_psi_route_boxes<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    config: CharacteristicConfig,
) -> (usize, usize) {
    let mut minors = 0usize;
    let mut expanded = 0usize;
    let grid = start_grid(pair, cell, config.samples);
    for (index, direction) in dovetail_directions().iter().enumerate() {
        let budget = (config.direction_base_budget << index.min(6)).max(1);
        let solve = solve_direction_inner(pair, cell, *direction, budget, config, &grid, true);
        expanded += solve.used_expanded;
        minors += solve.used_minors;
    }
    (minors, expanded)
}

/// The denominator-cleared view of a contact pair (LP-RES-POLY-SEED-REFORMULATION):
/// every interval evaluation is the polynomial form `G_poly = w2 P1 - w1 P2`
/// rather than the quotient `P1/w1 - P2/w2`. The two systems share their zero
/// set wherever the weights are positive; the cleared Jacobian is
/// `J_poly = mu J + G grad(mu)` with `mu = w1 w2`, so the midpoint-preconditioned
/// Krawczyk operator is identical at the zeros (the `G` term vanishes there).
/// This is the preconditioned localization predicate: the tested system is
/// scaled to a near-identity form without changing its roots.
struct ClearedPair<'a, P: CharacteristicPair>(&'a P);

impl<P: CharacteristicPair> CharacteristicPair for ClearedPair<'_, P> {
    fn residual(&self, point: Point4) -> [f64; 3] {
        self.0.cleared_residual(point)
    }
    fn residual_interval(&self, box_: &Box4) -> [Interval; 3] {
        self.0.cleared_residual_interval(box_)
    }
    fn jacobian(&self, box_: &Box4) -> [[Interval; 4]; 3] {
        self.0.cleared_jacobian(box_)
    }
    fn hessian(&self, box_: &Box4) -> [[[Interval; 4]; 4]; 3] {
        self.0.cleared_hessian(box_)
    }
    fn normal_p(&self, u: Interval, v: Interval) -> [Interval; 3] {
        self.0.normal_p(u, v)
    }
    fn normal_q(&self, s: Interval, t: Interval) -> [Interval; 3] {
        self.0.normal_q(s, t)
    }
    fn unit_weight(&self) -> bool {
        false
    }
    fn e4_residual(&self, point: Point4) -> Option<[f64; 3]> {
        self.0.e4_residual(point)
    }
    fn e4_gradient(&self, point: Point4) -> Option<[[f64; 4]; 3]> {
        self.0.e4_gradient(point)
    }
}

/// Whether the interval is certified strictly positive everywhere.
fn weight_certified_positive(interval: Interval) -> bool {
    interval[0] > 0.0
}

/// The first component of `residual` that excludes zero, if any: the
/// denominator-cleared inclusion certificate `0 not-in G_poly(box)`.
fn zero_free_component(residual: &[Interval; 3]) -> Option<usize> {
    (0..3).find(|&component| !iv_contains_zero(residual[component]))
}

/// The full per-carrier-cell seed stage (LP-RES-POLY-SEED-REFORMULATION).
///
/// A unit-weight pair runs the unchanged pre-packet path (`seed_pair_inner`)
/// because at `w = 1` the cleared polynomial form IS the quotient form. A
/// rational pair first certifies its two weight hulls strictly positive, then
/// runs the leaf-scale exclusion predicate on the cleared inclusion, and only
/// then descends into the reformed (preconditioned) seed attempt. The cleared
/// inclusion excludes zero over a zero-free cell, so such a cell refuses
/// [`SeedRefusal::NoZeroInCell`] in microseconds instead of paying the full
/// dovetail budget.
// H-3 same-line opt-out: the typed refusal deliberately carries the full
// seed census (the packet's §16/§20.4 observability contract), so a refused
// cell still reports its face/critical classes; boxing it would move the
// public shape for a size lint.
#[allow(clippy::result_large_err)]
pub fn seed_pair<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    config: CharacteristicConfig,
) -> Result<SeedSet, SeedFailure> {
    if pair.unit_weight() {
        return seed_pair_inner(pair, cell, config);
    }
    // LP-W4-CERT-ATLAS: the two weight ranges are unary patch facts. A leaf
    // whose weight ranges are already certified strictly positive certifies
    // every sub-box, so the fact is inherited rather than recomputed.
    let weights = atlas_query(
        FactKind::WeightRange,
        cell,
        || {
            let (w1, w2) = pair.weights_interval(cell);
            vec![w1, w2]
        },
        |fact| weight_certified_positive(fact[0]) && weight_certified_positive(fact[1]),
    );
    if !weight_certified_positive(weights[0]) || !weight_certified_positive(weights[1]) {
        return Err(SeedFailure {
            refusal: SeedRefusal::NonpositiveWeight,
            census: SeedCensus::default(),
        });
    }
    if let Some(component) = zero_free_component(&pair.cleared_residual_interval(cell)) {
        return Err(SeedFailure {
            refusal: SeedRefusal::NoZeroInCell { component },
            census: SeedCensus::default(),
        });
    }
    seed_pair_cleared(pair, cell, config)
}

/// LP-RES-POLY-SEED-REFORMULATION: the denominator-cleared seed attempt. It
/// always evaluates the polynomial form, even at unit weight (where it
/// coincides exactly with the quotient form, which is the F1-boundary
/// control). The returned seed set is the certified union of the boundary and
/// critical seeds of `G_poly`, whose zero set is the contact curve.
#[allow(clippy::result_large_err)]
pub fn seed_pair_cleared<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    config: CharacteristicConfig,
) -> Result<SeedSet, SeedFailure> {
    seed_pair_inner(&ClearedPair(pair), cell, config)
}

// ---------------------------------------------------------------------------
// LP-TANGENT-ROUTE-1 -- the tangential-arrival fold route.
//
// A leaf whose boundary solve ends in the tangential event (some face's free
// `3 x 3` minor is singular at the root) is, generically, a leaf the contact
// curve touches at a fold of `xⱼ|_C` (τ*ⱼ = 0 with τ* ≠ 0) or at a singular
// point of `C` (τ* = 0). This route certifies the fold through the landed
// direction-pinned square system `Sⱼ = (F, τ*ⱼ)` (`a = eⱼ` in
// [`solve_direction_inner`]) and SPLITS the leaf along a transverse axis
// `k = argmax|τ*ₖ|` at the fold's certified `xₖ`-enclosure, so on each piece
// `xⱼ|_C` is monotone and the two close crossings of `xⱼ = c` certify
// separately. The split is bounded-depth; anything else keeps its typed
// refusal (never a silent fold into the transversal path).
// ---------------------------------------------------------------------------

/// LP-TANGENT-ROUTE-1: the bounded recursion depth of the fold route. The leaf
/// attempt is depth zero; each split recurses one deeper, and exhaustion keeps
/// the leaf's typed `BoundaryNontransverse` refusal.
const FOLD_SPLIT_MAX_DEPTH: u32 = 3;

/// LP-TANGENT-ROUTE-1: the per-direction budget of the fold certification. The
/// fold is a single pinned root, so the landed dovetail's first-direction
/// budget is ample.
const FOLD_ROUTE_BUDGET: usize = 8;

/// LP-TANGENT-ROUTE-3: the bounded recursion depth of the split route. The leaf
/// attempt is depth zero; each dyadic split recurses one deeper, and exhaustion
/// stops splitting (the fold route then runs at the exhausted minimal child).
const SPLIT_ROUTE_MAX_DEPTH: u32 = 3;

thread_local! {
    /// LP-TANGENT-ROUTE-1: the current fold-split recursion depth on this
    /// thread. Zero outside a fold route, so a bare `seed_pair` is unchanged.
    static FOLD_DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// LP-TANGENT-ROUTE-3: the current split-route recursion depth on this
    /// thread. Zero outside a split route, so a bare `seed_pair` is unchanged.
    static SPLIT_DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// LP-TANGENT-ROUTE-1: the fold-route attempt at a tangential-arrival leaf.
///
/// Returns `Some(result)` when the route decided the leaf (the fold certified
/// and both transverse pieces closed, or the bounded depth exhausted with the
/// fold certified), and `None` when the leaf must keep its landed typed
/// `BoundaryNontransverse` refusal (no certifiable fold, a singular point of
/// `C`, or a degenerate split). A fold certificate is a Krawczyk containment of
/// `Sⱼ`; a float proposal never certifies.
#[allow(clippy::result_large_err)]
fn fold_route_attempt<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    face: usize,
    config: CharacteristicConfig,
    census: &mut SeedCensus,
) -> Option<Result<SeedSet, SeedFailure>> {
    let depth = FOLD_DEPTH.with(std::cell::Cell::get);
    census.fold_route_attempts += 1;
    if depth >= FOLD_SPLIT_MAX_DEPTH {
        census.fold_route_refused += 1;
        return None;
    }
    let axis = face / 2;
    let mut direction = [0.0_f64; 4];
    direction[axis] = 1.0;
    let Some(fold) = certify_fold(pair, cell, direction, config, census) else {
        // No certified root of the pinned square system: a degenerate fold, a
        // singular point of `C` (both make Sⱼ singular), or a width-limited
        // enclosure. Keep the typed refusal.
        census.fold_route_refused += 1;
        return None;
    };
    // k = argmax |τ*ₖ| at the certified fold: the best-conditioned transverse
    // axis. Never `axis` itself (τ*_axis = 0 at the fold).
    let tau = tau_star_point(&point_jacobian(pair, fold.point));
    let mut transverse = 0usize;
    for index in 1..4 {
        if tau[index].abs() > tau[transverse].abs() {
            transverse = index;
        }
    }
    if transverse == axis {
        census.fold_route_refused += 1;
        return None;
    }
    // Split at the fold's certified xₖ-enclosure: the two outer pieces are the
    // two monotone arcs, and the thin certified band between them is RETIRED
    // (its sole critical point is the certified fold, carried into the merged
    // critical set below). Retiring the band is what places each child strictly
    // on one side of the fold, so the face's centered minor excludes zero there
    // and the close crossing certifies.
    let band_lo = fold.domain[transverse][0];
    let band_hi = fold.domain[transverse][1];
    if !(cell[transverse][0] < band_lo && band_lo < band_hi && band_hi < cell[transverse][1]) {
        census.fold_route_refused += 1;
        return None;
    }
    let mut low = *cell;
    let mut high = *cell;
    low[transverse][1] = band_lo;
    high[transverse][0] = band_hi;
    census.fold_route_certified += 1;
    census.fold_route_split_depth = census.fold_route_split_depth.max((depth + 1) as usize);
    // The child pieces run with the face free-box extension removed: the split
    // is a hard boundary, so the child's face box cannot reach back across the
    // fold and re-admit the neighbouring branch (the xₖ-split is what makes the
    // fold a transverse crossing of the new face). Shrinking the extension can
    // only lose an edge/corner root the refusing leaf never certified; the
    // returned seeds stay individually certified.
    let child_config = CharacteristicConfig {
        face_margin: 0.0,
        ..config
    };
    // The children are seeded through the landed leaf path again (a child that
    // still shows a tangential face recurses the same route, depth-capped).
    // LP-TANGENT-ROUTE-3: the fold route is the last resort, so the split route
    // is disabled for the duration of the fold recursion (the fold's own split
    // is the transverse band split, not the dyadic free-axis split).
    let previous_split = SPLIT_DEPTH.with(std::cell::Cell::get);
    SPLIT_DEPTH.with(|slot| slot.set(SPLIT_ROUTE_MAX_DEPTH));
    let low_result = FOLD_DEPTH.with(|slot| {
        slot.set(depth + 1);
        let result = seed_pair_inner_impl(pair, &low, child_config);
        slot.set(depth);
        result
    });
    let high_result = FOLD_DEPTH.with(|slot| {
        slot.set(depth + 1);
        let result = seed_pair_inner_impl(pair, &high, child_config);
        slot.set(depth);
        result
    });
    SPLIT_DEPTH.with(|slot| slot.set(previous_split));
    match (low_result, high_result) {
        (Ok(mut low_set), Ok(mut high_set)) => {
            let mut boundary = Vec::new();
            boundary.append(&mut low_set.boundary);
            boundary.append(&mut high_set.boundary);
            let mut critical = vec![fold];
            critical.append(&mut low_set.critical);
            critical.append(&mut high_set.critical);
            accumulate_seed_census(census, &low_set.census);
            accumulate_seed_census(census, &high_set.census);
            census.boundary_seeds = boundary.len();
            census.critical_seeds = critical.len();
            Some(Ok(SeedSet {
                boundary,
                critical,
                census: *census,
            }))
        }
        _ => {
            census.fold_route_refused += 1;
            None
        }
    }
}

/// LP-TANGENT-ROUTE-3: the dyadic split route at a tangential-arrival leaf.
///
/// The census's deciding defect: the failing faces hold TWO CLOSE CROSSINGS of
/// `xⱼ = c` (near-tangency at the leaf box scale), not folds; the two roots are
/// not separated at the coarse box scale, so the face Krawczyk refuses and the
/// fold route is futile (it has no root of `Sⱼ`). The cure is the standard
/// subdivision move: split the leaf into two dyadic halves along a FREE axis of
/// the tangential face (never `xⱼ`), re-seed both children through the UNCHANGED
/// leaf path (the full boundary / prune / gate / interior stage), and return the
/// merged certified set when both children closed.
///
/// The split axis among the three axes `≠ j` is the one with the LARGEST
/// leaf-box extent (lowest index on ties). The two close crossings are close in
/// the face's free coordinates, so halving the largest free extent maximally
/// separates them per level. `xⱼ` is NEVER split: the face `xⱼ = c` is retained
/// by exactly one child, so an `xⱼ`-split cannot separate two crossings that
/// both lie on that face.
///
/// Returns `Some(result)` when the route returned a merged certified set.
/// Returns `None` when the split depth is exhausted, the split is degenerate, or
/// a child REFUSED; the caller then falls through to the landed fold route at
/// the same leaf (which at the exhausted minimal child is the last resort), and
/// any fold that still cannot certify keeps the typed refusal.
#[allow(clippy::result_large_err)]
fn split_route_attempt<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    face: usize,
    config: CharacteristicConfig,
    census: &mut SeedCensus,
) -> Option<Result<SeedSet, SeedFailure>> {
    let depth = SPLIT_DEPTH.with(std::cell::Cell::get);
    census.split_route_attempts += 1;
    if depth >= SPLIT_ROUTE_MAX_DEPTH {
        census.split_route_refused += 1;
        return None;
    }
    let face_axis = face / 2;
    // The split axis: the free axis (≠ j) of largest leaf-box extent; lowest
    // index on ties. Never `xⱼ`.
    let mut split_axis = usize::MAX;
    let mut best_extent = f64::NEG_INFINITY;
    for candidate in 0..4usize {
        if candidate == face_axis {
            continue;
        }
        let extent = cell[candidate][1] - cell[candidate][0];
        if split_axis == usize::MAX || extent > best_extent {
            best_extent = extent;
            split_axis = candidate;
        }
    }
    if split_axis == usize::MAX {
        census.split_route_refused += 1;
        return None;
    }
    let mid = 0.5 * (cell[split_axis][0] + cell[split_axis][1]);
    if !(cell[split_axis][0] < mid && mid < cell[split_axis][1]) {
        census.split_route_refused += 1;
        return None;
    }
    let mut low = *cell;
    let mut high = *cell;
    low[split_axis][1] = mid;
    high[split_axis][0] = mid;
    // LP-TANGENT-ROUTE-1 child config: the split plane is a hard boundary, so a
    // child's face free box cannot reach back across it and re-admit the
    // neighbouring branch.
    let child_config = CharacteristicConfig {
        face_margin: 0.0,
        ..config
    };
    census.split_children_seeded += 2;
    census.split_route_max_depth = census.split_route_max_depth.max((depth + 1) as usize);
    // The children are seeded through the UNCHANGED leaf path again: a child
    // that still shows a tangential face recurses the same route, depth-capped,
    // and only at the exhausted minimal child does the fold route run.
    let low_result = SPLIT_DEPTH.with(|slot| {
        slot.set(depth + 1);
        let result = seed_pair_inner_impl(pair, &low, child_config);
        slot.set(depth);
        result
    });
    let high_result = SPLIT_DEPTH.with(|slot| {
        slot.set(depth + 1);
        let result = seed_pair_inner_impl(pair, &high, child_config);
        slot.set(depth);
        result
    });
    match (low_result, high_result) {
        (Ok(low_set), Ok(high_set)) => {
            // The consumer contract: the merged set keeps (i) child boundary
            // seeds that lie on the ORIGINAL leaf's faces and (ii) child
            // critical seeds; internal split-face crossings are dropped (they
            // are interior points of `C`, not domain-boundary arc endpoints).
            // The pair-level `uncovered_seed` check is the mechanical guard that
            // nothing was lost.
            let mut boundary: Vec<BoundarySeed> = Vec::new();
            for seed in low_set.boundary.iter().chain(high_set.boundary.iter()) {
                if !seed_lies_on_original_face(cell, seed) {
                    continue;
                }
                if boundary
                    .iter()
                    .any(|existing| enclosures_intersect(&existing.domain, &seed.domain))
                {
                    continue;
                }
                boundary.push(seed.clone());
            }
            let mut critical: Vec<CriticalSeed> = Vec::new();
            for seed in low_set.critical.iter().chain(high_set.critical.iter()) {
                if critical
                    .iter()
                    .any(|existing| enclosures_intersect(&existing.domain, &seed.domain))
                {
                    continue;
                }
                critical.push(seed.clone());
            }
            accumulate_seed_census(census, &low_set.census);
            accumulate_seed_census(census, &high_set.census);
            census.boundary_seeds = boundary.len();
            census.critical_seeds = critical.len();
            census.split_route_certified += 1;
            Some(Ok(SeedSet {
                boundary,
                critical,
                census: *census,
            }))
        }
        _ => {
            census.split_route_refused += 1;
            None
        }
    }
}

/// LP-TANGENT-ROUTE-3: whether a child boundary seed lies on the ORIGINAL
/// leaf's face rather than on an internal split plane. A seed on the split plane
/// touches the plane coordinate, not the original leaf boundary, so
/// [`face_of_interval`] returns `None` on the seed's own face axis.
fn seed_lies_on_original_face(cell: &Box4, seed: &BoundarySeed) -> bool {
    let axis = seed.face / 2;
    face_of_interval(cell, axis, &seed.domain).is_some()
}

/// LP-TANGENT-ROUTE-1: certifies the direction-pinned fold `Sⱼ = (F, τ*ⱼ)`.
///
/// Proposes float roots from the canonical sample grid ([`polish`]), then
/// certifies with the unchanged [`certify_square4`] Krawczyk path on the
/// ε-inflated box at the float root. The box is NOT clipped to the cell: a fold
/// that lands exactly on a face has its root on the cell boundary, where a
/// clipped box cannot close the strict Krawczyk containment, while the inflated
/// box makes it interior. A float proposal never certifies.
fn certify_fold<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    direction: [f64; 4],
    config: CharacteristicConfig,
    census: &mut SeedCensus,
) -> Option<CriticalSeed> {
    // LP-TANGENT-ROUTE-2: the proposer runs on the denominator-cleared form.
    // The quotient point evaluation's f64 cancellation floor sits above the
    // polish's hardcoded 1e-14 acceptance on the corpus this route serves; the
    // cleared polynomial form has no division, so its noise floor is the
    // rounding scale. `ClearedPair` implements the full `CharacteristicPair`
    // trait, so the gauge machinery (`square_point` / `square_point_jacobian`
    // with `a = eⱼ`) drives the wrapper verbatim.
    let cleared = ClearedPair(pair);
    let grid = start_grid(&cleared, cell, config.samples);
    let mut candidates: Vec<(f64, Point4)> = grid
        .iter()
        .map(|(point, residual_max)| {
            (
                psi_point(&cleared, direction, *point)
                    .abs()
                    .max(*residual_max),
                *point,
            )
        })
        .collect();
    candidates.sort_by(|left, right| left.0.total_cmp(&right.0));
    // LP-TANGENT-ROUTE-2: the best iterate across all candidate starts, by the
    // minimal `||Sⱼ||∞`. The proposer cannot veto the judge: a stale proposer
    // still hands its best guess to Krawczyk, which decides.
    let mut best: Option<(f64, Point4, f64)> = None;
    for (_, start) in candidates.into_iter().take(FOLD_ROUTE_BUDGET) {
        census.fold_propose_attempts += 1;
        let (proposal, best_point, best_norm, last_correction) =
            polish_tracked(&cleared, direction, start);
        if best.is_none_or(|(norm, _, _)| best_norm < norm) {
            best = Some((best_norm, best_point, last_correction));
        }
        let Some((root, correction)) = proposal else {
            continue;
        };
        census.fold_propose_converged += 1;
        if !point_in_domain(&root, cell) {
            continue;
        }
        if let Some(seed) = certify_fold_box(pair, direction, &root, correction, config) {
            return Some(seed);
        }
    }
    // The stagnation fallback: no start met the acceptance, so run
    // `certify_square4` once on the unclipped ε-inflated box around the BEST
    // iterate anyway (the landed radius ladder, unchanged). Krawczyk decides; a
    // float proposal never certifies. The caller's transverse-band check is the
    // leaf-containment guard, so the fallback itself does not clip or reject.
    if let Some((_, best_point, correction)) = best {
        census.fold_propose_stagnation_fallbacks += 1;
        if let Some(seed) = certify_fold_box(pair, direction, &best_point, correction, config) {
            return Some(seed);
        }
    }
    None
}

/// LP-TANGENT-ROUTE-2: the landed fold-certification ladder around a proposal
/// (the normal and stagnation paths of [`certify_fold`] share it): the derived
/// radius first, then the fixed `[1e-6, 1e-4, 1e-2]` ladder, Minors before
/// Expanded, on the UNCLIPPED ε-inflated box. The certificate is the unchanged
/// Krawczyk path; a float proposal never certifies.
fn certify_fold_box<P: CharacteristicPair>(
    pair: &P,
    direction: [f64; 4],
    root: &Point4,
    correction: f64,
    config: CharacteristicConfig,
) -> Option<CriticalSeed> {
    let mut radii = vec![derived_radius(correction)];
    radii.extend_from_slice(&[1.0e-6_f64, 1.0e-4, 1.0e-2]);
    for radius in radii {
        let domain = box_around_unclipped(root, radius);
        if let Some(cert) = certify_square4(pair, direction, &domain, SeedRoute::Minors, config) {
            return Some(critical_seed_from_certificate(
                cert,
                direction,
                SeedRoute::Minors,
            ));
        }
        if let Some(cert) = certify_square4(pair, direction, &domain, SeedRoute::Expanded, config) {
            return Some(critical_seed_from_certificate(
                cert,
                direction,
                SeedRoute::Expanded,
            ));
        }
    }
    None
}

/// LP-TANGENT-ROUTE-1: the unclipped ε-inflated box around a float root (the
/// fold-certification working box; see [`certify_fold`]).
fn box_around_unclipped(point: &Point4, radius: f64) -> Box4 {
    [
        [point[0] - radius, point[0] + radius],
        [point[1] - radius, point[1] + radius],
        [point[2] - radius, point[2] + radius],
        [point[3] - radius, point[3] + radius],
    ]
}

/// LP-TRACE-EXIT-2: counts one `trace_exit_unresolved` event by its typed
/// reason and emits the LOOK_TRACE-gated `exit_seal_diag` line naming the site.
/// Every increment site funnels through here so the histogram and the line
/// cannot diverge.
#[cfg(not(test))]
fn note_trace_exit_unresolved(census: &mut SeedCensus, reason: super::ExitSealReason, site: &str) {
    census.trace_exit_unresolved += 1;
    census.exit_seal_reasons.record(reason.code());
    record_exit_seal_site(site);
    if seed_probe_diag_enabled() {
        eprintln!("exit_seal_diag reason={} site={}", reason.code(), site);
    }
}

/// LP-H7-RENDER-1 (Part B): the trace-exit boundary route: the LAST route before
/// the typed `BoundaryNontransverse` refusal, run AFTER the split route and the
/// fold route refuse. It bootstraps an interior root of the direction-pinned
/// system `Phi_d = (F, d^T (x - x_hat))` from the landed E4 float proposal
/// (verbatim), certifies it with [`certify_direction_root`], and traces the
/// certified arc BOTH ways across the LEAF box. The sealed exits replace the
/// face solves for the whole leaf.
///
/// Returns `Some(result)` when the bootstrap certified AND the leaf trace sealed
/// at least two exits; `None` when the leaf must keep its typed refusal (no E4
/// net, a failed bootstrap, or a graze whose straddling reach could not seal).
/// A float proposal never certifies; `d` is a frozen constant.
///
/// Production-only: the leaf-scoped tracer lives in the parent `tangent_tube`
/// module, which the established `#[path]` spine harnesses do not carry (the
/// `tangent_cone` pattern). Test builds keep the landed path; the required suite
/// drives the leaf tracer directly and source-pins this wiring.
#[cfg(not(test))]
#[allow(clippy::result_large_err)]
fn trace_exit_route<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    face: usize,
    _config: CharacteristicConfig,
    census: &mut SeedCensus,
) -> Option<Result<SeedSet, SeedFailure>> {
    let _ = face;
    census.trace_seed_attempts += 1;
    // The single E4 proposal (the packet cost model: one proposal per eligible
    // leaf). A pair without the E4 net is inert here, so every landed synthetic
    // evaluator suite is byte-identical.
    let start = box_midpoint(cell);
    let Some(gradient) = pair.e4_gradient(start) else {
        note_trace_exit_unresolved(
            census,
            super::ExitSealReason::Other,
            "e4_gradient_unavailable",
        );
        return None;
    };
    let tau = tau_star_point(&gradient);
    let mut norm = 0.0_f64;
    for value in tau {
        norm += value * value;
    }
    let norm = norm.sqrt();
    if !(norm > 0.0) || !norm.is_finite() {
        note_trace_exit_unresolved(
            census,
            super::ExitSealReason::Other,
            "e4_tangent_degenerate",
        );
        return None;
    }
    let d = [tau[0] / norm, tau[1] / norm, tau[2] / norm, tau[3] / norm];
    let Some((root, correction, _basin)) = e4_propose(pair, start) else {
        note_trace_exit_unresolved(census, super::ExitSealReason::Other, "e4_propose_failed");
        return None;
    };
    let mut bootstrap: Option<CriticalSeed> = None;
    for radius in [derived_radius(correction), 1.0e-6_f64, 1.0e-4, 1.0e-2] {
        let domain = box_around_unclipped(&root, radius);
        if let Some(cert) = certify_direction_root(pair, d, start, &domain) {
            bootstrap = Some(critical_seed_from_certificate(cert, d, SeedRoute::Minors));
            break;
        }
    }
    let Some(seed) = bootstrap else {
        note_trace_exit_unresolved(
            census,
            super::ExitSealReason::ContractionRefused,
            "certify_direction_root",
        );
        return None;
    };
    census.trace_seed_certified += 1;
    // The leaf-scoped two-direction trace. The domain is the LEAF box, so exits
    // are detected at X's faces.
    //
    // LP-TRACE-EXIT-4 / LP-CERT-FIXTURE-1: the cofactor tangent is evaluated AT
    // the certified root (`seed.point`, the `critical_seed_from_certificate`
    // output), never at the float proposal `e4_propose` returned. The
    // certificate is the strict Krawczyk inclusion on the d-pinned system,
    // which by the regularity corollary (Neumaier 1990; Rump 1983) makes
    // `[DF; d^T]` nonsingular on the box and therefore proves `rank DF = 3`
    // (hence `tau*(DF) != 0`) at the certified root. A `zero_norm` tangent
    // there is NOT a lying certificate: it is the float point cofactor test
    // collapsing a genuinely nonzero minor to exactly 0.0.
    //
    // LP-DIEHARD-TANGENT-1: the certified root's enclosure `seed.domain` is
    // threaded so the interval cofactor fallback can evaluate over `R = K(X)`
    // (NOT the wider leaf `cell`); on a certified direction the trace runs and
    // a stall is attributed to `certified_interval_tangent`, and only when the
    // interval cofactor cannot certify within budget does the route refuse with
    // the loud typed marker and STOP.
    // LP-COFACOTOR-DD-1: the compensated (double-double) cofactor is tried
    // first in the `zero_norm` branch, before the interval fallback's dyadic
    // ladder. The float and interval paths are unchanged; only a collapsed
    // float minor now reaches the precision floor where the interval route
    // could not certify.
    let continuation = super::ContinuationConfig::default();
    let traced = super::continue_trace_leaf_certified_enclosed_compensated(
        pair,
        seed.point,
        &seed.domain,
        cell,
        &continuation,
    );
    if let Some(marker) = traced.soundness {
        // LP-CERT-FIXTURE-1: tag the event with its issuing function so the
        // door histogram counts `certified_root_cofactor_zero` per issuer.
        let site = if traced.soundness_issuer.is_empty() {
            marker.to_string()
        } else {
            format!("{marker}@{}", traced.soundness_issuer)
        };
        note_trace_exit_unresolved(census, super::ExitSealReason::Other, &site);
        return None;
    }
    if traced.unresolved || traced.exits.len() < 2 {
        let (reason, site) = if traced.unresolved {
            // LP-TRACE-EXIT-4: a `cofactor_tangent_seed` failure carries its
            // per-reason sub-tag and the certified-root evaluation distance on
            // the same `exit_seal_diag` site string (the landed door histogram
            // machinery is unchanged -- it is a `BTreeMap<String, u64>`).
            let site = match (traced.site, traced.seed_sub_tag) {
                ("cofactor_tangent_seed", sub) if !sub.is_empty() => format!(
                    "cofactor_tangent_seed:{sub}:eval_dist={:.3e}",
                    traced.seed_eval_distance
                ),
                (site, _) if site.is_empty() => "continue_trace_leaf".to_string(),
                (site, _) => site.to_string(),
            };
            (traced.reason, site)
        } else {
            // LP-TRACE-EXIT-4: attribute WHICH direction sealed fewer than the
            // two crossings the route requires, and at what it terminated.
            (
                super::ExitSealReason::OrderingEmpty,
                format!("exits_lt_2:{}", traced.direction_summary()),
            )
        };
        note_trace_exit_unresolved(census, reason, &site);
        return None;
    }
    census.trace_exit_seeds += traced.exits.len();
    let mut boundary: Vec<BoundarySeed> = Vec::new();
    for exit in &traced.exits {
        if boundary
            .iter()
            .any(|existing: &BoundarySeed| enclosures_intersect(&existing.domain, &exit.domain))
        {
            continue;
        }
        boundary.push(BoundarySeed {
            face: exit.face,
            point: exit.point,
            domain: exit.domain,
            edge_corner: false,
        });
    }
    let critical = vec![seed];
    census.boundary_seeds = boundary.len();
    census.critical_seeds = critical.len();
    Some(Ok(SeedSet {
        boundary,
        critical,
        census: *census,
    }))
}

/// The full per-carrier-cell seed stage: boundary seeds first, then the
/// loop-free early exit, then the interior critical solve, then the
/// exhaustiveness accounting (spec §6, §16).
///
/// The face solves run on pruned cells too (§6.4). Budget exhaustion is the
/// typed alternative and no approximate seed is ever emitted.
///
/// TOPO-GATE-1 / LP-DIAG-5: the wrapper drains the contraction-wall accumulator
/// into `SeedCensus::contraction_us` on EVERY return path (including the typed
/// refusals), so the per-phase timer is complete. A timer only; no verdict or
/// non-timer counter reads it.
#[allow(clippy::result_large_err)]
fn seed_pair_inner<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    config: CharacteristicConfig,
) -> Result<SeedSet, SeedFailure> {
    CONTRACTION_MICROS.with(|cell| cell.set(0));
    FACE_NEWTON_MICROS.with(|cell| cell.set(0));
    FACE_INTERVAL_MICROS.with(|cell| cell.set(0));
    reset_e4_newton_census();
    let mut result = seed_pair_inner_impl(pair, cell, config);
    let contraction_us = CONTRACTION_MICROS.with(|cell| cell.replace(0));
    let newton_us = FACE_NEWTON_MICROS.with(|cell| cell.replace(0));
    let krawczyk_us = FACE_INTERVAL_MICROS.with(|cell| cell.replace(0));
    let (e4_proposals, e4_converged, e4_basin) = drain_e4_newton_census();
    let (e4_bypass, e4_rleaf) = drain_e4_entry_census();
    // LP-GATE-DIAG-5: attribute this leaf's E4 float-arm spend to the per-pair
    // gate diagnostic (emit the drained deltas, never recompute). Armed only
    // under the probe ledger; unarmed runs never touch the accumulator.
    if seed_probe_diag_on() {
        // LP-TANGENT-ROUTE-2: the leaf's fold-route proposal counters ride the
        // same per-pair gate line (folded here, never recomputed).
        let (fold_propose_attempts, fold_propose_converged, fold_propose_fallbacks) = match &result
        {
            Ok(set) => (
                set.census.fold_propose_attempts,
                set.census.fold_propose_converged,
                set.census.fold_propose_stagnation_fallbacks,
            ),
            Err(failure) => (
                failure.census.fold_propose_attempts,
                failure.census.fold_propose_converged,
                failure.census.fold_propose_stagnation_fallbacks,
            ),
        };
        GATE_DIAG.with(|slot| {
            let mut diag = slot.borrow_mut();
            diag.e4_proposals += e4_proposals;
            diag.e4_converged += e4_converged;
            diag.fold_propose_attempts += fold_propose_attempts;
            diag.fold_propose_converged += fold_propose_converged;
            diag.fold_propose_stagnation_fallbacks += fold_propose_fallbacks;
        });
    }
    let face_us = newton_us.saturating_add(krawczyk_us);
    match &mut result {
        Ok(set) => {
            set.census.timers.contraction_us = contraction_us;
            set.census.timers.newton_us = newton_us;
            set.census.timers.krawczyk_us = krawczyk_us;
            set.census.timers.face_us = face_us;
            set.census.e4_newton_proposals = e4_proposals;
            set.census.e4_newton_converged = e4_converged;
            set.census.e4_proposal_basin = e4_basin;
            set.census.e4_newton_proposals_bypass = e4_bypass;
            set.census.e4_newton_proposals_rleaf = e4_rleaf;
        }
        Err(failure) => {
            failure.census.timers.contraction_us = contraction_us;
            failure.census.timers.newton_us = newton_us;
            failure.census.timers.krawczyk_us = krawczyk_us;
            failure.census.timers.face_us = face_us;
            failure.census.e4_newton_proposals = e4_proposals;
            failure.census.e4_newton_converged = e4_converged;
            failure.census.e4_proposal_basin = e4_basin;
            failure.census.e4_newton_proposals_bypass = e4_bypass;
            failure.census.e4_newton_proposals_rleaf = e4_rleaf;
        }
    }
    result
}

/// TOPO-GATE-1: the seed stage body (see [`seed_pair_inner`]).
#[allow(clippy::result_large_err)]
fn seed_pair_inner_impl<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    config: CharacteristicConfig,
) -> Result<SeedSet, SeedFailure> {
    let mut census = SeedCensus::default();

    // LP-WAVE2-SIGMA-MIN: the per-leaf regularity check. The leaf's
    // characteristic `3 x 4` Jacobian enclosure is certified ONCE per leaf and
    // the resulting `sigma_min` floor recorded as a COUNTER-DERIVED fact. This
    // is the regularity premise the Wave III absence theorem consumes; it is
    // recorded, never gated, so a leaf whose regularity is uncertified proceeds
    // exactly as before. The production-only gate mirrors the CT-500 leaf
    // registration (`atlas/mod.rs`): the established `#[path]` spine harnesses
    // compile this leaf without the `atlas::margin` module, so the adapter is
    // reached only in the production crate.
    #[cfg(not(test))]
    let sct_jacobian: Option<[[Interval; 4]; 3]> = {
        // LP-TOPO-1-WIRING: the leaf Jacobian is the atlas's
        // `FactKind::DerivativeBounds` fact (built by LP-W4-CERT-ATLAS and
        // consumed here for the first time): a transversal-certified ancestor
        // enclosure is decisive for every descendant (an enclosure over a
        // superset is valid on subsets), so the cone/regularity premise of
        // the B4 gate is inherited down the subdivision tree instead of being
        // recomputed per leaf. The decisive flag is exactly the rank margin.
        let fact = atlas_query(
            FactKind::DerivativeBounds,
            cell,
            || pair.jacobian(cell).iter().flatten().copied().collect(),
            |fact| {
                let mut jacobian = [[fact[0]; 4]; 3];
                for row in 0..3 {
                    for col in 0..4 {
                        jacobian[row][col] = fact[row * 4 + col];
                    }
                }
                crate::atlas::margin::certify_characteristic_regularity(&jacobian).is_transversal()
            },
        );
        let mut jacobian = [[fact[0]; 4]; 3];
        for row in 0..3 {
            for col in 0..4 {
                jacobian[row][col] = fact[row * 4 + col];
            }
        }
        census.regularity_consults = 1;
        if crate::atlas::margin::certify_characteristic_regularity(&jacobian).is_transversal() {
            census.regularity_certified = 1;
        }
        Some(jacobian)
    };
    #[cfg(test)]
    let sct_jacobian: Option<[[Interval; 4]; 3]> = None;

    let boundary = boundary_seeds_inner(pair, cell, config);
    census.faces_solved = boundary.faces_solved;
    census.boundary_seeds = boundary.seeds.len();
    census.edge_corner_admitted = boundary.edge_corner_admitted;
    census.face_newton_proposals = boundary.face_newton_proposals;
    census.face_newton_converged = boundary.face_newton_converged;
    census.face_newton_containment_failed = boundary.face_newton_containment_failed;
    census.face_interval_nodes = boundary.face_interval_nodes;
    census.face_interval_capped = boundary.face_interval_capped;
    census.face_nodes_pruned_certified = boundary.face_nodes_pruned_certified;
    census.face_nodes_dropped_at_floor = boundary.face_nodes_dropped_at_floor;
    census.boundary_roots_certified = boundary.boundary_roots_certified;
    census.contraction_steps = boundary.contraction_steps;
    census.contraction_excluded = boundary.contraction_excluded;
    census.contraction_tightened = boundary.contraction_tightened;
    census.radius_selected_hits = boundary.face_radius_selected_hits;
    census.radius_ladder_spins = boundary.face_radius_ladder_spins;
    census.face_memo_hits = boundary.face_memo_hits;
    census.face_memo_misses = boundary.face_memo_misses;
    // TOPO-GATE-1 / LP-DIAG-5: the face timers are drained by the
    // [`seed_pair_inner`] wrapper from the thread-local wall accumulators (the
    // timer split is not part of the comparable `BoundaryOutcome` shape).
    // LP-TOPO-3-LEDGER: observe this leaf's certified face roots and its
    // gate-consulted boundary count in the per-pair component ledger, if one is
    // installed. A bare `seed_pair` sees no ledger and stays byte-identical; the
    // observation only updates counters and the ledger's union-find state.
    let ledger_delta = ledger_observe_leaf(cell, &boundary);
    census.ledger_accounted = ledger_delta.accounted;
    census.ledger_vertices = ledger_delta.vertices;
    census.ledger_arcs = ledger_delta.arcs;
    census.ledger_tentative = ledger_delta.tentative;
    census.ledger_unresolved = ledger_delta.unresolved;
    if let Some(face) = boundary.nontransverse {
        census.boundary_nontransverse = 1;
        // LP-TANGENT-ROUTE-3: SUBDIVIDE FIRST, FOLD LAST, TYPED ON EXHAUSTION.
        // The failing faces hold two close crossings (not folds); the standard
        // subdivision move separates them and the ordinary face solve closes.
        // The fold route (ROUTE-1/2, landed) demotes to the exhausted minimal
        // child, where a TRUE fold's Krawczyk closes at the fine scale.
        if let Some(result) = split_route_attempt(pair, cell, face, config, &mut census) {
            return result;
        }
        // LP-TANGENT-ROUTE-1: a tangential face arrival is a fold or a
        // singularity, not an automatic refusal. Certify the fold through the
        // direction-pinned square system and split the leaf along a transverse
        // axis; a route that cannot certify keeps the landed typed refusal.
        if let Some(result) = fold_route_attempt(pair, cell, face, config, &mut census) {
            return result;
        }
        // LP-H7-RENDER-1 (Part B): the trace-exit bootstrap route. The LAST
        // route before the typed refusal: when the gauge-regime boundary solve
        // cannot be pinned to the face system, certify the direction-pinned
        // interior root and trace the arc across the leaf; the sealed exits
        // replace the face solves. A route that cannot certify keeps the typed
        // refusal (never a silent drop).
        #[cfg(not(test))]
        if let Some(result) = trace_exit_route(pair, cell, face, config, &mut census) {
            return result;
        }
        return Err(SeedFailure {
            refusal: SeedRefusal::BoundaryNontransverse { face },
            census,
        });
    }

    let mut critical: Vec<CriticalSeed> = Vec::new();
    // LP-TOPO-LOCAL-C: the Dovetail(U) domain, set only when the SCT gate
    // consumed this leaf through the subdivision recursion. `None` keeps the
    // landed whole-cell dovetail domain (the test builds and the non-subdivided
    // production routes). E and T are carried out explicitly; only U is handed
    // to the dovetail.
    #[allow(unused_mut)]
    let mut restricted_domain: Option<DovetailDomain> = None;
    let prune_clock = std::time::Instant::now();
    let loop_free = loop_free_prune(pair, cell);
    census.timers.prune_us = prune_clock.elapsed().as_micros() as u64;
    census.nlt_consults += 1;
    if loop_free.is_some() {
        census.nlt_passed += 1;
    }
    // LP-W3-A3-ABSENCE: the applied absence certificate. AFTER the cheap devices
    // (leaf exclusion, zero-free component, NLT/loop-free prune) and BEFORE the
    // direction dovetail. A leaf whose census satisfies every premise (faces
    // exhaustive, transverse boundary, zero certified boundary roots, NLT
    // consulted and passed, regular characteristic Jacobian) is a CERTIFIED
    // NO-CURVE leaf: it completes here without ever entering the dovetail. Every
    // other leaf proceeds exactly as before (the dovetail stays reachable,
    // unchanged, as the completeness backstop).
    let regularity = census.regularity_certified > 0;
    if absence_certificate_applies(&census, regularity) {
        census.a3_absence_exits += 1;
        // The A3 certificate is a leaf-scale no-curve certificate, so it rides
        // the landed certified-empty leaf channel (the pair accounting resolves
        // an all-certified-empty pair as `NoContactCurve`, not a refusal).
        census.leaf_excluded_certified = 1;
        return Ok(SeedSet {
            boundary: Vec::new(),
            critical: Vec::new(),
            census,
        });
    }
    // LP-TOPO-1-WIRING: the SCT B4 gate (hull separation -> regularity -> NLT
    // -> boundary count), wired IMMEDIATELY BEFORE the direction dovetail per
    // the TOPO-SEED-1 admission hierarchy (docs/TOPO_SEED_1_INTEGRATION_MAP.md).
    // The premises consume what this seam already holds: the leaf Jacobian
    // (atlas `DerivativeBounds` fact, computed above), the exhaustive/transverse
    // boundary facts and the certified boundary-root count (all recorded by
    // `boundary_seeds_inner` above). `NoCurve` rides the same certified-empty
    // channel as the A3 absence exit (sound: k=0 with an NLT witness certifies
    // no curve and no closed loop, so no interior critical seeds exist either);
    // every other verdict is COUNTED and falls through to the unchanged
    // dovetail (k=1 keeps the dovetail: with the tracer unwired, emitting no
    // interior critical seeds on a single-component leaf risks a fold loss, and
    // the certified-set equal-or-grown iron rule forbids that). `hull_separated`
    // stays `false` at this seam: the front-gate hull separation runs upstream
    // (isolate_seed), and the pair seam exposes no hull enclosure.
    #[cfg(not(test))]
    if let Some(ref sct_jacobian) = sct_jacobian {
        let boundary_exhaustive =
            census.face_interval_capped == 0 && census.face_nodes_dropped_at_floor == 0;
        let evidence = tangent_cone::SctEvidence::from_jacobian(
            sct_jacobian,
            false,
            boundary_exhaustive,
            true,
            census.boundary_roots_certified,
        );
        // FIRST-1: the SCT gate census is CONSUMED here (the landed SctCensus was
        // never instantiated). Every gate box -- the root and each recursion
        // child -- is recorded in exactly one class, and the four class totals
        // are folded into the seed routing census below.
        let mut sct_census = tangent_cone::SctCensus::default();
        let root_verdict =
            tangent_cone::decide_sct(&evidence, 0, tangent_cone::SctBudget::default());
        sct_census.record(root_verdict);
        fold_sct_census(&mut census, &sct_census);
        match root_verdict {
            tangent_cone::SctVerdict::NoCurve => {
                census.cone_k0 = 1;
                census.leaf_excluded_certified = 1;
                return Ok(SeedSet {
                    boundary: Vec::new(),
                    critical: Vec::new(),
                    census,
                });
            }
            tangent_cone::SctVerdict::TraceReady { .. } => {
                census.cone_k1 = 1;
                census.dovetail_entered = 1;
            }
            tangent_cone::SctVerdict::Subdivide(_) => {
                census.cone_subdivide = 1;
                // TOPO-GATE-1 (amended attempt 0002): the FIRST-1 per-chain
                // budget recursion is superseded by the recursive certified
                // gate. The gate's node-aligned E/T/R leaves map onto the same
                // `SeedSubdivPartition` / `SeedSubdivOutcome` seam (Empty -> E,
                // Trace -> T, Residual -> the typed UNFINISHED event), so the
                // Dovetail(U) domain, the per-pair ledger and the typed refusal
                // semantics are byte-identical downstream; the dovetail is never
                // edited and the canonical direction order is unchanged (C1: the
                // K(L) tag reorders trial order only). The gate is sound by
                // construction: E uses the cleared residual, T1/T2' use the
                // cleared minors and the A3' four-way face outcome, and an R leaf
                // takes the byte-identical dovetail path. The superseded FIRST-1
                // seam was `seed_subdivide_recursion(cell, &roots, ...)`; that
                // public device remains for its required suite but is no longer
                // the production path. The old per-child SCT census line
                // `sct_census.record(raw)` is retired with it; the gate census
                // (`fold_gate_census`) is the replacement routing record.
                let (outcome, partition, subdiv_census, gate_census) =
                    recursive_gate_partition(pair, cell, config, RecursiveGateParams::default());
                accumulate_seed_subdiv_census(&mut census, &subdiv_census);
                fold_gate_census(&mut census, &gate_census);
                fold_sct_census(&mut census, &sct_census);
                if matches!(outcome, SeedSubdivOutcome::CertifiedEmpty) {
                    census.leaf_excluded_certified = 1;
                    return Ok(SeedSet {
                        boundary: Vec::new(),
                        critical: Vec::new(),
                        census,
                    });
                }
                // LP-TOPO-LOCAL-C (H2): carry the explicit partition out. E and T
                // are retired here (node-aligned); only U is handed downstream.
                let domain = dovetail_domain(&partition);
                census.dovetail_domain_leaves += domain.leaves.len();
                census.dovetail_domain_retired += domain.retired;
                if !domain.leaves.is_empty() {
                    census.dovetail_entered = 1;
                }
                restricted_domain = Some(domain);
            }
            tangent_cone::SctVerdict::BudgetExhausted => {
                census.cone_unresolved = 1;
                census.dovetail_entered = 1;
            }
        }
    }
    // LP-TOPO-LOCAL-C: a domain whose leaves are all retired (E ∪ T = L) means
    // the recursion fully certified the leaf; the dovetail is not entered.
    let domain_certified = matches!(&restricted_domain, Some(domain) if domain.leaves.is_empty());
    if loop_free.is_some() {
        census.cells_loop_free_pruned = 1;
    } else if domain_certified {
        // The certified partition closes without the dovetail: E is certified
        // no-curve and T is certified trace-ready, so neither is re-searched.
    } else {
        let dovetail_clock = std::time::Instant::now();
        let outcome = match &restricted_domain {
            Some(domain) => interior_critical_seeds_over_domain(pair, domain, config),
            None => {
                // The landed whole-cell domain (every non-subdivision route and
                // every test build): the seam is the single statement below.
                #[allow(clippy::let_and_return)]
                let outcome = interior_critical_seeds(pair, cell, config);
                outcome
            }
        };
        census.timers.dovetail_us = dovetail_clock.elapsed().as_micros() as u64;
        census.directions_tried = outcome.directions_tried;
        census.critical_seed_boxes_expanded = outcome.boxes_expanded;
        census.critical_seed_boxes_minors = outcome.boxes_minors;
        census.critical_seeds = outcome.seeds.len();
        census.contraction_steps += outcome.contraction_steps;
        census.contraction_excluded += outcome.contraction_excluded;
        census.contraction_tightened += outcome.contraction_tightened;
        census.radius_selected_hits += outcome.radius_selected_hits;
        census.radius_ladder_spins += outcome.radius_ladder_spins;
        if let Some(witness) = outcome.rank_floor_witness {
            census.rank_floor_witnesses = 1;
            return Err(SeedFailure {
                refusal: SeedRefusal::PairRankFloorFailed { witness },
                census,
            });
        }
        if outcome.seeds.is_empty() {
            return Err(SeedFailure {
                refusal: SeedRefusal::SeedDirectionUnresolved,
                census,
            });
        }
        critical = outcome.seeds;
    }

    // The certified partition K = union B_empty + union B_root: the empty part
    // is the loop-free certificate or the certified exclusion over the cell;
    // the root part is the certified seeds. A cell with neither is incomplete.
    // LP-TOPO-LOCAL-C: a subdivision-consumed leaf whose E ∪ T set is non-empty
    // is itself a certified partition, so it closes without a dovetail seed.
    if boundary.seeds.is_empty()
        && critical.is_empty()
        && census.cells_loop_free_pruned == 0
        && census.dovetail_domain_retired == 0
    {
        return Err(SeedFailure {
            refusal: SeedRefusal::SeedIsolationIncomplete,
            census,
        });
    }

    Ok(SeedSet {
        boundary: boundary.seeds,
        critical,
        census,
    })
}

/// FIRST-1: folds the consumed [`tangent_cone::SctCensus`] box total into the
/// seed routing census (append-only counter).
#[cfg(not(test))]
fn fold_sct_census(census: &mut SeedCensus, sct: &tangent_cone::SctCensus) {
    census.sct_boxes = sct.total();
}

/// FIRST-1: the certification margin μ of one gated box, as the exclusion gap
/// `dist(0, residual enclosure) / width(enclosure)`: zero when a residual
/// component encloses zero, and strictly positive when one excludes it. This is
/// the exclusion kind of [`FirstOrderMargin`]; a chain whose gap cannot improve
/// exits `FirstOrderUnresolved` and falls through to the byte-identical
/// dovetail.
#[cfg(not(test))]
fn first_order_margin<P: CharacteristicPair>(pair: &P, cell: &Box4) -> FirstOrderMargin {
    let residual = pair.cleared_residual_interval(cell);
    let mut gap = 0.0f64;
    for component in residual {
        let width = component[1] - component[0];
        let distance = if component[0] > 0.0 {
            component[0]
        } else if component[1] < 0.0 {
            -component[1]
        } else {
            0.0
        };
        let normalized = if width > 0.0 { distance / width } else { 0.0 };
        if normalized > gap {
            gap = normalized;
        }
    }
    FirstOrderMargin::Exclusion { gap }
}

// ---------------------------------------------------------------------------
// LP-SEED-DOMAIN-WIRING -- seeding over the broad-phase contact leaf boxes.
// ---------------------------------------------------------------------------

/// LP-SEED-DOMAIN-WIRING: the per-pair leaf-domain seed census. The broad-phase
/// already localizes each candidate pair's contact curve to a handful of
/// certified de Casteljau leaf boxes (`bd_bridge::hull_contact_leaf_boxes`);
/// this counts how the seed stage consumed them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LeafSeedCensus {
    /// The contact leaf boxes consumed by the seed stage.
    pub seed_leaf_boxes: usize,
    /// The leaves the seed stage's own exclusion/prune rejected before the
    /// directions ran: at leaf scale a box the contact curve does not cross is
    /// provably empty where the full box never was. This is the total of the
    /// certified and the counted-but-uncertified exclusions.
    pub seed_leaf_excluded: usize,
    /// LP-SEED-LEAF-ACCOUNTING: the exclusions that produced a CERTIFICATE.
    /// The leaf's inclusion function certified `0 not-in F(leaf)` (an
    /// outward-rounded interval residual component excludes zero), so the
    /// no-intersection verdict is a positive certificate rather than a silent
    /// skip. When every consumed leaf is certified-empty the pair resolves as
    /// [`SeedRefusal::NoContactCurve`], which is what makes the
    /// certification-rate denominator honest (X1).
    ///
    /// The landed loop-free prune is the counted-but-uncertified exclusion (the
    /// `exclusion_unsound` stop-condition taxonomy): it certifies that no
    /// critical point exists in the cell, not that the cell is empty, and its
    /// emptiness argument does not extend to arbitrary leaf boxes. Such a leaf
    /// increments [`LeafSeedCensus::seed_leaf_excluded`] but not this counter.
    pub seed_leaf_excluded_certified: usize,
    /// The leaves that yielded a certified seed.
    pub seed_leaf_certified: usize,
    /// LP-SEED-LEAF-ACCOUNTING: the leaves whose seed attempt refused typed
    /// without a certificate. Every consumed leaf ends in exactly one of the
    /// three counted states, so
    /// `seed_leaf_boxes == seed_leaf_certified + seed_leaf_excluded + seed_leaf_refused`.
    pub seed_leaf_refused: usize,
    /// The 2N2 seed census summed over the consumed leaves.
    pub seeds: SeedCensus,
    /// LP-W4-CERT-ATLAS: the unary patch facts replayed from the per-pair
    /// certificate atlas (exact-node replays plus decisive-ancestor
    /// inheritances). Appended after the landed keys (append-only key order).
    pub atlas_hits: usize,
    /// LP-W4-CERT-ATLAS: the unary facts computed and stored (misses).
    pub atlas_misses: usize,
    /// LP-W4-CERT-ATLAS: the subset of `atlas_hits` served by inheriting a
    /// decisive ancestor's fact rather than an exact-node replay.
    pub atlas_inherits: usize,
    /// LP-TOPO-3-LEDGER: the component classes the ledger extracted over this
    /// pair's certified face roots (one seed per class). Appended after the
    /// landed keys (append-only key order).
    pub ledger_classes: usize,
    /// LP-TOPO-3-LEDGER: the completeness-invariant parity violations the
    /// ledger recorded (a loud typed refusal; zero on every sound fixture).
    pub ledger_parity_violations: usize,
    /// LP-TANGENT-ROUTE-1: the per-leaf `Err` code histogram over the consumed
    /// leaves (LP-TANGENT-ROUTE-1's V2: the true leaf-refusal distribution,
    /// order-stable so a rendering is deterministic). Before this packet the
    /// histogram was never populated and the pair-level label was a hardcoded
    /// default. Appended after the landed keys (append-only key order).
    pub seed_codes: SeedCodeHistogram,
}

/// LP-TANGENT-ROUTE-1: the order-stable per-code histogram over the
/// [`SeedRefusal::code`] slugs. A `Copy` fixed array (the slug set is closed)
/// so the leaf census keeps its `Copy` shape, which the landed suites rely on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SeedCodeHistogram {
    counts: [usize; SEED_CODE_SLUGS.len()],
}

/// LP-TANGENT-ROUTE-1: the stable slug order of the histogram.
const SEED_CODE_SLUGS: [&str; 9] = [
    "boundary_nontransverse",
    "seed_direction_unresolved",
    "pair_rank_floor_failed",
    "seed_isolation_incomplete",
    "no_contact_curve",
    "no_zero_in_cell",
    "nonpositive_weight",
    "trace_exit_unresolved",
    "budget_exhausted",
];

impl SeedCodeHistogram {
    /// Records one occurrence of `code`.
    pub fn record(&mut self, code: &str) {
        if let Some(slot) = SEED_CODE_SLUGS.iter().position(|slug| *slug == code) {
            self.counts[slot] += 1;
        }
    }

    /// The count recorded for `code` (zero when never seen).
    pub fn get(&self, code: &str) -> usize {
        SEED_CODE_SLUGS
            .iter()
            .position(|slug| *slug == code)
            .map(|slot| self.counts[slot])
            .unwrap_or(0)
    }

    /// Whether no code was recorded.
    pub fn is_empty(&self) -> bool {
        self.counts.iter().all(|count| *count == 0)
    }

    /// The order-stable `code=count,...` rendering (the LP-ADM-2P trace body).
    pub fn render(&self) -> String {
        SEED_CODE_SLUGS
            .iter()
            .zip(self.counts.iter())
            .filter(|(_, count)| **count > 0)
            .map(|(slug, count)| format!("{slug}={count}"))
            .collect::<Vec<_>>()
            .join(",")
    }
}

/// LP-TRACE-EXIT-2: the stable slug order of the exit-seal refusal histogram.
/// Mirrors [`super::ExitSealReason::code`] so the record seam and the traced
/// reasons agree name for name.
pub const EXIT_SEAL_SLUGS: [&str; 6] = [
    "straddle_min_width",
    "straddle_after_budget",
    "no_face_solution",
    "ordering_empty",
    "contraction_refused",
    "other",
];

/// LP-TRACE-EXIT-2: the order-stable per-reason histogram over the trace-exit
/// route's unresolved seal sites. A `Copy` fixed array (the slug set is closed),
/// so [`SeedCensus`] keeps its `Copy` shape and the mirror into the door census
/// is a componentwise additive fold. LP-TRACE-EXIT-3 mirrors the *sites* into a
/// thread-local [`ExitSealSiteCensus`] (the landed `EnvelopeCensus` pattern), so
/// the reason histogram stays `Copy` while the dominant site is still named.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ExitSealHistogram {
    counts: [usize; EXIT_SEAL_SLUGS.len()],
}

impl ExitSealHistogram {
    /// Records one occurrence of `code` (an unknown slug is ignored).
    pub fn record(&mut self, code: &str) {
        if let Some(slot) = EXIT_SEAL_SLUGS.iter().position(|slug| *slug == code) {
            self.counts[slot] += 1;
        }
    }

    /// The count recorded for `code` (zero when never seen).
    pub fn get(&self, code: &str) -> usize {
        EXIT_SEAL_SLUGS
            .iter()
            .position(|slug| *slug == code)
            .map(|slot| self.counts[slot])
            .unwrap_or(0)
    }

    /// Whether no reason was recorded.
    pub fn is_empty(&self) -> bool {
        self.counts.iter().all(|count| *count == 0)
    }

    /// Adds `other` componentwise (the merge is additive, like every counter).
    pub fn add_from(&mut self, other: &ExitSealHistogram) {
        for (slot, count) in self.counts.iter_mut().zip(other.counts.iter()) {
            *slot += *count;
        }
    }

    /// The order-stable `reason=count,...` rendering (the LP-TRACE-EXIT-2 body).
    pub fn render(&self) -> String {
        EXIT_SEAL_SLUGS
            .iter()
            .zip(self.counts.iter())
            .filter(|(_, count)| **count > 0)
            .map(|(slug, count)| format!("{slug}={count}"))
            .collect::<Vec<_>>()
            .join(",")
    }
}

/// LP-TRACE-EXIT-3: the per-site histogram of the trace-exit route's unresolved
/// seal sites. This is the landed `EnvelopeCensus` sites-map pattern: a
/// thread-local census with a `sites: BTreeMap<String, u64>`, `Serialize` +
/// `PartialEq`, recorded at every increment site (through
/// [`note_trace_exit_unresolved`]) and folded into the door census. It is a
/// `BTreeMap`, so it cannot live in the `Copy` [`SeedCensus`]; the thread-local
/// keeps the seed census's `Copy` shape and the observable per-site attribution
/// identical.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ExitSealSiteCensus {
    /// The per-site counts, stable order (BTreeMap), merged componentwise.
    #[serde(default)]
    pub sites: std::collections::BTreeMap<String, u64>,
}

thread_local! {
    /// LP-TRACE-EXIT-3: the current thread's per-site exit-seal census.
    static EXIT_SEAL_SITE_CENSUS: std::cell::RefCell<ExitSealSiteCensus> =
        std::cell::RefCell::new(ExitSealSiteCensus::default());
}

/// LP-TRACE-EXIT-3: records one unresolved seal `site` into the thread-local
/// census (the `EnvelopeCensus::record_envelope_refusal` pattern).
pub fn record_exit_seal_site(site: &str) {
    EXIT_SEAL_SITE_CENSUS.with(|cell| {
        *cell.borrow_mut().sites.entry(site.to_string()).or_insert(0) += 1;
    });
}

/// LP-TRACE-EXIT-3: the current thread's per-site census snapshot.
pub fn exit_seal_site_census() -> ExitSealSiteCensus {
    EXIT_SEAL_SITE_CENSUS.with(|cell| cell.borrow().clone())
}

/// LP-TRACE-EXIT-3: drains the current thread's per-site counts (the per-pair
/// snapshot seam; the next pair starts from an empty map).
pub fn take_exit_seal_sites() -> std::collections::BTreeMap<String, u64> {
    EXIT_SEAL_SITE_CENSUS.with(|cell| std::mem::take(&mut cell.borrow_mut().sites))
}

/// LP-TRACE-EXIT-3: resets the current thread's per-site census (tests/reuse).
pub fn reset_exit_seal_site_census() {
    EXIT_SEAL_SITE_CENSUS.with(|cell| *cell.borrow_mut() = ExitSealSiteCensus::default());
}

/// LP-SEED-DOMAIN-WIRING: the pair-level refusal of the leaf-domain seed stage
/// together with the leaf census that produced it.
#[derive(Debug, Clone, PartialEq)]
pub struct LeafSeedFailure {
    /// The typed pair-level refusal.
    pub refusal: SeedRefusal,
    /// The leaf census.
    pub census: LeafSeedCensus,
}

/// LP-SEED-LEAF-ACCOUNTING: the certified leaf-scale exclusion certificate.
///
/// Returns a certified-empty [`SeedSet`] when the leaf's inclusion function
/// certifies `0 not-in F(leaf)` -- some component of the outward-rounded
/// interval residual over the leaf excludes zero -- else `None`. The returned
/// set is empty with `census.leaf_excluded_certified == 1`, so the pair
/// accounting can distinguish a CERTIFIED no-intersection leaf from a leaf that
/// merely failed to produce a seed. The test runs BEFORE the leaf's face solve,
/// so a leaf the contact curve does not cross never pays one.
///
/// LP-WAVE2-E5-TRANSPLANT: the single-shot residual enclosure is replaced by
/// the landed subdivision-tightened exclusion device
/// ([`crate::atlas::pair_system::pair_excludes_zero_tightened_residual`], the
/// residual-level call of the same depth-2 tightening that `isolate_seed`
/// consumes). The tightened enclosure still contains the residual image, so a
/// component excluding zero is still a certified exclusion and a
/// zero-containing leaf is never removed; the transplant can only move leaves
/// from "refused after full budget" to "excluded certified", never the reverse.
/// The pair is available here only through its residual enclosure, so the
/// device is invoked through the residual closure (its arithmetic, depth and
/// soundness argument are the landed ones, not rederived).
pub fn leaf_exclusion<P: CharacteristicPair>(pair: &P, leaf: &Box4) -> Option<SeedSet> {
    // LP-RES-POLY-SEED-REFORMULATION: the denominator-cleared inclusion is the
    // predicate. At unit weight it IS the quotient residual; on a rational pair
    // it is used only when both weight hulls are certified strictly positive
    // (otherwise the cleared zero set is not equivalent, so the quotient
    // residual is the sound fallback).
    // LP-W4-CERT-ATLAS: the weight-range fact is shared with the leaf's later
    // `seed_pair` query at the same node (an exact-node replay), and a decisive
    // ancestor's strictly-positive range is inherited.
    let cleared = !pair.unit_weight() && {
        let weights = atlas_query(
            FactKind::WeightRange,
            leaf,
            || {
                let (w1, w2) = pair.weights_interval(leaf);
                vec![w1, w2]
            },
            |fact| weight_certified_positive(fact[0]) && weight_certified_positive(fact[1]),
        );
        weight_certified_positive(weights[0]) && weight_certified_positive(weights[1])
    };
    // LP-WAVE2-E5-TRANSPLANT: the tightened device lives in the pair-system
    // module, which the established `#[path]` spine harnesses do not compile
    // (they build a partial `atlas` alias); the production crate resolves
    // `crate::atlas::pair_system` from atlas/mod.rs and compiles the tightened
    // arm, exactly as the LP-WAVE2-SIGMA-MIN precedent. The test build keeps
    // the landed single-shot enclosure, so every existing suite is byte
    // identical, and the new transplant suite drives the device directly.
    #[cfg(not(test))]
    let excludes = {
        let box_ = crate::atlas::pair_system::PairBox::new([leaf[0], leaf[1]], [leaf[2], leaf[3]]);
        crate::atlas::pair_system::pair_excludes_zero_tightened_residual(
            |cell| {
                let cell4 = [cell.p[0], cell.p[1], cell.q[0], cell.q[1]];
                if cleared {
                    pair.cleared_residual_interval(&cell4)
                } else {
                    pair.residual_interval(&cell4)
                }
            },
            &box_,
            crate::atlas::pair_system::SEED_PRUNE_SUBDIVISION_DEPTH,
        )
    };
    #[cfg(test)]
    let excludes = {
        let residual = if cleared {
            pair.cleared_residual_interval(leaf)
        } else {
            pair.residual_interval(leaf)
        };
        residual
            .iter()
            .any(|component| !iv_contains_zero(*component))
    };
    if excludes {
        Some(SeedSet {
            boundary: Vec::new(),
            critical: Vec::new(),
            census: SeedCensus {
                leaf_excluded_certified: 1,
                ..SeedCensus::default()
            },
        })
    } else {
        None
    }
}

/// LP-SEED-DOMAIN-WIRING / LP-SEED-LEAF-ACCOUNTING: seeds one pair over the
/// broad-phase's certified contact leaf boxes with FULL LEAF ACCOUNTING.
///
/// Runs the unchanged 2N2 seed attempt on every leaf box (the `ParamCell`
/// intervals are absolute pair parameters, so `seed_one` both receives and
/// returns ABSOLUTE `(u, v, s, t)` coordinates -- no affine map is applied).
/// There is NO early return: every consumed leaf ends in exactly one of the
/// three counted states
///
/// * `certified` -- the attempt produced a non-empty seed set
///   ([`LeafSeedCensus::seed_leaf_certified`]);
/// * `excluded` -- the attempt certified the leaf empty
///   ([`LeafSeedCensus::seed_leaf_excluded`], and
///   [`LeafSeedCensus::seed_leaf_excluded_certified`] when the empty verdict
///   carries the inclusion certificate);
/// * `refused` -- the attempt refused typed ([`LeafSeedCensus::seed_leaf_refused`]).
///
/// The pair is certified iff at least one leaf certified, and its seed set is
/// the UNION of the certified leaves' seed sets. This is the completeness fix
/// over "first certifying leaf wins": a pair whose contact curve has two
/// disjoint branches in two leaves must report BOTH branches, not whichever
/// leaf happens to be visited first.
///
/// When no leaf certifies and EVERY leaf was certified-empty, the pair is a
/// typed no-curve pair ([`SeedRefusal::NoContactCurve`]); otherwise it refuses
/// [`SeedRefusal::SeedDirectionUnresolved`]. An empty leaf slice refuses
/// without calling `seed_one` at all -- no direction runs.
///
/// The certificate is unchanged: Krawczyk remains the sole admission
/// certificate and the leaf boxes are the same certified de Casteljau boxes the
/// broad-phase already uses, so seeding on a sub-box is the same certificate
/// over a smaller domain. A pair the full-box search certified is re-certified
/// by at least one leaf containing its zero.
///
/// LP-W3-FACE-MEMO: the call installs one per-pair [`FaceMemo`] for its whole
/// duration, so adjacent leaves that meet along a codimension-1 hyperface
/// replay the identical face solve instead of recomputing it. The replayed
/// census is counted once per consuming leaf (`face_memo_hits`), the verdicts
/// are unchanged, and the memo is never shared across pairs.
// H-3 same-line opt-out: the typed refusal deliberately carries the leaf census
// (the packet's observability contract), so a refused pair still reports its
// consumed/excluded leaf classes; boxing it would move the public shape for a
// size lint.
#[allow(clippy::result_large_err)]
pub fn seed_pair_over_leaves(
    leaves: &[Box4],
    seed_one: impl FnMut(&Box4) -> Result<SeedSet, SeedFailure>,
) -> Result<(SeedSet, LeafSeedCensus), LeafSeedFailure> {
    // LP-TOPO-3-LEDGER: the production entry installs the per-pair component
    // ledger; the test build keeps the pre-packet path so the landed suites
    // stay byte-identical (the SIGMA-MIN / TOPO-1 harness-compat pattern). The
    // required suite drives the ledger explicitly through
    // [`seed_pair_over_leaves_with_ledger`].
    seed_pair_over_leaves_configured(leaves, seed_one, true, cfg!(not(test)))
}

/// LP-W4-CERT-ATLAS: [`seed_pair_over_leaves`] with the per-pair certificate
/// atlas explicitly enabled or disabled. The disabled arm is the cache-off
/// reference: the identical leaf loop and predicates with no fact reuse, so the
/// two arms agree on every verdict and differ only in the atlas counters.
#[allow(clippy::result_large_err)]
pub fn seed_pair_over_leaves_with_atlas(
    leaves: &[Box4],
    seed_one: impl FnMut(&Box4) -> Result<SeedSet, SeedFailure>,
    atlas_enabled: bool,
) -> Result<(SeedSet, LeafSeedCensus), LeafSeedFailure> {
    seed_pair_over_leaves_configured(leaves, seed_one, atlas_enabled, cfg!(not(test)))
}

/// LP-TOPO-3-LEDGER: [`seed_pair_over_leaves`] with the per-pair component
/// ledger explicitly enabled or disabled. The disabled arm is the ledger-off
/// reference: the identical leaf loop and verdicts, so the two arms agree on the
/// certified set and every landed census field and differ only in the ledger
/// counters. A pair the ledger marks unresolved keeps the landed dovetail path
/// (TOPO-5-SUBDIV is not wired here).
#[allow(clippy::result_large_err)]
pub fn seed_pair_over_leaves_with_ledger(
    leaves: &[Box4],
    seed_one: impl FnMut(&Box4) -> Result<SeedSet, SeedFailure>,
    ledger_enabled: bool,
) -> Result<(SeedSet, LeafSeedCensus), LeafSeedFailure> {
    seed_pair_over_leaves_configured(leaves, seed_one, true, ledger_enabled)
}

/// LP-TOPO-3-LEDGER / LP-W4-CERT-ATLAS: the shared leaf loop with the per-pair
/// shared-face memo, the unary-fact atlas and the union-find component ledger
/// each explicitly enabled or disabled.
#[allow(clippy::result_large_err)]
fn seed_pair_over_leaves_configured(
    leaves: &[Box4],
    mut seed_one: impl FnMut(&Box4) -> Result<SeedSet, SeedFailure>,
    atlas_enabled: bool,
    ledger_enabled: bool,
) -> Result<(SeedSet, LeafSeedCensus), LeafSeedFailure> {
    // LP-W3-FACE-MEMO: install the per-pair shared-face memo for the duration
    // of this candidate pair. Adjacent leaves that meet along a hyperface then
    // replay the stored face solve (the leaf attempt reaches the memo through
    // `seed_pair`, which is the only seed entry point the broad-phase wiring
    // calls). The guard restores any enclosing memo, so nested scopes and the
    // panic path stay correct.
    let _memo = install_face_memo();
    // LP-W4-CERT-ATLAS: install the per-pair unary-fact atlas for the same
    // duration. Every leaf attempt reaches it through the `normal_p`/`normal_q`
    // and `weights_interval` fact sources, so the shrinking-monotone facts are
    // computed at the highest node where they fire and inherited below. The
    // guard restores any enclosing atlas, so nested scopes stay correct.
    let _atlas = install_patch_atlas(atlas_enabled);
    // LP-TOPO-3-LEDGER: install the per-pair component ledger for the same
    // duration. Every leaf attempt reaches it through `seed_pair`'s boundary
    // observation (the only seed entry point the broad-phase wiring calls), so
    // the union-find over the certified face roots is built lazily from the
    // face solves the pipeline already runs. The guard restores any enclosing
    // ledger, so nested scopes and the panic path stay correct.
    let _ledger = if ledger_enabled {
        Some(install_component_ledger())
    } else {
        None
    };
    // LP-SEED-DIAG-2: arm the probe ledger for this candidate pair under
    // LOOK_TRACE, restoring any enclosing arm state at every exit. Without the
    // flag the ledger is never touched and the pair is byte-identical.
    let diag_armed = std::env::var_os("LOOK_TRACE").is_some();
    let previous_diag = if diag_armed {
        reset_seed_probe_diag();
        reset_gate_diag();
        SEED_PROBE_ARM_THREAD.with(|slot| slot.set(seed_probe_thread_id()));
        Some(SEED_PROBE_DIAG_ON.with(|slot| slot.replace(true)))
    } else {
        None
    };
    let mut census = LeafSeedCensus::default();
    let mut boundary: Vec<BoundarySeed> = Vec::new();
    let mut critical: Vec<CriticalSeed> = Vec::new();
    // LP-TANGENT-ROUTE-1 (V2): the FIRST leaf `Err`'s typed refusal. When no
    // leaf certifies it is the pair-level refusal, replacing the hardcoded
    // `SeedDirectionUnresolved` default that misdirected five rounds.
    let mut first_refusal: Option<SeedRefusal> = None;
    for (_leaf_ordinal, leaf) in leaves.iter().enumerate() {
        // LP-DIEHARD-DUMP-1: thread the leaf ordinal into the dump identity.
        #[cfg(not(test))]
        super::set_diehard_leaf(_leaf_ordinal as i64);
        census.seed_leaf_boxes += 1;
        match seed_one(leaf) {
            Ok(set) => {
                accumulate_seed_census(&mut census.seeds, &set.census);
                if set.boundary.is_empty() && set.critical.is_empty() {
                    census.seed_leaf_excluded += 1;
                    if set.census.leaf_excluded_certified > 0 {
                        census.seed_leaf_excluded_certified += 1;
                    }
                    continue;
                }
                census.seed_leaf_certified += 1;
                boundary.extend(set.boundary);
                critical.extend(set.critical);
            }
            Err(failure) => {
                accumulate_seed_census(&mut census.seeds, &failure.census);
                census.seed_leaf_refused += 1;
                // V2: the true leaf-code distribution (order-stable histogram).
                census.seed_codes.record(failure.refusal.code());
                if first_refusal.is_none() {
                    first_refusal = Some(failure.refusal);
                }
            }
        }
    }
    let atlas = patch_atlas_counters();
    census.atlas_hits = atlas.hits;
    census.atlas_misses = atlas.misses;
    census.atlas_inherits = atlas.inherits;
    // LP-TOPO-3-LEDGER: the extracted union-find shape and the completeness
    // invariant verdict, recorded before either terminal arm so a refused pair
    // keeps its ledger record too.
    let (ledger_classes, ledger_parity_violations) = component_ledger_summary();
    census.ledger_classes = ledger_classes;
    census.ledger_parity_violations = ledger_parity_violations;
    if census.seed_leaf_certified > 0 {
        if diag_armed {
            emit_seed_probe_diag("seed_certified");
        }
        if let Some(previous) = previous_diag {
            SEED_PROBE_DIAG_ON.with(|slot| slot.set(previous));
        }
        let union = SeedSet {
            boundary,
            critical,
            census: census.seeds,
        };
        return Ok((union, census));
    }
    // LP-TANGENT-ROUTE-1 (V2): an all-certified-empty pair keeps the
    // `NoContactCurve` precedence; otherwise the pair-level refusal is the
    // first leaf's TRUE typed code (never the hardcoded default). A leaf slice
    // with no refusing leaf and no certifying leaf is genuinely unresolved.
    let refusal = if census.seed_leaf_boxes > 0
        && census.seed_leaf_excluded_certified == census.seed_leaf_boxes
    {
        SeedRefusal::NoContactCurve
    } else {
        first_refusal.unwrap_or(SeedRefusal::SeedDirectionUnresolved)
    };
    if diag_armed {
        emit_seed_probe_diag(&format!("refused:{}", refusal.code()));
    }
    if let Some(previous) = previous_diag {
        SEED_PROBE_DIAG_ON.with(|slot| slot.set(previous));
    }
    Err(LeafSeedFailure { refusal, census })
}

/// Adds the fields of `source` into `target` componentwise.
fn accumulate_seed_census(target: &mut SeedCensus, source: &SeedCensus) {
    target.faces_solved += source.faces_solved;
    target.boundary_seeds += source.boundary_seeds;
    target.edge_corner_admitted += source.edge_corner_admitted;
    target.boundary_nontransverse += source.boundary_nontransverse;
    target.cells_loop_free_pruned += source.cells_loop_free_pruned;
    target.directions_tried += source.directions_tried;
    target.critical_seed_boxes_expanded += source.critical_seed_boxes_expanded;
    target.critical_seed_boxes_minors += source.critical_seed_boxes_minors;
    target.critical_seeds += source.critical_seeds;
    target.rank_floor_witnesses += source.rank_floor_witnesses;
    target.leaf_excluded_certified += source.leaf_excluded_certified;
    target.face_newton_proposals += source.face_newton_proposals;
    target.face_newton_converged += source.face_newton_converged;
    target.face_newton_containment_failed += source.face_newton_containment_failed;
    target.face_interval_nodes += source.face_interval_nodes;
    target.face_interval_capped += source.face_interval_capped;
    target.regularity_consults += source.regularity_consults;
    target.regularity_certified += source.regularity_certified;
    target.face_nodes_pruned_certified += source.face_nodes_pruned_certified;
    target.face_nodes_dropped_at_floor += source.face_nodes_dropped_at_floor;
    target.nlt_consults += source.nlt_consults;
    target.nlt_passed += source.nlt_passed;
    target.boundary_roots_certified += source.boundary_roots_certified;
    target.a3_absence_exits += source.a3_absence_exits;
    target.contraction_steps += source.contraction_steps;
    target.contraction_excluded += source.contraction_excluded;
    target.contraction_tightened += source.contraction_tightened;
    target.radius_selected_hits += source.radius_selected_hits;
    target.radius_ladder_spins += source.radius_ladder_spins;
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
    target.subdiv_gate_calls += source.subdiv_gate_calls;
    target.subdiv_children += source.subdiv_children;
    target.subdiv_subdivisions += source.subdiv_subdivisions;
    target.subdiv_depth_ceiling += source.subdiv_depth_ceiling;
    target.subdiv_child_ceiling += source.subdiv_child_ceiling;
    target.subdiv_split_shifts += source.subdiv_split_shifts;
    target.subdiv_resolved += source.subdiv_resolved;
    target.subdiv_certified_empty += source.subdiv_certified_empty;
    target.subdiv_unfinished += source.subdiv_unfinished;
    target.gate_nodes += source.gate_nodes;
    target.gate_empty_leaves += source.gate_empty_leaves;
    target.gate_trace_leaves += source.gate_trace_leaves;
    target.gate_residual_leaves += source.gate_residual_leaves;
    target.gate_face_solves += source.gate_face_solves;
    target.gate_face_cache_hits += source.gate_face_cache_hits;
    target.fold_route_attempts += source.fold_route_attempts;
    target.fold_route_certified += source.fold_route_certified;
    target.fold_route_refused += source.fold_route_refused;
    target.fold_route_split_depth = target
        .fold_route_split_depth
        .max(source.fold_route_split_depth);
    target.fold_propose_attempts += source.fold_propose_attempts;
    target.fold_propose_converged += source.fold_propose_converged;
    target.fold_propose_stagnation_fallbacks += source.fold_propose_stagnation_fallbacks;
    target.split_route_attempts += source.split_route_attempts;
    target.split_route_certified += source.split_route_certified;
    target.split_route_refused += source.split_route_refused;
    target.split_route_max_depth = target
        .split_route_max_depth
        .max(source.split_route_max_depth);
    target.split_children_seeded += source.split_children_seeded;
    target.trace_seed_attempts += source.trace_seed_attempts;
    target.trace_seed_certified += source.trace_seed_certified;
    target.trace_exit_seeds += source.trace_exit_seeds;
    target.trace_exit_unresolved += source.trace_exit_unresolved;
    target.exit_seal_reasons.add_from(&source.exit_seal_reasons);
    target.gate_max_depth = target.gate_max_depth.max(source.gate_max_depth);
    target.gate_smallest_width_bits = min_width_bits(
        target.gate_smallest_width_bits,
        f64::from_bits(source.gate_smallest_width_bits),
    );
    target.gate_dodge_candidates += source.gate_dodge_candidates;
    target.gate_dodge_rounds += source.gate_dodge_rounds;
    target.gate_dodge_budget_refusals += source.gate_dodge_budget_refusals;
    target.gate_dodge_accepted_index = source.gate_dodge_accepted_index;
    target.gate_totality_records += source.gate_totality_records;
    target.gate_totality_violations += source.gate_totality_violations;
    target.timers.face_us += source.timers.face_us;
    target.timers.dovetail_us += source.timers.dovetail_us;
    target.timers.contraction_us += source.timers.contraction_us;
    target.timers.krawczyk_us += source.timers.krawczyk_us;
    target.timers.newton_us += source.timers.newton_us;
    target.timers.prune_us += source.timers.prune_us;
    target.timers.hull_us += source.timers.hull_us;
    target.e4_newton_proposals += source.e4_newton_proposals;
    target.e4_newton_converged += source.e4_newton_converged;
    let merged_basin =
        f64::from_bits(target.e4_proposal_basin).max(f64::from_bits(source.e4_proposal_basin));
    target.e4_proposal_basin = merged_basin.to_bits();
    target.fold_leaves += source.fold_leaves;
    target.p2_pairings += source.p2_pairings;
    target.edge_exclusions += source.edge_exclusions;
    target.t3a_assertions += source.t3a_assertions;
    target.graph_vertices += source.graph_vertices;
    target.graph_dangling += source.graph_dangling;
    target.gate_residual_edge_meets_z += source.gate_residual_edge_meets_z;
    target.fold_direction_attempts += source.fold_direction_attempts;
    target.fold_direction_coordinate_certified += source.fold_direction_coordinate_certified;
    target.fold_direction_tangent_certified += source.fold_direction_tangent_certified;
    target.fold_direction_exhausted += source.fold_direction_exhausted;
    // TOPO-GATE-BUDGETS: the computed budget is a per-pair fact; the merge keeps
    // the first active record (all leaves of one pair share the adapter net).
    if target.gate_budget_r_star_bits == 0 && source.gate_budget_r_star_bits != 0 {
        target.gate_budget_r_star_bits = source.gate_budget_r_star_bits;
        target.gate_budget_depth_ceiling = source.gate_budget_depth_ceiling;
        target.gate_budget_node_ceiling = source.gate_budget_node_ceiling;
    }
    target.gate_budget_min_refusal_width_bits = min_width_bits(
        target.gate_budget_min_refusal_width_bits,
        f64::from_bits(source.gate_budget_min_refusal_width_bits),
    );
    target.e4_newton_proposals_bypass += source.e4_newton_proposals_bypass;
    target.e4_newton_proposals_rleaf += source.e4_newton_proposals_rleaf;
}

// ---------------------------------------------------------------------------
// LP-TOPO-3-LEDGER -- the union-find component ledger over certified face
// roots.
// ---------------------------------------------------------------------------

/// LP-TOPO-3-LEDGER: one leaf's additive contribution to the ledger counters.
#[derive(Debug, Clone, Copy, Default)]
struct LedgerDelta {
    accounted: usize,
    vertices: usize,
    arcs: usize,
    tentative: usize,
    unresolved: usize,
}

/// LP-TOPO-3-LEDGER: the loud typed refusal of the component ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedgerRefusal {
    /// The completeness invariant (the global Lemma-4 parity): a certified face
    /// root's incident-leaf count is neither its interior multiplicity nor its
    /// outer-boundary multiplicity. A root on a face shared with an excluded box
    /// fires this too (that would contradict the exclusion certificate). Never a
    /// silent skip.
    ParityViolation {
        /// The offending union-find vertex.
        vertex: usize,
        /// The observed incident-leaf count.
        incident: usize,
        /// The expected count from the codimension and the outer-boundary flag.
        expected: usize,
    },
}

impl LedgerRefusal {
    /// The stable machine slug of this refusal.
    pub fn code(&self) -> &'static str {
        match self {
            LedgerRefusal::ParityViolation { .. } => "parity_violation",
        }
    }
}

/// LP-TOPO-3-LEDGER: the identity of one certified face root: the hyperface
/// axis, the bitwise fixed coordinate and the bitwise free box. Two face solves
/// that agree on this triple are the SAME root (the FACE-MEMO purity contract),
/// so the key IS the lazy adjacency relation -- no eager leaf graph is built.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RootKey {
    axis: usize,
    fixed: u64,
    free: [u64; 6],
}

impl RootKey {
    /// The key of one certified boundary seed.
    fn of(seed: &BoundarySeed) -> RootKey {
        let axis = seed.face / 2;
        let mut free = [0u64; 6];
        let mut slot = 0usize;
        for a in 0..4 {
            if a == axis {
                continue;
            }
            free[slot * 2] = seed.domain[a][0].to_bits();
            free[slot * 2 + 1] = seed.domain[a][1].to_bits();
            slot += 1;
        }
        RootKey {
            axis,
            fixed: seed.domain[axis][0].to_bits(),
            free,
        }
    }
}

/// LP-TOPO-LOCAL-E (LEDGER-2): the coverage-aware component state (theory §5
/// A4). Only [`ComponentState::Complete`] justifies retirement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentState {
    /// `I(c) = Q(c)`, parity holds and `U(c) = 0`: the class may retire.
    Complete,
    /// Parity holding but an incident region is still non-terminal: coverage is
    /// incomplete, so the class is NOT a violation and never retires.
    Tentative,
    /// `I(c) > Q(c)`, or `U(c) = 0` and parity fails.
    Violation,
}

/// LP-TOPO-3-LEDGER: the union-find component ledger over one pair's certified
/// face roots.
///
/// Vertices are certified face roots keyed by [`RootKey`]; a `b = 2` leaf adds
/// ONE edge between the two roots its arc joins; classes are the connected
/// components (one seed per class). The component graph has maximum degree two,
/// so cycles are simply classes with no boundary vertex and need no special
/// closing step.
///
/// The ledger is installed per-pair (the FACE-MEMO RAII pattern) and is purely
/// additive: it never changes a verdict, only the counters and the loud
/// completeness refusal of [`ComponentLedger::finish`].
#[derive(Debug, Default, Clone)]
pub struct ComponentLedger {
    keys: Vec<RootKey>,
    index: HashMap<RootKey, usize>,
    domains: Vec<Box4>,
    parent: Vec<usize>,
    rank: Vec<usize>,
    populated: Vec<bool>,
    incident: Vec<usize>,
    codim: Vec<usize>,
    outer: Vec<bool>,
    /// LP-TOPO-LOCAL-E (LEDGER-2): `U(c)`, the number of incident regions not
    /// yet terminal, per union-find class root. A class with `U(c) > 0` can
    /// never be a genuine parity violation.
    unresolved: Vec<usize>,
    arcs: usize,
}

impl ComponentLedger {
    /// A fresh empty ledger.
    pub fn new() -> ComponentLedger {
        ComponentLedger::default()
    }

    /// LP-TOPO-3-LEDGER: records one certified face root directly and returns
    /// its vertex id. This is the direct driver the required suite uses; the
    /// production path reaches the same observation through the per-pair
    /// thread-local installed by `seed_pair_over_leaves`.
    pub fn add_root(&mut self, seed: &BoundarySeed, cell: &Box4) -> usize {
        self.observe_root(seed, cell).0
    }

    /// LP-TOPO-3-LEDGER: adds the b=2 arc joining two vertices and returns
    /// whether it merged into an already-populated class (the accounted win).
    pub fn add_arc(&mut self, p: usize, q: usize) -> bool {
        let accounted = self.is_populated(p) || self.is_populated(q);
        let root = self.union(p, q);
        self.populated[root] = true;
        self.arcs += 1;
        accounted
    }

    /// LP-TOPO-3-LEDGER: records an unresolved (b>=4) leaf touching the given
    /// vertices, marking their classes tentative.
    pub fn mark_unresolved(&mut self, roots: &[usize]) {
        for &id in roots {
            let root = self.find(id);
            self.populated[root] = true;
            // LEDGER-2: a non-terminal incident region increments `U(c)`.
            self.unresolved[root] += 1;
        }
    }

    /// LP-TOPO-3-LEDGER: records one leaf's boundary outcome directly (the
    /// direct driver; the production path calls the same observation through
    /// `ledger_observe_leaf`).
    pub fn observe_leaf(&mut self, cell: &Box4, boundary: &BoundaryOutcome) {
        let _ = self.observe_boundary(cell, boundary);
    }

    /// Path-compressing union-find root.
    fn find(&mut self, x: usize) -> usize {
        let mut root = x;
        while self.parent[root] != root {
            root = self.parent[root];
        }
        let mut cursor = x;
        while self.parent[cursor] != cursor {
            let next = self.parent[cursor];
            self.parent[cursor] = root;
            cursor = next;
        }
        root
    }

    /// Union by rank; returns the surviving class root.
    fn union(&mut self, a: usize, b: usize) -> usize {
        let mut ra = self.find(a);
        let mut rb = self.find(b);
        if ra == rb {
            return ra;
        }
        if self.rank[ra] < self.rank[rb] {
            std::mem::swap(&mut ra, &mut rb);
        }
        self.parent[rb] = ra;
        // LEDGER-2: the merged class inherits the non-terminal count `U(c)`.
        self.unresolved[ra] += self.unresolved[rb];
        if self.rank[ra] == self.rank[rb] {
            self.rank[ra] += 1;
        }
        ra
    }

    fn is_populated(&mut self, id: usize) -> bool {
        let root = self.find(id);
        self.populated[root]
    }

    /// Records one certified face root and returns `(vertex, created)`. The
    /// exact-key lookup is the lazy adjacency relation; the overlap scan is the
    /// codim-2+ dedupe (a root on an edge is emitted by two face solves as two
    /// candidate vertices, merged by box overlap on the shared edge).
    fn observe_root(&mut self, seed: &BoundarySeed, cell: &Box4) -> (usize, bool) {
        let key = RootKey::of(seed);
        let mut touched = 0usize;
        let mut outer = false;
        for axis in 0..4 {
            if let Some((_side, fixed)) = face_of_interval(cell, axis, &seed.domain) {
                touched += 1;
                if fixed == 0.0 || fixed == 1.0 {
                    outer = true;
                }
            }
        }
        let codim = touched.max(1);
        if let Some(&id) = self.index.get(&key) {
            self.incident[id] += 1;
            self.codim[id] = self.codim[id].max(codim);
            self.outer[id] |= outer;
            return (id, false);
        }
        for (id, domain) in self.domains.iter().enumerate() {
            if enclosures_intersect(domain, &seed.domain) {
                self.incident[id] += 1;
                self.codim[id] = self.codim[id].max(codim);
                self.outer[id] |= outer;
                self.index.insert(key, id);
                return (id, false);
            }
        }
        let id = self.keys.len();
        self.keys.push(key);
        self.index.insert(key, id);
        self.domains.push(seed.domain);
        self.parent.push(id);
        self.rank.push(0);
        self.populated.push(false);
        self.incident.push(1);
        self.codim.push(codim);
        self.outer.push(outer);
        self.unresolved.push(0);
        (id, true)
    }

    /// Observes one leaf's boundary outcome: its certified roots, its gate-
    /// consulted boundary count `b`, and whether it is unresolved.
    fn observe_boundary(&mut self, cell: &Box4, boundary: &BoundaryOutcome) -> LedgerDelta {
        let mut delta = LedgerDelta::default();
        let mut roots: Vec<usize> = Vec::with_capacity(boundary.seeds.len());
        for seed in &boundary.seeds {
            let (id, created) = self.observe_root(seed, cell);
            if created {
                delta.vertices += 1;
            }
            roots.push(id);
        }
        match boundary.boundary_roots_certified {
            // b = 0: the landed certified-empty exit; no exclusion arm needed.
            0 => {}
            // b = 2: ONE union-find edge (p, q) -- the whole arc event.
            2 if roots.len() >= 2 => {
                delta.arcs += 1;
                let accounted = self.is_populated(roots[0]) || self.is_populated(roots[1]);
                let root = self.union(roots[0], roots[1]);
                self.populated[root] = true;
                if accounted {
                    delta.accounted += 1;
                }
            }
            // b = 2 with the two roots deduped to one (an edge/corner root
            // counted by two face solves): a closed loop based at that vertex,
            // so the class is populated with no edge.
            2 if roots.len() == 1 => {
                let root = self.find(roots[0]);
                self.populated[root] = true;
            }
            // b >= 4: routed to the seed-local subdivision backstop (until
            // TOPO-5-SUBDIV lands the leaf keeps the landed dovetail path); the
            // ledger records it as unresolved and marks its classes tentative.
            _ => {
                delta.unresolved += 1;
                delta.tentative += 1;
                for &id in &roots {
                    let root = self.find(id);
                    self.populated[root] = true;
                    // LEDGER-2: the b >= 4 leaf is a non-terminal incident
                    // region, so every class it touches gains one `U(c)`.
                    self.unresolved[root] += 1;
                }
            }
        }
        self.arcs += delta.arcs;
        delta
    }

    /// The number of connected components (classes) over the certified roots.
    pub fn class_count(&mut self) -> usize {
        let mut classes = BTreeSet::new();
        for id in 0..self.keys.len() {
            classes.insert(self.find(id));
        }
        classes.len()
    }

    /// The number of union-find vertices (certified face roots).
    pub fn vertex_count(&self) -> usize {
        self.keys.len()
    }

    /// The number of arcs (b = 2 edges) the ledger added.
    pub fn arc_count(&self) -> usize {
        self.arcs
    }

    /// The number of tentative classes (classes touching an unresolved leaf).
    pub fn tentative_classes(&mut self) -> usize {
        let mut classes = BTreeSet::new();
        for id in 0..self.keys.len() {
            let root = self.find(id);
            if self.unresolved[root] > 0 {
                classes.insert(root);
            }
        }
        classes.len()
    }

    /// LEDGER-2: the quota `Q(c)` of boundary incidences of one class root.
    fn class_quota(&self, root: usize) -> usize {
        if self.outer[root] {
            1usize << (self.codim[root] - 1)
        } else {
            1usize << self.codim[root]
        }
    }

    /// LEDGER-2: `U(c)`, the incident non-terminal regions of the class of
    /// `id`.
    pub fn unresolved_incidents(&mut self, id: usize) -> usize {
        let root = self.find(id);
        self.unresolved[root]
    }

    /// LEDGER-2: the coverage-aware state of the class of `id`. Only
    /// [`ComponentState::Complete`] justifies retirement; a Tentative class is
    /// not a violation (theory Proposition 5.2).
    pub fn state_of(&mut self, id: usize) -> ComponentState {
        let root = self.find(id);
        let quota = self.class_quota(root);
        let incident = self.incident[root];
        if incident > quota {
            return ComponentState::Violation;
        }
        if self.unresolved[root] == 0 {
            if incident == quota {
                ComponentState::Complete
            } else {
                ComponentState::Violation
            }
        } else {
            ComponentState::Tentative
        }
    }

    /// The completeness invariant (the global Lemma-4 parity), now
    /// COVERAGE-AWARE (LEDGER-2): a class refuses only when it is a
    /// [`ComponentState::Violation`] -- `I(c) > Q(c)`, or `U(c) = 0` with a
    /// failing parity. A parity failure with `U(c) > 0` is Tentative and is NOT
    /// refused: a non-terminal incident region may still contribute the pair of
    /// incidences that restores parity (theory Proposition 5.2). Never a silent
    /// skip.
    pub fn finish(&mut self) -> Result<(), LedgerRefusal> {
        for id in 0..self.keys.len() {
            let root = self.find(id);
            if self.state_of(id) == ComponentState::Violation {
                return Err(LedgerRefusal::ParityViolation {
                    vertex: id,
                    incident: self.incident[root],
                    expected: self.class_quota(root),
                });
            }
        }
        Ok(())
    }
}

thread_local! {
    /// LP-TOPO-3-LEDGER: the component ledger active for the current
    /// [`seed_pair_over_leaves`] call on this thread. `None` outside such a
    /// call, so a bare [`seed_pair`] is byte-identical to the pre-packet path.
    static ACTIVE_COMPONENT_LEDGER: RefCell<Option<ComponentLedger>> =
        const { RefCell::new(None) };
}

/// LP-TOPO-3-LEDGER: restores the active ledger when the scoping call leaves
/// (including on unwind).
struct ComponentLedgerGuard(Option<ComponentLedger>);

impl Drop for ComponentLedgerGuard {
    fn drop(&mut self) {
        let previous = self.0.take();
        ACTIVE_COMPONENT_LEDGER.with(|slot| {
            *slot.borrow_mut() = previous;
        });
    }
}

/// LP-TOPO-3-LEDGER: installs a fresh per-pair ledger, saving and later
/// restoring any enclosing one so nested scopes stay correct.
fn install_component_ledger() -> ComponentLedgerGuard {
    let previous =
        ACTIVE_COMPONENT_LEDGER.with(|slot| slot.borrow_mut().replace(ComponentLedger::new()));
    ComponentLedgerGuard(previous)
}

/// LP-TOPO-3-LEDGER: observes one leaf's boundary outcome through the active
/// ledger; a no-op (zero delta) when no ledger is installed.
fn ledger_observe_leaf(cell: &Box4, boundary: &BoundaryOutcome) -> LedgerDelta {
    ACTIVE_COMPONENT_LEDGER.with(|slot| match slot.borrow_mut().as_mut() {
        Some(ledger) => ledger.observe_boundary(cell, boundary),
        None => LedgerDelta::default(),
    })
}

/// LP-TOPO-3-LEDGER: the active ledger's `(class_count, parity_violation)` at
/// pair completion.
fn component_ledger_summary() -> (usize, usize) {
    ACTIVE_COMPONENT_LEDGER.with(|slot| {
        let mut borrow = slot.borrow_mut();
        match borrow.as_mut() {
            Some(ledger) => {
                let classes = ledger.class_count();
                let parity = match ledger.finish() {
                    Ok(()) => 0,
                    Err(_) => 1,
                };
                (classes, parity)
            }
            None => (0, 0),
        }
    })
}

// ---------------------------------------------------------------------------
// LP-TOPO-5-SUBDIV -- bounded seed-local subdivision feeding the ledger.
// ---------------------------------------------------------------------------

/// LP-TOPO-5-SUBDIV: the depth ceiling of the seed-local subdivision recursion.
/// A box still `Subdivide` (or gate-unresolved) at this depth is a typed
/// UNFINISHED event handed to the landed dovetail; the recursion wraps the
/// dovetail, it never edits it. TOPO-GATE-BUDGETS raised the landed fixed `6`
/// to the hard absolute [`GATE_BUDGET_MAX_DEPTH`] so the enclosing recursion
/// can reach the computed certificate depth (spec section 7.4: the hard pairs'
/// `r*` implies depths of ~35-52); the per-pair computed bound is applied by
/// [`RecursiveGateParams`], this is the envelope.
pub const SCT_SEED_SUBDIV_MAX_DEPTH: u32 = GATE_BUDGET_MAX_DEPTH;

/// LP-TOPO-5-SUBDIV: the child-count ceiling of the seed-local subdivision
/// recursion: the total number of child boxes the recursion may gate. An
/// exhausted budget is a typed UNFINISHED event feeding the dovetail, never a
/// hang (the `multi_contour_sections` no-ceiling disease is the named
/// anti-pattern). TOPO-GATE-BUDGETS rescaled the landed `16` to the hard
/// absolute [`GATE_BUDGET_MAX_NODES`].
pub const SCT_SEED_SUBDIV_MAX_CHILDREN: usize = GATE_BUDGET_MAX_NODES;

/// LP-TOPO-5-SUBDIV: the B4 gate verdict the seed-local subdivision recursion
/// consumes on one box. It mirrors `tangent_cone::SctVerdict` so the recursion
/// compiles in every profile (the gate leaf is production-only) and the
/// required suite can drive the recursion directly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeedGateVerdict {
    /// `k = 0`: a certified no-curve box.
    NoCurve,
    /// `k = 1`: a single-component arc with `boundary_roots` endpoints.
    TraceReady {
        /// The certified transverse boundary-root count.
        boundary_roots: usize,
    },
    /// The gate signalled subdivision.
    Subdivide,
    /// The gate's own budget exhausted before the box resolved.
    Unresolved,
}

/// LP-TOPO-5-SUBDIV: the typed outcome of the seed-local subdivision recursion
/// on one defective leaf.
#[derive(Debug, Clone, PartialEq)]
pub enum SeedSubdivOutcome {
    /// Every gated sub-leaf certified no-curve: the leaf is certified empty
    /// (the landed certified-empty channel).
    CertifiedEmpty,
    /// At least one gated sub-leaf certified a single transverse arc and none
    /// was left unfinished: the recursion resolved without the dovetail. The
    /// resolving children's certified boundary outcomes feed the ledger.
    Resolved {
        /// The resolving children and their certified boundary outcomes.
        boundaries: Vec<(Box4, BoundaryOutcome)>,
    },
    /// The recursion budget (depth or child-count ceiling) was exhausted before
    /// every sub-leaf resolved: the typed UNFINISHED event feeding the landed
    /// dovetail. Completeness unchanged (children cover the parent, Lemma 7).
    Unfinished,
    /// FIRST-1: the per-chain first-order budget exited before the box resolved
    /// because the certification margin stopped improving (or a node/width
    /// ceiling fired). This is a BUDGET statement, never a topology verdict:
    /// stagnation does not imply tangency. The leaf falls through to the
    /// byte-identical dovetail exactly as [`SeedSubdivOutcome::Unfinished`] does.
    FirstOrderUnresolved,
}

/// LP-TOPO-5-SUBDIV: the seed-local subdivision recursion budget census. A
/// bounded census by construction: the child-count ceiling caps every counter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SeedSubdivCensus {
    /// The gate consultations performed by the recursion.
    pub gate_calls: usize,
    /// The child boxes gated.
    pub children: usize,
    /// The boxes split into two children.
    pub subdivisions: usize,
    /// The branches stopped at the depth ceiling.
    pub depth_ceiling: usize,
    /// The branches stopped at the child-count ceiling.
    pub child_ceiling: usize,
    /// The split planes shifted to 3/8 or 5/8 off a straddling certified root.
    pub split_shifts: usize,
    /// The sub-leaves that resolved `k = 1` (trace-ready).
    pub resolved: usize,
    /// The sub-leaves that certified no-curve (`k = 0`).
    pub certified_empty: usize,
    /// The sub-leaves left unresolved (gate exhaustion or a ceiling).
    pub unfinished: usize,
    /// FIRST-1: the per-chain first-order margin exits (μ stopped improving).
    pub first_order_unresolved: usize,
    /// FIRST-1: the per-chain first-order budget consultations performed.
    pub first_order_consults: usize,
    /// FIRST-1: the branches stopped by the per-chain node ceiling `N_max`.
    pub node_ceiling: usize,
    /// FIRST-1: the branches stopped by the box-width floor `h_min`.
    pub width_ceiling: usize,
}

/// The canonical widest axis of a 4-box, ties resolving to the lowest index
/// (the landed `split_box4` rule).
fn widest_axis4(domain: &Box4) -> usize {
    let mut axis = 0usize;
    let mut best = domain[0][1] - domain[0][0];
    for index in 1..4 {
        let width = domain[index][1] - domain[index][0];
        if width > best {
            best = width;
            axis = index;
        }
    }
    axis
}

/// FIRST-1: the widest side of a 4-box (the chain's width for the `h_min`
/// floor).
fn box_width4(domain: &Box4) -> f64 {
    let axis = widest_axis4(domain);
    domain[axis][1] - domain[axis][0]
}

/// The two children of `domain` cut at `cut` along `axis`.
fn split_axis(domain: &Box4, axis: usize, cut: f64) -> (Box4, Box4) {
    let mut low = *domain;
    let mut high = *domain;
    low[axis] = [domain[axis][0], cut];
    high[axis] = [cut, domain[axis][1]];
    (low, high)
}

/// Whether the certified root box is strictly cut by the plane `x_axis = cut`
/// (the codim-2 straddle the split shift dodges).
fn root_straddles(root: &Box4, axis: usize, cut: f64) -> bool {
    root[axis][0] < cut && cut < root[axis][1]
}

/// LP-TOPO-5-SUBDIV: the canonical widest-axis dyadic split of a box, shifted
/// off any certified root box that would straddle the new split plane.
///
/// The split axis is the canonical widest axis (ties to the lowest index) and
/// the split fraction is 1/2; when a certified root box straddles the midpoint
/// the split shifts to 3/8 or 5/8, whichever keeps every root box whole. This
/// keeps `FaceKey` bitwise-stable while dodging codim-2 roots. Returns the low
/// child, the high child and whether the split was shifted.
pub fn shifted_split(domain: &Box4, roots: &[Box4]) -> (Box4, Box4, bool) {
    let axis = widest_axis4(domain);
    let (lo, hi) = (domain[axis][0], domain[axis][1]);
    let midpoint = iv_mid(domain[axis]);
    if !roots
        .iter()
        .any(|root| root_straddles(root, axis, midpoint))
    {
        let (low, high) = split_axis(domain, axis, midpoint);
        return (low, high, false);
    }
    for cut in [lo + 0.375 * (hi - lo), lo + 0.625 * (hi - lo)] {
        if !roots.iter().any(|root| root_straddles(root, axis, cut)) {
            let (low, high) = split_axis(domain, axis, cut);
            return (low, high, true);
        }
    }
    let (low, high) = split_axis(domain, axis, midpoint);
    (low, high, false)
}

// ---------------------------------------------------------------------------
// LP-TOPO-LOCAL-C -- spatial retirement and the Dovetail(U) domain.
//
// The seed-local subdivision recursion partitions a consumed leaf into
// `L = E ∪ T ∪ U`: E certified no-curve, T certified trace-ready (its certified
// boundary roots are the context), U unfinished. The landed wiring re-searched
// the WHOLE parent whenever the recursion was not fully certified-empty; this
// packet carries the partition explicitly and hands the direction dovetail ONLY
// U. E is never re-searched and T is never re-searched.
//
// H2 (node-aligned retirement): every retirement key is a node of the canonical
// subdivision tree, `NodeKey = (depth, Morton index)`; a leaf-cover leaf is the
// root of its own tree. A region that is not a tree node is never retired
// (Remark 3.5: partial retirement breaks monotonicity).
//
// H3 (the ≺-commit): the dovetail is the pure map Φ over the work items
// (direction × node). ≺ is the depth-major order `(depth, Morton index,
// direction)`; Φ is pure, so any out-of-order completion schedule commits the
// same prefix. Work-stealing that commits in completion order would violate H3
// (Remark 3.7); the streaming Flusher below commits strictly in ≺ order.
// ---------------------------------------------------------------------------

/// LP-TOPO-LOCAL-C (H2): the identity of one node of the canonical subdivision
/// tree. `depth` is the distance from the tree root; `morton` is the child-index
/// bit path (`bit d-1` is the low/high choice taken at level `d`). A leaf-cover
/// leaf is the root of its own tree, [`NodeKey::root`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeKey {
    /// The root distance (0 at a leaf-cover root).
    pub depth: u32,
    /// The Morton child-index bit path within the tree.
    pub morton: u64,
}

impl NodeKey {
    /// The root of a fresh subdivision tree (an SSI leaf-cover leaf).
    pub fn root() -> Self {
        NodeKey {
            depth: 0,
            morton: 0,
        }
    }

    /// The low (`high = false`) or high (`high = true`) child node of `self`.
    pub fn child(self, high: bool) -> Self {
        NodeKey {
            depth: self.depth + 1,
            morton: (self.morton << 1) | u64::from(high),
        }
    }
}

/// LP-TOPO-LOCAL-C: the explicit subdivision partition `L = E ∪ T ∪ U` of one
/// recursion-consumed leaf. Every entry is a tree node ([`NodeKey`]), so
/// retirement is node-aligned (H2). `empty` is E, `resolved` is T (its certified
/// boundary roots are the context), and `unfinished` is U -- the ONLY set the
/// direction dovetail may receive.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SeedSubdivPartition {
    /// E: the nodes the gate certified no-curve.
    pub empty: Vec<(NodeKey, Box4)>,
    /// T: the nodes the gate certified trace-ready (their certified roots).
    pub resolved: Vec<(NodeKey, Box4)>,
    /// U: the nodes the recursion left unfinished (gate exhaustion or a ceiling).
    pub unfinished: Vec<(NodeKey, Box4)>,
}

/// LP-TOPO-LOCAL-C (H2): the dovetail's restricted domain under the Dovetail(U)
/// model: the Unfinished nodes (the only leaves the dovetail receives, in
/// canonical tree order) and the retired E ∪ T nodes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DovetailDomain {
    /// The Unfinished nodes handed to the dovetail, in canonical tree order.
    pub leaves: Vec<(NodeKey, Box4)>,
    /// The retired E ∪ T node count.
    pub retired: usize,
    /// The retired E ∪ T node keys (the H2 tree-node audit witnesses).
    pub retired_nodes: Vec<NodeKey>,
}

/// LP-TOPO-LOCAL-C (H2): the retirement rule. From a consumed leaf's partition,
/// return the Dovetail(U) domain: the Unfinished nodes sorted by `NodeKey`
/// (depth, then Morton index), and the E ∪ T nodes retired. Never derives a
/// region that is not a tree node, and never re-searches E or T.
pub fn dovetail_domain(partition: &SeedSubdivPartition) -> DovetailDomain {
    let mut leaves = partition.unfinished.clone();
    leaves.sort_by_key(|(node, _)| (node.depth, node.morton));
    let mut retired_nodes: Vec<NodeKey> = partition
        .empty
        .iter()
        .chain(partition.resolved.iter())
        .map(|(node, _)| *node)
        .collect();
    retired_nodes.sort();
    DovetailDomain {
        leaves,
        retired: retired_nodes.len(),
        retired_nodes,
    }
}

/// LP-TOPO-LOCAL-C (H3): one dovetail work item, a direction on a domain node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DovetailWork {
    /// The tree node the direction is solved on.
    pub node: NodeKey,
    /// The index into `dovetail_directions()`.
    pub direction: usize,
}

/// LP-TOPO-LOCAL-C (H3): the ≺ order key `(depth, Morton index, direction)`.
/// Depth is primary (depth-major); within one node the directions keep the
/// landed canonical order.
pub fn dovetail_order_key(work: &DovetailWork) -> (u32, u64, usize) {
    (work.node.depth, work.node.morton, work.direction)
}

/// LP-TOPO-LOCAL-C (H3): the strict ≺ order over dovetail work items.
pub fn dovetail_precedes(a: &DovetailWork, b: &DovetailWork) -> bool {
    dovetail_order_key(a) < dovetail_order_key(b)
}

/// LP-TOPO-LOCAL-C (H3): the workload of a Dovetail(U) domain: every direction
/// on every Unfinished node, in the canonical `dovetail_directions()` order.
pub fn dovetail_workload(domain: &DovetailDomain) -> Vec<DovetailWork> {
    let direction_count = dovetail_directions().len();
    let mut work = Vec::new();
    for (node, _) in &domain.leaves {
        for direction in 0..direction_count {
            work.push(DovetailWork {
                node: *node,
                direction,
            });
        }
    }
    work
}

/// LP-TOPO-LOCAL-C (H3): the ≺-committed dovetail prefix. `seed` is the first
/// certified seed in ≺ order (None if Φ exhausted the workload), `examined` is
/// the number of work items committed before the walk stopped.
#[derive(Debug, Clone, PartialEq)]
pub struct DovetailCommit<T> {
    /// The first certified seed in ≺ order, with its work item.
    pub seed: Option<(DovetailWork, T)>,
    /// The number of work items committed before the walk stopped.
    pub examined: usize,
}

/// LP-TOPO-LOCAL-C (H3): the Dovetail(B) ≺-commit. Φ is pure, so the walk
/// visits the work items in ≺ order and stops at the first seed -- exactly the
/// landed early-exit-on-first-seed rule, now well defined across a multi-node
/// domain.
pub fn dovetail_commit<T, F>(work: &[DovetailWork], mut phi: F) -> DovetailCommit<T>
where
    F: FnMut(&DovetailWork) -> Option<T>,
{
    let mut order: Vec<usize> = (0..work.len()).collect();
    order.sort_by(|&i, &j| dovetail_order_key(&work[i]).cmp(&dovetail_order_key(&work[j])));
    for (examined, &index) in order.iter().enumerate() {
        if let Some(seed) = phi(&work[index]) {
            return DovetailCommit {
                seed: Some((work[index], seed)),
                examined: examined + 1,
            };
        }
    }
    DovetailCommit {
        seed: None,
        examined: order.len(),
    }
}

/// LP-TOPO-LOCAL-C (H3 / Remark 3.7): the same ≺-commit driven by an
/// out-of-order completion schedule. Each worker completes a work item and the
/// result is parked by its ≺ rank; the committed prefix is flushed strictly in
/// ≺ order (the landed `run_pair_census` streaming-Flusher discipline). Because
/// Φ is pure, the committed seed is identical to [`dovetail_commit`] for EVERY
/// completion schedule -- which is exactly the ≺-commit property work-stealing
/// would otherwise violate.
pub fn dovetail_commit_scheduled<T, F>(
    work: &[DovetailWork],
    completion: &[usize],
    mut phi: F,
) -> DovetailCommit<T>
where
    F: FnMut(&DovetailWork) -> Option<T>,
{
    let mut order: Vec<usize> = (0..work.len()).collect();
    order.sort_by(|&i, &j| dovetail_order_key(&work[i]).cmp(&dovetail_order_key(&work[j])));
    let mut rank = vec![0usize; work.len()];
    for (position, &index) in order.iter().enumerate() {
        rank[index] = position;
    }
    let mut parked: Vec<Option<Option<T>>> = (0..work.len()).map(|_| None).collect();
    let mut next = 0usize;
    for &index in completion {
        parked[rank[index]] = Some(phi(&work[index]));
        while next < work.len() {
            match parked[next].take() {
                Some(Some(seed)) => {
                    return DovetailCommit {
                        seed: Some((work[order[next]], seed)),
                        examined: next + 1,
                    };
                }
                Some(None) => next += 1,
                None => break,
            }
        }
    }
    DovetailCommit {
        seed: None,
        examined: next,
    }
}

/// LP-TOPO-LOCAL-C: the mutable accumulator of one recursion run.
struct SeedSubdivState {
    census: SeedSubdivCensus,
    boundaries: Vec<(Box4, BoundaryOutcome)>,
    partition: SeedSubdivPartition,
    resolved: bool,
    unfinished: bool,
    first_order_unresolved: bool,
}

/// LP-TOPO-5-SUBDIV: the bounded seed-local subdivision recursion.
///
/// Given a parent leaf whose B4 gate returned `Subdivide`, split it by the
/// canonical widest-axis dyadic rule and recurse the gate on the children, up
/// to [`SCT_SEED_SUBDIV_MAX_DEPTH`] and [`SCT_SEED_SUBDIV_MAX_CHILDREN`]. A
/// child resolving `k = 0` terminates certified-empty; a child resolving
/// `k = 1` emits its boundary roots (the ledger edge); a child still
/// `Subdivide`/unresolved at a ceiling is a typed UNFINISHED event feeding the
/// landed dovetail. `roots` are the parent's certified root boxes, which the
/// split shift keeps whole. `gate` decides one box and returns its certified
/// boundary outcome, which the recursion observes in the active ledger.
pub fn seed_subdivide_recursion(
    leaf: &Box4,
    roots: &[Box4],
    gate: &mut impl FnMut(&Box4, u32) -> (SeedGateVerdict, BoundaryOutcome),
) -> (SeedSubdivOutcome, SeedSubdivCensus) {
    let mut state = SeedSubdivState {
        census: SeedSubdivCensus::default(),
        boundaries: Vec::new(),
        partition: SeedSubdivPartition::default(),
        resolved: false,
        unfinished: false,
        first_order_unresolved: false,
    };
    let (low, high, shifted) = shifted_split(leaf, roots);
    if shifted {
        state.census.split_shifts += 1;
    }
    state.census.subdivisions += 1;
    subdivide_recurse(&low, 1, roots, gate, &mut state);
    subdivide_recurse(&high, 1, roots, gate, &mut state);
    let outcome = if state.unfinished {
        SeedSubdivOutcome::Unfinished
    } else if state.resolved {
        SeedSubdivOutcome::Resolved {
            boundaries: state.boundaries,
        }
    } else {
        SeedSubdivOutcome::CertifiedEmpty
    };
    (outcome, state.census)
}

/// LP-TOPO-5-SUBDIV: one recursion step on a gated child box.
fn subdivide_recurse(
    cell: &Box4,
    depth: u32,
    roots: &[Box4],
    gate: &mut impl FnMut(&Box4, u32) -> (SeedGateVerdict, BoundaryOutcome),
    state: &mut SeedSubdivState,
) {
    if state.census.children >= SCT_SEED_SUBDIV_MAX_CHILDREN {
        state.census.child_ceiling += 1;
        state.census.unfinished += 1;
        state.unfinished = true;
        return;
    }
    state.census.children += 1;
    state.census.gate_calls += 1;
    let (verdict, boundary) = gate(cell, depth);
    ledger_observe_leaf(cell, &boundary);
    match verdict {
        SeedGateVerdict::NoCurve => state.census.certified_empty += 1,
        SeedGateVerdict::TraceReady { .. } => {
            state.census.resolved += 1;
            state.resolved = true;
            state.boundaries.push((*cell, boundary));
        }
        SeedGateVerdict::Unresolved => {
            state.census.unfinished += 1;
            state.unfinished = true;
        }
        SeedGateVerdict::Subdivide => {
            if depth >= SCT_SEED_SUBDIV_MAX_DEPTH {
                state.census.depth_ceiling += 1;
                state.census.unfinished += 1;
                state.unfinished = true;
                return;
            }
            let (low, high, shifted) = shifted_split(cell, roots);
            if shifted {
                state.census.split_shifts += 1;
            }
            state.census.subdivisions += 1;
            subdivide_recurse(&low, depth + 1, roots, gate, state);
            subdivide_recurse(&high, depth + 1, roots, gate, state);
        }
    }
}

/// LP-TOPO-5-SUBDIV: folds the recursion census into the seed census
/// (counter-additive, append-only key order).
fn accumulate_seed_subdiv_census(target: &mut SeedCensus, source: &SeedSubdivCensus) {
    target.subdiv_gate_calls += source.gate_calls;
    target.subdiv_children += source.children;
    target.subdiv_subdivisions += source.subdivisions;
    target.subdiv_depth_ceiling += source.depth_ceiling;
    target.subdiv_child_ceiling += source.child_ceiling;
    target.subdiv_split_shifts += source.split_shifts;
    target.subdiv_resolved += source.resolved;
    target.subdiv_certified_empty += source.certified_empty;
    target.subdiv_unfinished += source.unfinished;
    target.first_order_consults += source.first_order_consults;
    target.first_order_unresolved += source.first_order_unresolved;
    target.first_order_node_ceiling += source.node_ceiling;
    target.first_order_width_ceiling += source.width_ceiling;
}

// ---------------------------------------------------------------------------
// FIRST-1 -- the deterministic bounded first-order exit.
//
// The TOPO-5 recursion refines to its fixed depth/child ceilings even when the
// certification margin μ has stopped improving. On structurally indecisive
// geometry that is the measured 4.0-8.8x regression (TOPO-LOCAL spec §1 item
// 5). FIRST-1 replaces depth-driven persistence with a per-chain budget: the
// chain exits at the first of N_max nodes, a box narrower than h_min, depth
// D_max, or μ failing to improve by margin_factor over stall_rounds levels.
// The exit is a BUDGET statement, never a topology verdict (theory §4); the
// leaf falls through to the byte-identical dovetail on any non-resolving exit.
//
// Determinism (Proposition 5.1): the verdict is a function of the leaf and the
// input alone. There are no shared counters, no atomics, no wall clock, no
// thread-count-dependent FP reduction, and one fixed FMA policy.
// ---------------------------------------------------------------------------

/// FIRST-1: the certification margin of one box on one refinement chain.
///
/// A chain seeking a root observes the Krawczyk contraction ratio
/// `max_i rad K_i / rad X_i` (smaller is closer to closing the certificate); a
/// chain seeking an exclusion observes the exclusion gap, the distance of zero
/// from the residual enclosure normalised by the enclosure's width (larger is
/// a stronger exclusion). Margins of different kinds are never compared, so
/// the two certificates cannot contaminate each other's stagnation count.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FirstOrderMargin {
    /// The Krawczyk contraction ratio (improvement is a strict decrease).
    Root {
        /// `max_i rad K_i / rad X_i`.
        ratio: f64,
    },
    /// The exclusion gap `dist(0, enclosure) / width(enclosure)` (improvement
    /// is a strict increase).
    Exclusion {
        /// The normalised exclusion gap.
        gap: f64,
    },
}

impl FirstOrderMargin {
    /// Whether `self` improves on `previous` by at least `factor`.
    pub fn improves_over(self, previous: FirstOrderMargin, factor: f64) -> bool {
        match (self, previous) {
            (FirstOrderMargin::Root { ratio }, FirstOrderMargin::Root { ratio: prior }) => {
                ratio < prior / factor
            }
            (FirstOrderMargin::Exclusion { gap }, FirstOrderMargin::Exclusion { gap: prior }) => {
                gap > prior * factor
            }
            // A change of margin kind is new certificate evidence, not a stall.
            _ => true,
        }
    }
}

/// FIRST-1: the deterministic first-order budget, applied PER REFINEMENT CHAIN.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FirstOrderBudget {
    /// `D_max`: the chain's depth ceiling.
    pub max_depth: u32,
    /// `N_max`: the chain's node ceiling.
    pub max_nodes: usize,
    /// `h_min`: the box-width floor.
    pub min_width: f64,
    /// The required per-round improvement factor of μ.
    pub margin_factor: f64,
    /// The consecutive non-improving levels that end the chain.
    pub stall_rounds: u32,
}

/// FIRST-1: the depth ceiling of the default budget (the landed TOPO-5 value).
pub const FIRST_ORDER_MAX_DEPTH: u32 = SCT_SEED_SUBDIV_MAX_DEPTH;
/// FIRST-1: the per-chain node ceiling of the default budget.
pub const FIRST_ORDER_MAX_NODES: usize = SCT_SEED_SUBDIV_MAX_CHILDREN;
/// FIRST-1: the box-width floor of the default budget.
pub const FIRST_ORDER_MIN_WIDTH: f64 = 1.0e-6;
/// FIRST-1: the required per-round μ improvement of the default budget.
pub const FIRST_ORDER_MARGIN_FACTOR: f64 = 2.0;
/// FIRST-1: the consecutive stall levels of the default budget.
pub const FIRST_ORDER_STALL_ROUNDS: u32 = 2;

impl Default for FirstOrderBudget {
    fn default() -> Self {
        FirstOrderBudget {
            max_depth: FIRST_ORDER_MAX_DEPTH,
            max_nodes: FIRST_ORDER_MAX_NODES,
            min_width: FIRST_ORDER_MIN_WIDTH,
            margin_factor: FIRST_ORDER_MARGIN_FACTOR,
            stall_rounds: FIRST_ORDER_STALL_ROUNDS,
        }
    }
}

/// FIRST-1: the typed exit of one first-order budget consultation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstOrderOutcome {
    /// The chain may continue: the margin is improving (or no comparison yet).
    Continue,
    /// `N_max` nodes were processed on this chain.
    NodeBudget,
    /// The box is narrower than `h_min`.
    MinWidth,
    /// The depth reached `D_max`.
    DepthBudget,
    /// μ failed to improve by `margin_factor` over `stall_rounds` levels. A
    /// budget statement, not a topology verdict.
    FirstOrderUnresolved,
}

/// FIRST-1: the per-chain first-order state. ONE value per refinement chain;
/// the parent's state is COPIED (never shared) into each child, so no verdict
/// depends on the leaf interleave order (Proposition 5.1).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FirstOrderChain {
    nodes: usize,
    stalls: u32,
    previous: Option<FirstOrderMargin>,
}

impl FirstOrderChain {
    /// Consults the budget with this box's margin. The chain state advances
    /// deterministically; the returned outcome is the typed exit.
    pub fn observe(
        &mut self,
        depth: u32,
        width: f64,
        margin: FirstOrderMargin,
        budget: FirstOrderBudget,
    ) -> FirstOrderOutcome {
        self.nodes += 1;
        if self.nodes > budget.max_nodes {
            return FirstOrderOutcome::NodeBudget;
        }
        if width < budget.min_width {
            return FirstOrderOutcome::MinWidth;
        }
        if depth >= budget.max_depth {
            return FirstOrderOutcome::DepthBudget;
        }
        let improving = match self.previous {
            Some(previous) => margin.improves_over(previous, budget.margin_factor),
            None => true,
        };
        self.previous = Some(margin);
        if improving {
            self.stalls = 0;
            FirstOrderOutcome::Continue
        } else {
            self.stalls += 1;
            if self.stalls >= budget.stall_rounds {
                FirstOrderOutcome::FirstOrderUnresolved
            } else {
                FirstOrderOutcome::Continue
            }
        }
    }
}

/// FIRST-1: the typed outcome of one accumulated recursion state.
impl SeedSubdivState {
    /// LP-TOPO-LOCAL-C: the outcome of the accumulated recursion state.
    fn outcome(&self) -> SeedSubdivOutcome {
        if self.first_order_unresolved {
            SeedSubdivOutcome::FirstOrderUnresolved
        } else if self.unfinished {
            SeedSubdivOutcome::Unfinished
        } else if self.resolved {
            SeedSubdivOutcome::Resolved {
                boundaries: self.boundaries.clone(),
            }
        } else {
            SeedSubdivOutcome::CertifiedEmpty
        }
    }
}

/// FIRST-1: the deterministic bounded first-order seed-local recursion. Same
/// coverage and ledger discipline as [`seed_subdivide_recursion`], but the
/// persistence decision is the per-chain [`FirstOrderBudget`] margin exit in
/// place of the fixed depth/child ceilings. `gate` decides one box and returns
/// its verdict, certified boundary outcome, and the box's certification margin.
/// A non-resolving exit is the typed [`SeedSubdivOutcome::FirstOrderUnresolved`]
/// and is routed to the landed dovetail exactly as `Unfinished` is.
pub fn seed_subdivide_recursion_first_order(
    leaf: &Box4,
    roots: &[Box4],
    budget: FirstOrderBudget,
    gate: &mut impl FnMut(&Box4, u32) -> (SeedGateVerdict, BoundaryOutcome, FirstOrderMargin),
) -> (SeedSubdivOutcome, SeedSubdivCensus) {
    let state = first_order_state(leaf, roots, budget, gate);
    (state.outcome(), state.census)
}

/// LP-TOPO-LOCAL-C: the FIRST-1 recursion with the explicit node-aligned
/// subdivision partition carried out. Identical verdicts and census to
/// [`seed_subdivide_recursion_first_order`]; the returned partition is the
/// `L = E ∪ T ∪ U` the Dovetail(U) domain consumes.
pub fn seed_subdivide_recursion_first_order_partition(
    leaf: &Box4,
    roots: &[Box4],
    budget: FirstOrderBudget,
    gate: &mut impl FnMut(&Box4, u32) -> (SeedGateVerdict, BoundaryOutcome, FirstOrderMargin),
) -> (SeedSubdivOutcome, SeedSubdivPartition, SeedSubdivCensus) {
    let state = first_order_state(leaf, roots, budget, gate);
    let outcome = state.outcome();
    (outcome, state.partition, state.census)
}

/// FIRST-1/LP-TOPO-LOCAL-C: the shared recursion body. The partition records
/// every gated node in exactly one of E/T/U.
fn first_order_state(
    leaf: &Box4,
    roots: &[Box4],
    budget: FirstOrderBudget,
    gate: &mut impl FnMut(&Box4, u32) -> (SeedGateVerdict, BoundaryOutcome, FirstOrderMargin),
) -> SeedSubdivState {
    let mut state = SeedSubdivState {
        census: SeedSubdivCensus::default(),
        boundaries: Vec::new(),
        partition: SeedSubdivPartition::default(),
        resolved: false,
        unfinished: false,
        first_order_unresolved: false,
    };
    let (low, high, shifted) = shifted_split(leaf, roots);
    if shifted {
        state.census.split_shifts += 1;
    }
    state.census.subdivisions += 1;
    let mut low_chain = FirstOrderChain::default();
    let mut high_chain = FirstOrderChain::default();
    first_order_recurse(
        &low,
        NodeKey::root().child(false),
        roots,
        budget,
        &mut low_chain,
        gate,
        &mut state,
    );
    first_order_recurse(
        &high,
        NodeKey::root().child(true),
        roots,
        budget,
        &mut high_chain,
        gate,
        &mut state,
    );
    state
}

/// FIRST-1: one recursion step on a gated child box, carrying this chain's
/// per-chain first-order state and the node's canonical tree identity.
#[allow(clippy::too_many_arguments)]
fn first_order_recurse(
    cell: &Box4,
    node: NodeKey,
    roots: &[Box4],
    budget: FirstOrderBudget,
    chain: &mut FirstOrderChain,
    gate: &mut impl FnMut(&Box4, u32) -> (SeedGateVerdict, BoundaryOutcome, FirstOrderMargin),
    state: &mut SeedSubdivState,
) {
    let depth = node.depth;
    if state.census.children >= SCT_SEED_SUBDIV_MAX_CHILDREN {
        state.census.child_ceiling += 1;
        state.census.unfinished += 1;
        state.unfinished = true;
        state.partition.unfinished.push((node, *cell));
        return;
    }
    state.census.children += 1;
    state.census.gate_calls += 1;
    let (verdict, boundary, margin) = gate(cell, depth);
    ledger_observe_leaf(cell, &boundary);
    let first_order = chain.observe(depth, box_width4(cell), margin, budget);
    state.census.first_order_consults += 1;
    match verdict {
        SeedGateVerdict::NoCurve => {
            state.census.certified_empty += 1;
            state.partition.empty.push((node, *cell));
        }
        SeedGateVerdict::TraceReady { .. } => {
            state.census.resolved += 1;
            state.resolved = true;
            state.boundaries.push((*cell, boundary));
            state.partition.resolved.push((node, *cell));
        }
        SeedGateVerdict::Unresolved => {
            state.census.unfinished += 1;
            state.unfinished = true;
            state.partition.unfinished.push((node, *cell));
        }
        SeedGateVerdict::Subdivide => match first_order {
            FirstOrderOutcome::Continue => {
                let (low, high, shifted) = shifted_split(cell, roots);
                if shifted {
                    state.census.split_shifts += 1;
                }
                state.census.subdivisions += 1;
                let mut low_chain = *chain;
                let mut high_chain = *chain;
                first_order_recurse(
                    &low,
                    node.child(false),
                    roots,
                    budget,
                    &mut low_chain,
                    gate,
                    state,
                );
                first_order_recurse(
                    &high,
                    node.child(true),
                    roots,
                    budget,
                    &mut high_chain,
                    gate,
                    state,
                );
            }
            FirstOrderOutcome::FirstOrderUnresolved => {
                state.census.first_order_unresolved += 1;
                state.census.unfinished += 1;
                state.first_order_unresolved = true;
                state.unfinished = true;
                state.partition.unfinished.push((node, *cell));
            }
            FirstOrderOutcome::NodeBudget => {
                state.census.node_ceiling += 1;
                state.census.unfinished += 1;
                state.unfinished = true;
                state.partition.unfinished.push((node, *cell));
            }
            FirstOrderOutcome::MinWidth => {
                state.census.width_ceiling += 1;
                state.census.unfinished += 1;
                state.unfinished = true;
                state.partition.unfinished.push((node, *cell));
            }
            FirstOrderOutcome::DepthBudget => {
                state.census.depth_ceiling += 1;
                state.census.unfinished += 1;
                state.unfinished = true;
                state.partition.unfinished.push((node, *cell));
            }
        },
    }
}

// ---------------------------------------------------------------------------
// TOPO-GATE-1 -- the recursive certified gate (E/T/R).
//
// The landed seed-local recursion (TOPO-5 / FIRST-1) refined a `Subdivide` leaf
// by a fixed depth/child budget and handed every non-resolving exit to the
// dovetail. TOPO-GATE-1 replaces that depth-driven persistence with the
// spec-of-record's three-way terminal partition: E (a residual component
// excludes zero), T (T1 holds and every face outcome of A3' is Empty or
// Complete), and R (a cap -- h_min, N_max, a Tangential/Capped face, or a
// multi-arc T leaf reclassified per judgement 7). Only R carries the direction
// tag K(L) = {k : 0 in [M_k](L)}. The recursion splits by the validated split
// (three candidate planes `m`, `m + w/8`, `m - w/8`, the first non-Tangential
// wins, with shifted_split's root-dodging composed into the plane choice), so
// the split plane's face solve is reused by both children (Lemma 3a). The
// dovetail is never edited; an R leaf is the same node identity the landed
// Unfinished partition carries.
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// TOPO-GATE-BUDGETS -- the computed per-pair certificate radius and the
// adaptive depth/node budgets it derives (spec E3/E3', S3, section 8 item 3,
// Theorem C). This replaces the fixed empirical `h_T` with a per-pair computed
// scale and raises the enclosing recursion's ceilings to match. It is a cost /
// completeness device only: every certificate remains self-validating at use
// time, so a wrong (sampled) r* can change termination and wall time, never
// soundness (spec P2).
// ---------------------------------------------------------------------------

/// TOPO-GATE-BUDGETS: the hard depth ceiling (spec section 7.4 / packet hard
/// absolute). No computed budget may exceed it.
pub const GATE_BUDGET_MAX_DEPTH: u32 = 60;

/// TOPO-GATE-BUDGETS: the hard per-pair node ceiling (packet hard absolute).
pub const GATE_BUDGET_MAX_NODES: usize = 1usize << 18;

/// TOPO-GATE-BUDGETS: the precision-floor width below which no outward-rounded
/// interval certificate can close (spec section 7.4). The computed `h_T` is
/// clamped up to it so the recursion never subdivides to zero.
pub const GATE_BUDGET_MIN_WIDTH: f64 = 1.0 / (1u64 << 50) as f64;

/// TOPO-GATE-BUDGETS (spec E3/E3'): the four control-net constants read off the
/// cleared net `g_ijkl` on `B0`:
///
/// * `l0 = max_r sum_i D_i(G_r)`,
/// * `l1 = max_{r,i} sum_j D_j(∂_i G_r)`,
/// * `j_hat = max_{r,i} max |coef of ∂_i G_r|`.
///
/// `D_i(p)` is the largest Bernstein coefficient of `∂_i p` (spec E3), which
/// the E4 differences compute exactly from the net. `L_tau = 36 j_hat^2 l1`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GateNetConstants {
    /// `L_0`.
    pub l0: f64,
    /// `L_1`.
    pub l1: f64,
    /// `J-hat`.
    pub j_hat: f64,
}

/// TOPO-GATE-BUDGETS: the computed per-pair budget record (the acceptance
/// census `budgets` keys, append-only order after the landed counters).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GateBudgets {
    /// `L_0`.
    pub l0: f64,
    /// `L_1`.
    pub l1: f64,
    /// `J-hat`.
    pub j_hat: f64,
    /// `L_tau = 36 j_hat^2 L_1`.
    pub l_tau: f64,
    /// The sampled `tau_min`.
    pub tau_min: f64,
    /// The sampled `sigma_3`.
    pub sigma_3: f64,
    /// `r* = min(tau_min/(3 L_tau), min(sigma_3,1)/(20 L_1))`.
    pub r_star: f64,
    /// The r*-derived width floor `h_T`.
    pub h_min: f64,
    /// The r*-derived depth ceiling (capped at [`GATE_BUDGET_MAX_DEPTH`]).
    pub depth_ceiling: u32,
    /// The r*-derived node ceiling (capped at [`GATE_BUDGET_MAX_NODES`]).
    pub node_ceiling: usize,
}

impl GateBudgets {
    /// The `r*` bit pattern (the exact, order-stable census key).
    pub fn r_star_bits(&self) -> u64 {
        self.r_star.to_bits()
    }
}

/// TOPO-GATE-BUDGETS: the smallest singular value of a float `3 x 4` Jacobian,
/// via the `3 x 3` Gram `J J^T` and a deterministic symmetric Jacobi
/// eigen-sweep. A sample of `sigma_3` (spec section 7.2), never a certificate.
fn smallest_singular_value_3x4(jacobian: &[[f64; 4]; 3]) -> f64 {
    let mut a = [[0.0_f64; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            let mut sum = 0.0_f64;
            for k in 0..4 {
                sum += jacobian[i][k] * jacobian[j][k];
            }
            a[i][j] = sum;
        }
    }
    for _ in 0..32 {
        let mut p = 0usize;
        let mut q = 1usize;
        let mut max = a[0][1].abs();
        for &(i, j) in &[(0usize, 2usize), (1, 2)] {
            if a[i][j].abs() > max {
                max = a[i][j].abs();
                p = i;
                q = j;
            }
        }
        if !(max > 1.0e-18) {
            break;
        }
        let theta = 0.5 * (a[q][q] - a[p][p]) / a[p][q];
        let t = if theta >= 0.0 {
            1.0 / (theta + (1.0 + theta * theta).sqrt())
        } else {
            -1.0 / (-theta + (1.0 + theta * theta).sqrt())
        };
        let c = 1.0 / (1.0 + t * t).sqrt();
        let s = t * c;
        for k in 0..3 {
            let akp = a[k][p];
            let akq = a[k][q];
            a[k][p] = c * akp - s * akq;
            a[k][q] = s * akp + c * akq;
        }
        for k in 0..3 {
            let apk = a[p][k];
            let aqk = a[q][k];
            a[p][k] = c * apk - s * aqk;
            a[q][k] = s * apk + c * aqk;
        }
    }
    let lambda_min = a[0][0].min(a[1][1]).min(a[2][2]).max(0.0);
    lambda_min.sqrt()
}

/// TOPO-GATE-BUDGETS: the deterministic sample points of one leaf box: the
/// centre plus the centre of each of the 16 children of one bisection. These
/// are the "gate-visited centres" proxy the packet's sampled r* consumes; the
/// spec is explicit that a sampled r* governs termination and routing only.
fn gate_budget_samples(cell: &Box4) -> Vec<Point4> {
    let mut points = vec![box_midpoint(cell)];
    for mask in 0..16usize {
        let mut point = [0.0_f64; 4];
        for axis in 0..4 {
            let (lo, hi) = (cell[axis][0], cell[axis][1]);
            let mid = lo + 0.5 * (hi - lo);
            point[axis] = if (mask >> axis) & 1 == 0 {
                lo + 0.5 * (mid - lo)
            } else {
                mid + 0.5 * (hi - mid)
            };
        }
        points.push(point);
    }
    points
}

/// TOPO-GATE-BUDGETS: derive `r*`, `h_T` and the adaptive ceilings from the
/// control-net constants and the sampled `tau_min`, `sigma_3` (spec S3 /
/// section 7.2). Pure, so the required suite can drive it with known constants.
pub fn gate_budgets_from_constants(
    constants: &GateNetConstants,
    tau_min: f64,
    sigma_3: f64,
    width: f64,
) -> GateBudgets {
    let j_hat = constants.j_hat.max(0.0);
    let l1 = constants.l1.max(0.0);
    let l_tau = 36.0 * j_hat * j_hat * l1;
    let term_tau = if l_tau > 0.0 {
        tau_min / (3.0 * l_tau)
    } else {
        f64::INFINITY
    };
    let term_sigma = if l1 > 0.0 {
        sigma_3.min(1.0) / (20.0 * l1)
    } else {
        f64::INFINITY
    };
    let mut r_star = term_tau.min(term_sigma);
    if r_star < 0.0 || r_star.is_nan() {
        r_star = 0.0;
    }
    // h_T = r*, clamped to the box width and the precision floor.
    let mut h_min = r_star;
    if !h_min.is_finite() || h_min > width {
        h_min = width;
    }
    if !(h_min > 0.0) || h_min < GATE_BUDGET_MIN_WIDTH {
        h_min = GATE_BUDGET_MIN_WIDTH;
    }
    let levels = if width <= 0.0 || h_min >= width {
        0u32
    } else {
        // Middle-half splits: the width shrinks 3/4 every 4 levels (S3).
        let raw = 4.0 * (width / h_min).ln() / (4.0_f64 / 3.0).ln();
        let ceiled = raw.ceil();
        if !ceiled.is_finite() || ceiled <= 0.0 {
            0
        } else if ceiled >= f64::from(GATE_BUDGET_MAX_DEPTH) {
            GATE_BUDGET_MAX_DEPTH
        } else {
            ceiled as u32
        }
    };
    let depth_ceiling = levels.min(GATE_BUDGET_MAX_DEPTH);
    let node_ceiling = if depth_ceiling >= 18 {
        GATE_BUDGET_MAX_NODES
    } else {
        (1usize << depth_ceiling).max(1)
    };
    GateBudgets {
        l0: constants.l0,
        l1: constants.l1,
        j_hat: constants.j_hat,
        l_tau,
        tau_min,
        sigma_3,
        r_star,
        h_min,
        depth_ceiling,
        node_ceiling,
    }
}

/// TOPO-GATE-BUDGETS: compute the per-pair budget from the exact control net
/// (`CharacteristicPair::gate_net_constants`) and the sampled pair geometry.
/// `None` when the adapter does not own a cleared net, which keeps the landed
/// fixed budget byte-identical.
pub fn gate_budgets<P: CharacteristicPair>(pair: &P, cell: &Box4) -> Option<GateBudgets> {
    let constants = pair.gate_net_constants()?;
    let mut tau_min = f64::INFINITY;
    let mut sigma_3 = f64::INFINITY;
    for point in gate_budget_samples(cell) {
        let jacobian = point_jacobian(pair, point);
        let tau = tau_star_point(&jacobian);
        let mut norm2 = 0.0_f64;
        for component in tau {
            norm2 += component * component;
        }
        tau_min = tau_min.min(norm2.sqrt());
        sigma_3 = sigma_3.min(smallest_singular_value_3x4(&jacobian));
    }
    if !tau_min.is_finite() {
        tau_min = 0.0;
    }
    if !sigma_3.is_finite() {
        sigma_3 = 0.0;
    }
    Some(gate_budgets_from_constants(
        &constants,
        tau_min,
        sigma_3,
        box_width4(cell),
    ))
}

/// TOPO-GATE-BUDGETS (the R-routing amendment): whether a leaf whose faces are
/// Tangential routes to R. Under the landed fixed budget (`adaptive = false`)
/// it always does; under the computed adaptive budget it does only when the
/// leaf width is at or below the r*-derived `h_T` (the genuine fold/residual
/// territory). Above `h_T` the spec GATE has no Tangential->R rule: the leaf is
/// subdivided.
pub fn tangential_routes_to_residual(adaptive: bool, width: f64, h_min: f64) -> bool {
    !adaptive || width <= h_min
}

/// TOPO-GATE-1: the outer budget of the recursive certified gate. `h_min` is
/// the box-width floor and `n_max` the per-pair node ceiling (spec §4).
/// `budget` carries the computed per-pair record when the adaptive
/// TOPO-GATE-BUDGETS layer is active (`None` = the landed fixed budget).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RecursiveGateParams {
    /// `h_min`: the box-width floor (default `2^-24`).
    pub h_min: f64,
    /// `N_max`: the per-pair node ceiling (default `2^16`).
    pub n_max: usize,
    /// TOPO-GATE-BUDGETS: the computed r*-derived budget (`None` = landed).
    pub budget: Option<GateBudgets>,
}

impl Default for RecursiveGateParams {
    fn default() -> Self {
        RecursiveGateParams {
            h_min: 2.0_f64.powi(-24),
            n_max: 1usize << 16,
            budget: None,
        }
    }
}

/// TOPO-GATE-1 / A3': the typed outcome of one boundary face in the gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateFaceClass {
    /// Certified root-free: an exhaustive solve that certified no root.
    Empty,
    /// A complete certified root list.
    Complete,
    /// A face box where `F` may vanish and `[M_k]` contains zero.
    Tangential,
    /// The face solve's budget was exhausted (or a node was dropped at the
    /// resolution floor), so the list is not certified complete.
    Capped,
}

impl GateFaceClass {
    /// Whether T2' admits this face (Empty or Complete only).
    pub fn admits_trace(self) -> bool {
        matches!(self, GateFaceClass::Empty | GateFaceClass::Complete)
    }
}

/// TOPO-GATE-1: the three-way terminal verdict of a gate leaf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateVerdict {
    /// E: some residual component excludes zero.
    Empty,
    /// T: T1 holds and every face outcome is Empty or Complete.
    Trace,
    /// R: a cap fired; the leaf carries the direction tag `K(L)`.
    Residual,
}

/// TOPO-GATE-1: one terminal leaf of the recursive certified gate.
#[derive(Debug, Clone, PartialEq)]
pub struct GateLeaf {
    /// The canonical subdivision-tree identity of the leaf.
    pub node: NodeKey,
    /// The leaf box.
    pub cell: Box4,
    /// The terminal verdict.
    pub verdict: GateVerdict,
    /// `K(L)` for an R leaf: the minors `k` with `0 in [M_k](L)`.
    pub tag: Vec<usize>,
    /// The deduplicated certified boundary seeds of a T leaf.
    pub seeds: Vec<BoundarySeed>,
    /// TOPO-T3-P2-G1 (T3): the fold certificate of a FOLD leaf (a single arc
    /// with one strict extremum at the unique `H`-zero). A FOLD leaf carries the
    /// landed [`GateVerdict::Trace`] verdict; this is the new named FOLD field
    /// (the E/T/R vocabulary is extended, never replaced).
    pub fold: Option<FoldCertificate>,
}

/// TOPO-S1-DODGE (G3): the consumer path that handled one broad-phase contact
/// leaf. The three named paths are the seed stage's only consumers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TotalityConsumer {
    /// The recursive certified gate's node-aligned partition.
    RecursiveGatePartition,
    /// The FIRST-1 per-chain first-order refinement.
    FirstOrder,
    /// The non-subdivision route straight to the direction dovetail (SCT
    /// TraceReady / BudgetExhausted, the loop-free prune and the leaf-scale
    /// exclusions).
    StraightToDovetail,
}

/// TOPO-S1-DODGE (G3): one terminal verdict of a consumed leaf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TotalityVerdict {
    /// EXCLUDED: a certified no-curve leaf.
    Excluded,
    /// CERTIFIED: a certified trace-ready leaf.
    Certified,
    /// FOLD-less-R: a residual leaf handed (or handed back) to the dovetail.
    Residual,
    /// REFUSED with the typed provenance slug.
    Refused { provenance: &'static str },
}

/// TOPO-S1-DODGE (G3): one totality record: a leaf, its consumer path and its
/// verdict. Invariant G3 requires exactly one record per consumed leaf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TotalityRecord {
    /// The leaf ordinal within the consumer's canonical leaf order.
    pub leaf: usize,
    /// The consumer path that handled the leaf.
    pub consumer: TotalityConsumer,
    /// The terminal verdict.
    pub verdict: TotalityVerdict,
}

/// TOPO-S1-DODGE (G3): the accumulating totality ledger for one candidate pair.
/// Every consumed leaf emits exactly one record at the single gate emission
/// site; the ledger also carries the typed `totality_violation` counter for the
/// nodes=0-with-contact-leaf class (89/119).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TotalityLedger {
    /// One verdict record per consumed leaf.
    pub records: Vec<TotalityRecord>,
    /// The typed `totality_violation` records.
    pub violations: usize,
}

impl TotalityLedger {
    /// Records one leaf's verdict at the single emission site.
    pub fn record(&mut self, leaf: usize, consumer: TotalityConsumer, verdict: TotalityVerdict) {
        self.records.push(TotalityRecord {
            leaf,
            consumer,
            verdict,
        });
    }

    /// TOPO-S1-DODGE (G3 check 3): a candidate whose broad-phase contact leaf
    /// exists but whose gate census is `nodes = 0` violates totality (the 89/119
    /// class). Diagnostic builds assert; release records the typed
    /// `totality_violation`.
    pub fn check_gate_consulted(
        &mut self,
        candidate: usize,
        gate_nodes: usize,
        contact_leaves: usize,
    ) -> bool {
        let violated = gate_nodes == 0 && contact_leaves > 0;
        if violated {
            debug_assert!(
                false,
                "totality_violation candidate={candidate} nodes=0 contact_leaves={contact_leaves}"
            );
            self.violations += 1;
        }
        violated
    }
}

/// TOPO-GATE-1: the gate-level census (the §7 observability instrument): the
/// node count by verdict, the split classes, the face-cache usage and the
/// smallest width reached (the empirical `h_T`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RecursiveGateCensus {
    /// The popped nodes.
    pub nodes: usize,
    /// The boxes split (validated or fallback).
    pub splits: usize,
    /// The splits whose plane was certified non-Tangential.
    pub validated_splits: usize,
    /// The splits whose plane was shifted by shifted_split's root-dodging.
    pub split_shifts: usize,
    /// E leaves.
    pub empty_leaves: usize,
    /// T leaves.
    pub trace_leaves: usize,
    /// R leaves.
    pub residual_leaves: usize,
    /// R leaves fired by a Tangential face.
    pub residual_tangential: usize,
    /// R leaves fired by a Capped face.
    pub residual_capped: usize,
    /// R leaves fired by the `h_min` width floor.
    pub residual_width: usize,
    /// R leaves fired by the `N_max` node ceiling.
    pub residual_nodes: usize,
    /// R leaves reclassified from a multi-arc T leaf (judgement 7).
    pub residual_multi_arc: usize,
    /// Face classes observed: Empty.
    pub face_empty: usize,
    /// Face classes observed: Complete.
    pub face_complete: usize,
    /// Face classes observed: Tangential.
    pub face_tangential: usize,
    /// Face classes observed: Capped.
    pub face_capped: usize,
    /// Face solves performed (cache misses).
    pub face_solves: usize,
    /// Face solves replayed from the gate's split cache.
    pub face_cache_hits: usize,
    /// The deepest node reached.
    pub max_depth: u32,
    /// The smallest leaf width reached (the empirical `h_T`); `+inf` if none.
    pub smallest_width: f64,
    /// The terminal-leaf count per depth.
    pub depth_histogram: Vec<usize>,
    /// TOPO-S1-DODGE (S1): the dodge candidate planes evaluated.
    pub dodge_candidates_tried: usize,
    /// TOPO-S1-DODGE (S1-C): the dovetail rounds run.
    pub dodge_rounds: usize,
    /// TOPO-S1-DODGE (S1-C): the typed `dodge_budget` refusals (the total cap was
    /// reached before a candidate certified).
    pub dodge_budget_refusals: usize,
    /// TOPO-S1-DODGE (S1): the accepted candidate index of the most recent
    /// validated split (`usize::MAX` when the split fell back to `shifted_split`).
    pub dodge_accepted_index: usize,
    /// TOPO-S1-DODGE (G3): one verdict record per terminal leaf. Emission is the
    /// single gate site, so no leaf is double-counted.
    pub totality_records: Vec<TotalityRecord>,
    /// TOPO-T3-P2-G1 (T3): the FOLD leaves certified by Krawczyk on `H=(G,g)`.
    pub fold_leaves: usize,
    /// TOPO-T3-P2-G1 (P2-C): the leaves whose multi-crossing set was paired
    /// consecutively under a certified P2 slice-uniqueness test.
    pub p2_pairings: usize,
    /// TOPO-T3-P2-G1 (F2): the leaves whose every 2-face certified `0 not-in
    /// [G]` (the 2-face exclusion step passed).
    pub edge_exclusions: usize,
    /// TOPO-T3-P2-G1 (T3-A): the Krawczyk-on-`H` successes with zero crossings
    /// (a defect record).
    pub t3a_assertions: usize,
    /// TOPO-T3-P2-G1 (F2): the R leaves fired by the typed `edge_meets_z`
    /// 2-face failure.
    pub residual_edge_meets_z: usize,
    /// TOPO-T3-P2-G1 (G1/G2): the canonical graph's vertex count over the
    /// gate's terminal leaves.
    pub graph_vertices: usize,
    /// TOPO-T3-P2-G1 (G4): the dangling vertices reported (zero under G2).
    pub graph_dangling: usize,
    /// TOPO-T3-D: the fold-direction ladder attempts (Krawczyk steps) over the
    /// gate's two-crossing fold candidates.
    pub fold_direction_attempts: usize,
    /// TOPO-T3-D: the leaves certified on a coordinate rung.
    pub fold_direction_coordinate_certified: usize,
    /// TOPO-T3-D: the leaves certified on the tangent-turning rung.
    pub fold_direction_tangent_certified: usize,
    /// TOPO-T3-D: the two-crossing leaves whose ladder exhausted (the B2 class).
    pub fold_direction_exhausted: usize,
    /// TOPO-T3-D: the exhausted leaves' direction records (the B2 detector).
    pub fold_direction_records: Vec<FoldDirectionRecord>,
    /// TOPO-GATE-BUDGETS: the computed per-pair budget record (`None` on the
    /// landed fixed budget). Appended after the landed keys.
    pub budget: Option<GateBudgets>,
    /// TOPO-GATE-BUDGETS: the widths at every cap / Tangential refusal, as `f64`
    /// bit patterns (canonical refusal order).
    pub budget_refusal_widths: Vec<u64>,
}

impl RecursiveGateCensus {
    /// TOPO-GATE-BUDGETS: records one refusal width (the `budgets` census).
    fn record_budget_refusal(&mut self, width: f64) {
        if width.is_finite() && width > 0.0 {
            self.budget_refusal_widths.push(width.to_bits());
        }
    }

    /// TOPO-GATE-BUDGETS: the smallest refusal width as the bit pattern (`0` the
    /// empty sentinel).
    pub fn budget_min_refusal_width_bits(&self) -> u64 {
        let mut current = 0u64;
        for width in &self.budget_refusal_widths {
            if current == 0 || *width < current {
                current = *width;
            }
        }
        current
    }
}

/// TOPO-GATE-1: the recursive certified gate's outcome: the terminal leaves in
/// canonical stack order and the census that produced them.
#[derive(Debug, Clone, PartialEq)]
pub struct RecursiveGateOutcome {
    /// The E/T/R leaves in canonical order.
    pub leaves: Vec<GateLeaf>,
    /// The gate census.
    pub census: RecursiveGateCensus,
}

/// TOPO-GATE-1: the gate's per-run split cache. The validated split solves the
/// internal plane's face once; both children replay it (the spec's face reuse).
#[derive(Debug, Default)]
struct GateFaceCache {
    entries: Vec<(FaceKey, FaceOutcome, FaceSolveCensus)>,
}

impl GateFaceCache {
    /// The cached `(outcome, census)` of `key`, if this run already solved it.
    fn lookup(&self, key: &FaceKey) -> Option<(FaceOutcome, FaceSolveCensus)> {
        self.entries
            .iter()
            .find(|(cached, _, _)| cached.matches(key))
            .map(|(_, outcome, census)| (outcome.clone(), *census))
    }

    /// Stores one solved face.
    fn store(&mut self, key: FaceKey, outcome: FaceOutcome, census: FaceSolveCensus) {
        self.entries.push((key, outcome, census));
    }
}

/// TOPO-GATE-1: whether the denominator-cleared form is admissible on `cell`
/// (both weight hulls certified strictly positive), mirroring `leaf_exclusion`.
fn gate_cleared<P: CharacteristicPair>(pair: &P, cell: &Box4) -> bool {
    !pair.unit_weight() && {
        let (w1, w2) = pair.weights_interval(cell);
        weight_certified_positive(w1) && weight_certified_positive(w2)
    }
}

/// TOPO-GATE-1 / E(L): whether some residual component excludes zero over the
/// box, through the cleared polynomial when it is admissible (Lemma 8).
pub fn gate_empty<P: CharacteristicPair>(pair: &P, cell: &Box4) -> bool {
    let residual = if gate_cleared(pair, cell) {
        pair.cleared_residual_interval(cell)
    } else {
        pair.residual_interval(cell)
    };
    residual
        .iter()
        .any(|component| !iv_contains_zero(*component))
}

/// TOPO-GATE-1: the interval minors `[M_k]` over the box, through the cleared
/// Jacobian when it is admissible (the same zero set and sign per Lemma 8).
fn gate_minors<P: CharacteristicPair>(pair: &P, cell: &Box4) -> [Interval; 4] {
    let jacobian = if gate_cleared(pair, cell) {
        pair.cleared_jacobian(cell)
    } else {
        pair.jacobian(cell)
    };
    tau_star_interval(&jacobian)
}

/// TOPO-GATE-1 / T1(L): whether some minor excludes zero over the box.
pub fn gate_t1<P: CharacteristicPair>(pair: &P, cell: &Box4) -> bool {
    gate_minors(pair, cell)
        .iter()
        .any(|minor| !iv_contains_zero(*minor))
}

/// TOPO-GATE-1: the R-leaf direction tag `K(L) = {k : 0 in [M_k](L)}`.
pub fn gate_tag<P: CharacteristicPair>(pair: &P, cell: &Box4) -> Vec<usize> {
    gate_minors(pair, cell)
        .iter()
        .enumerate()
        .filter_map(|(k, minor)| iv_contains_zero(*minor).then_some(k))
        .collect()
}

/// TOPO-GATE-1: A3' classification of one solved face.
fn gate_classify(outcome: &FaceOutcome, census: &FaceSolveCensus) -> GateFaceClass {
    if census.interval_capped > 0 {
        return GateFaceClass::Capped;
    }
    if outcome.nontransverse {
        return GateFaceClass::Tangential;
    }
    if !outcome.roots.is_empty() {
        return GateFaceClass::Complete;
    }
    if census.nodes_dropped_at_floor == 0 {
        GateFaceClass::Empty
    } else {
        GateFaceClass::Capped
    }
}

/// TOPO-GATE-1: one face class and its certified roots through the gate cache.
fn gate_face_class<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    axis: usize,
    fixed: f64,
    config: CharacteristicConfig,
    cache: &mut GateFaceCache,
    census: &mut RecursiveGateCensus,
) -> (GateFaceClass, Vec<FaceRoot>) {
    let key = FaceKey::of(axis, cell, fixed);
    if let Some((outcome, face_census)) = cache.lookup(&key) {
        census.face_cache_hits += 1;
        let class = gate_classify(&outcome, &face_census);
        return (class, outcome.roots);
    }
    let (outcome, face_census, _hit, _active) = solve_face_active(pair, cell, axis, fixed, config);
    census.face_solves += 1;
    let class = gate_classify(&outcome, &face_census);
    cache.store(key, outcome.clone(), face_census);
    (class, outcome.roots)
}

/// TOPO-GATE-1: the eight face classes of `cell` and the certified roots they
/// carry, in canonical face order.
fn gate_faces<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    config: CharacteristicConfig,
    cache: &mut GateFaceCache,
    census: &mut RecursiveGateCensus,
) -> ([GateFaceClass; 8], Vec<BoundarySeed>) {
    let mut classes = [GateFaceClass::Empty; 8];
    let mut roots = Vec::new();
    for face in 0..8usize {
        let axis = face / 2;
        let side = face % 2;
        let fixed = if side == 0 {
            cell[axis][0]
        } else {
            cell[axis][1]
        };
        let (class, face_roots) = gate_face_class(pair, cell, axis, fixed, config, cache, census);
        match class {
            GateFaceClass::Empty => census.face_empty += 1,
            GateFaceClass::Complete => census.face_complete += 1,
            GateFaceClass::Tangential => census.face_tangential += 1,
            GateFaceClass::Capped => census.face_capped += 1,
        }
        classes[face] = class;
        for root in face_roots {
            roots.push(BoundarySeed {
                face,
                point: root.point,
                domain: root.domain,
                edge_corner: false,
            });
        }
    }
    (classes, roots)
}

/// TOPO-GATE-1: deduplicate a T leaf's certified roots by enclosure
/// intersection (the ledger's once-only seed record).
fn gate_dedup_seeds(raw: Vec<BoundarySeed>) -> Vec<BoundarySeed> {
    let mut seeds: Vec<BoundarySeed> = Vec::new();
    for seed in raw {
        if seeds
            .iter()
            .any(|existing| enclosures_intersect(&existing.domain, &seed.domain))
        {
            continue;
        }
        seeds.push(seed);
    }
    seeds
}

/// TOPO-S1-DODGE (S1): the maximum number of dodge candidate planes.
pub const DODGE_MAX_CANDIDATES: usize = 16;

/// TOPO-S1-DODGE (S1-C): the per-candidate dodge budget growth factor.
pub const DODGE_BUDGET_GROWTH: usize = 4;

/// TOPO-S1-DODGE (S1-C): the total dodge budget cap as a multiple of the landed
/// per-pair face node budget.
pub const DODGE_BUDGET_CAP_FACTOR: usize = 8;

/// TOPO-S1-DODGE (S1): the dense middle-half candidate sequence of the dodge,
/// `m, m ± w/8, m ± w/16, m ± 3w/16, ...`, capped at [`DODGE_MAX_CANDIDATES`].
/// The offsets enumerate, per denominator level `d >= 3`, the odd numerators
/// `k < 2^(d-1)` over `2^d`, each emitted `+` then `-` (the landed
/// 5/8-before-3/8 order is the first pair). Values outside `(lo, hi)` are
/// dropped.
pub fn dodge_candidates(lo: f64, hi: f64) -> Vec<f64> {
    let width = hi - lo;
    let midpoint = lo + 0.5 * width;
    let mut out: Vec<f64> = Vec::new();
    out.push(midpoint);
    let mut denominator = 8.0_f64;
    while out.len() < DODGE_MAX_CANDIDATES {
        let mut numerator = 1.0_f64;
        while numerator < denominator / 4.0 && out.len() < DODGE_MAX_CANDIDATES {
            let offset = numerator / denominator * width;
            let plus = midpoint + offset;
            if plus > lo && plus < hi && out.len() < DODGE_MAX_CANDIDATES {
                out.push(plus);
            }
            let minus = midpoint - offset;
            if minus > lo && minus < hi && out.len() < DODGE_MAX_CANDIDATES {
                out.push(minus);
            }
            numerator += 2.0;
        }
        denominator *= 2.0;
    }
    out
}

/// TOPO-S1-DODGE (S1-C): the dovetail schedule result over one candidate list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DodgeSchedule {
    /// The accepted candidate index (0-based), or `usize::MAX` on budget
    /// exhaustion.
    pub accepted: usize,
    /// The dovetail rounds run.
    pub rounds: usize,
    /// The total candidate evaluations.
    pub evals: usize,
    /// Whether the total dodge budget was exhausted without acceptance.
    pub budget_exhausted: bool,
}

/// TOPO-S1-DODGE (S1-C): run the round-robin dovetail over `candidates`
/// candidate planes. Each round offers every unresolved candidate a node budget
/// that grows geometrically from `base_budget` by [`DODGE_BUDGET_GROWTH`]; the
/// total spend (summed actual node costs) is capped at `total_cap`.
/// `evaluate(index, budget)` returns `Some((true, _))` when the candidate
/// certifies within `budget`, `Some((false, nodes))` when it exhausts `budget`
/// without certifying, and `None` when the candidate is invalid (out of range
/// or straddling a certified root) and is retired forever. A never-finishing
/// candidate is budget-limited in every round, so it can never block a good one.
pub fn dovetail_schedule(
    candidates: usize,
    base_budget: usize,
    total_cap: usize,
    mut evaluate: impl FnMut(usize, usize) -> Option<(bool, usize)>,
) -> DodgeSchedule {
    let mut rounds = 0usize;
    let mut evals = 0usize;
    let mut spent = 0usize;
    let mut per_candidate = base_budget.max(1);
    let mut active: Vec<usize> = (0..candidates).collect();
    while !active.is_empty() {
        let remaining = total_cap.saturating_sub(spent);
        if remaining == 0 {
            return DodgeSchedule {
                accepted: usize::MAX,
                rounds,
                evals,
                budget_exhausted: true,
            };
        }
        rounds += 1;
        let budget = per_candidate.min(remaining).max(1);
        let mut next: Vec<usize> = Vec::new();
        let mut accepted: Option<usize> = None;
        for &index in &active {
            evals += 1;
            match evaluate(index, budget) {
                Some((true, _nodes)) => {
                    accepted = Some(index);
                    break;
                }
                Some((false, nodes)) => {
                    spent = spent.saturating_add(nodes.max(1));
                    next.push(index);
                }
                None => {}
            }
            if spent >= total_cap {
                break;
            }
        }
        if let Some(index) = accepted {
            return DodgeSchedule {
                accepted: index,
                rounds,
                evals,
                budget_exhausted: false,
            };
        }
        if spent >= total_cap {
            return DodgeSchedule {
                accepted: usize::MAX,
                rounds,
                evals,
                budget_exhausted: true,
            };
        }
        active = next;
        per_candidate = per_candidate.saturating_mul(DODGE_BUDGET_GROWTH);
    }
    DodgeSchedule {
        accepted: usize::MAX,
        rounds,
        evals,
        budget_exhausted: true,
    }
}

/// TOPO-S1-DODGE (S1/S1-C): the validated split. The canonical widest axis is
/// cut at the first dense candidate plane whose internal `FaceSolve` certifies
/// (Empty or Complete) and which keeps every certified root box whole; the
/// candidate solves are dovetailed with geometrically growing budgets so a
/// never-finishing candidate cannot block a good one. When no candidate
/// certifies within the capped dodge budget, the landed `shifted_split`
/// root-dodging is the fallback (S1-C: a budget refusal, never a hang). The
/// accepted plane is stored in the gate face cache so both children replay it.
/// Returns the two children, whether the landed shift fired, and whether a
/// candidate plane was validated.
fn gate_validated_split<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    roots: &[Box4],
    config: CharacteristicConfig,
    cache: &mut GateFaceCache,
    census: &mut RecursiveGateCensus,
) -> (Box4, Box4, bool, bool) {
    let axis = widest_axis4(cell);
    let (lo, hi) = (cell[axis][0], cell[axis][1]);
    let candidates = dodge_candidates(lo, hi);
    let base_budget = config.max_nodes.max(1);
    let total_cap = base_budget.saturating_mul(DODGE_BUDGET_CAP_FACTOR);
    let mut accepted_plane: Option<(usize, f64, FaceOutcome, FaceSolveCensus)> = None;
    let schedule = dovetail_schedule(candidates.len(), base_budget, total_cap, |index, budget| {
        let cut = candidates[index];
        if cut <= lo || cut >= hi {
            return None;
        }
        // Pre-made judgement 2: a certified plane is accepted even when it cuts
        // a certified root box (a transversal crossing is F1(ii)-certifiable);
        // the landed root-dodging below applies only when no candidate
        // certifies, i.e. to choosing among accepted planes for FaceKey
        // stability.
        let budgeted = CharacteristicConfig {
            max_nodes: budget,
            ..config
        };
        let (outcome, face_census) = solve_face_counted_roots(pair, cell, axis, cut, budgeted);
        let class = gate_classify(&outcome, &face_census);
        if matches!(class, GateFaceClass::Empty | GateFaceClass::Complete) {
            accepted_plane = Some((index, cut, outcome, face_census));
            Some((true, face_census.interval_nodes))
        } else {
            Some((false, face_census.interval_nodes))
        }
    });
    census.dodge_candidates_tried += schedule.evals;
    census.dodge_rounds += schedule.rounds;
    if let Some((index, cut, outcome, face_census)) = accepted_plane {
        census.dodge_accepted_index = index;
        let key = FaceKey::of(axis, cell, cut);
        cache.store(key, outcome, face_census);
        let (low, high) = split_axis(cell, axis, cut);
        return (low, high, false, true);
    }
    if schedule.budget_exhausted {
        census.dodge_budget_refusals += 1;
    }
    let (low, high, shifted) = shifted_split(cell, roots);
    (low, high, shifted, false)
}

/// TOPO-GATE-1: appends one terminal leaf, recording its depth in the census
/// histogram.
fn gate_push_leaf(leaves: &mut Vec<GateLeaf>, census: &mut RecursiveGateCensus, leaf: GateLeaf) {
    let depth = leaf.node.depth as usize;
    if census.depth_histogram.len() <= depth {
        census.depth_histogram.resize(depth + 1, 0);
    }
    census.depth_histogram[depth] += 1;
    // TOPO-S1-DODGE (G3): the SINGLE totality emission site. Every terminal leaf
    // of the gate passes through here, so each carries exactly one verdict
    // record with the gate's consumer path and the gate census cannot
    // double-count a leaf.
    let verdict = match leaf.verdict {
        GateVerdict::Empty => TotalityVerdict::Excluded,
        GateVerdict::Trace => TotalityVerdict::Certified,
        GateVerdict::Residual => TotalityVerdict::Residual,
    };
    census.totality_records.push(TotalityRecord {
        leaf: leaves.len(),
        consumer: TotalityConsumer::RecursiveGatePartition,
        verdict,
    });
    leaves.push(leaf);
}

/// TOPO-T3-D: fold the fold-direction ladder outcome into the gate census. A
/// certificate counts its rung; a two-crossing exhaustion records the B2
/// direction list. Other outcomes (T3-A, NotApplicable, non-two-crossing
/// exhaustions) are not ladder events.
fn fold_ladder_census(census: &mut RecursiveGateCensus, outcome: &FoldOutcome, crossings: usize) {
    match outcome {
        FoldOutcome::Fold(cert) => {
            census.fold_direction_attempts += cert.attempts;
            match cert.rung {
                FoldDirectionRung::TangentTurning => census.fold_direction_tangent_certified += 1,
                FoldDirectionRung::BestCoordinate | FoldDirectionRung::CoordinateFallback => {
                    census.fold_direction_coordinate_certified += 1;
                }
            }
        }
        FoldOutcome::Exhausted(record) if crossings == 2 => {
            census.fold_direction_attempts += record.attempts;
            census.fold_direction_exhausted += 1;
            census.fold_direction_records.push(record.clone());
        }
        _ => {}
    }
}

/// TOPO-GATE-1: the recursive certified gate. The amended DFS of spec §4: pop a
/// box, test E, then T (T1 and all eight faces Empty/Complete), then route to R
/// on a Tangential/Capped face or the `h_min`/`N_max` cap, else split by the
/// validated split. T leaves with more than two certified seeds are
/// reclassified R (judgement 7's multi-arc default). The canonical stack order
/// pushes the low child before the high child; the canonical direction order is
/// never changed here (C1: the budget binds to the canonical direction
/// identity, and the R tag is the advisory direction census the seam consumes).
pub fn recursive_certified_gate<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    config: CharacteristicConfig,
    params: RecursiveGateParams,
) -> RecursiveGateOutcome {
    let mut census = RecursiveGateCensus {
        smallest_width: f64::INFINITY,
        budget: params.budget,
        ..RecursiveGateCensus::default()
    };
    let mut leaves: Vec<GateLeaf> = Vec::new();
    let mut cache = GateFaceCache::default();
    let mut stack: Vec<(NodeKey, Box4)> = vec![(NodeKey::root(), *cell)];
    while let Some((node, box_)) = stack.pop() {
        census.nodes += 1;
        let width = box_width4(&box_);
        if width < census.smallest_width {
            census.smallest_width = width;
        }
        if node.depth > census.max_depth {
            census.max_depth = node.depth;
        }
        if gate_empty(pair, &box_) {
            census.empty_leaves += 1;
            gate_push_leaf(
                &mut leaves,
                &mut census,
                GateLeaf {
                    node,
                    cell: box_,
                    verdict: GateVerdict::Empty,
                    tag: Vec::new(),
                    seeds: Vec::new(),
                    fold: None,
                },
            );
            continue;
        }
        let (classes, roots) = gate_faces(pair, &box_, config, &mut cache, &mut census);
        // TOPO-T3-P2-G1 (F2): after the landed per-3-face solves, certify Z off
        // every 2-face (box edge) of the leaf. An edge whose exclusion exhausts
        // the shared face budget is the typed `edge_meets_z` outcome, routed to
        // R exactly as a Tangential face today (never a loop abort).
        if exclude_two_faces(pair, &box_, &roots, Some(cell), config) == EdgeExclusion::EdgeMeetsZ {
            // The typed `edge_meets_z` outcome routes the leaf to R exactly as a
            // Tangential face does. The landed face-class provenance is still
            // recorded when it applies (the face classes genuinely were
            // Tangential / Capped), so the landed census fields stay accurate.
            if classes
                .iter()
                .any(|class| matches!(class, GateFaceClass::Tangential))
            {
                census.residual_tangential += 1;
            } else if classes
                .iter()
                .any(|class| matches!(class, GateFaceClass::Capped))
            {
                census.residual_capped += 1;
            }
            census.residual_edge_meets_z += 1;
            gate_residual(pair, node, box_, &mut leaves, &mut census);
            continue;
        }
        census.edge_exclusions += 1;
        let t1 = gate_t1(pair, &box_);
        if t1 && classes.iter().all(|class| class.admits_trace()) {
            let seeds = gate_dedup_seeds(roots);
            if seeds.is_empty() {
                // TOPO-T3-P2-G1 (T3-A): an H-Krawczyk success with zero
                // crossings is a defect assertion, never a verdict.
                if matches!(
                    t3_fold_leaf(pair, &box_, 0, config),
                    FoldOutcome::DefectZeroCrossings
                ) {
                    census.t3a_assertions += 1;
                }
                census.empty_leaves += 1;
                gate_push_leaf(
                    &mut leaves,
                    &mut census,
                    GateLeaf {
                        node,
                        cell: box_,
                        verdict: GateVerdict::Empty,
                        tag: Vec::new(),
                        seeds: Vec::new(),
                        fold: None,
                    },
                );
            } else if seeds.len() <= 2 {
                // TOPO-T3-P2-G1 (T3): a two-crossing leaf carries a FOLD
                // certificate when P2 fails but Krawczyk on H = (G, d.tau)
                // succeeds: the single arc has one strict extremum at the
                // unique H-zero. The verdict stays the landed Trace (the FOLD
                // is the new named field).
                let fold_outcome = t3_fold_leaf(pair, &box_, seeds.len(), config);
                fold_ladder_census(&mut census, &fold_outcome, seeds.len());
                let fold = match fold_outcome {
                    FoldOutcome::Fold(cert) => Some(cert),
                    FoldOutcome::DefectZeroCrossings => {
                        census.t3a_assertions += 1;
                        None
                    }
                    FoldOutcome::Exhausted(_) => None,
                    FoldOutcome::NotApplicable => None,
                };
                if fold.is_some() {
                    census.fold_leaves += 1;
                }
                census.trace_leaves += 1;
                gate_push_leaf(
                    &mut leaves,
                    &mut census,
                    GateLeaf {
                        node,
                        cell: box_,
                        verdict: GateVerdict::Trace,
                        tag: Vec::new(),
                        seeds,
                        fold,
                    },
                );
            } else {
                // TOPO-T3-P2-G1 (P2/P2-C): more than two stored crossings need
                // the slice-uniqueness certificate before consecutive pairing is
                // sound. Refuse to pair without P2 (the spec's [0,3]x[1,2]
                // counterexample); a certified P2 pairs consecutively, else the
                // landed multi-arc reclassification to R stands.
                let p2 = p2_slice_unique(pair, &box_, config);
                let pairing = p2.as_ref().and_then(|cert| {
                    let crossings = crossing_enclosures(pair, &box_, &seeds, cert.direction);
                    match p2_pair_crossings(crossings) {
                        P2Pairing::Paired(_) => Some(()),
                        P2Pairing::Defect { .. } => None,
                    }
                });
                if pairing.is_some() {
                    census.p2_pairings += 1;
                    census.trace_leaves += 1;
                    gate_push_leaf(
                        &mut leaves,
                        &mut census,
                        GateLeaf {
                            node,
                            cell: box_,
                            verdict: GateVerdict::Trace,
                            tag: Vec::new(),
                            seeds,
                            fold: None,
                        },
                    );
                } else {
                    census.residual_multi_arc += 1;
                    gate_residual(pair, node, box_, &mut leaves, &mut census);
                }
            }
            continue;
        }
        // TOPO-T3-P2-G1 (T3): the fold rescue. A leaf that T1/faces cannot
        // certify but that carries exactly two stored crossings and passes
        // Krawczyk on H is a certified FOLD leaf; this REMOVES work from the
        // dovetail (it never adds). T3-A (success with zero crossings) is the
        // defect record only.
        let seeds = gate_dedup_seeds(roots.clone());
        let fold_outcome = t3_fold_leaf(pair, &box_, seeds.len(), config);
        fold_ladder_census(&mut census, &fold_outcome, seeds.len());
        match fold_outcome {
            FoldOutcome::Fold(cert) if seeds.len() == 2 => {
                census.fold_leaves += 1;
                census.trace_leaves += 1;
                gate_push_leaf(
                    &mut leaves,
                    &mut census,
                    GateLeaf {
                        node,
                        cell: box_,
                        verdict: GateVerdict::Trace,
                        tag: Vec::new(),
                        seeds,
                        fold: Some(cert),
                    },
                );
                continue;
            }
            FoldOutcome::DefectZeroCrossings => census.t3a_assertions += 1,
            _ => {}
        }
        // TOPO-GATE-BUDGETS (the Outcome C decision): under an r*-derived
        // adaptive budget, a Tangential leaf whose width is still above `h_T`
        // is SUBDIVIDED -- the spec GATE has no Tangential->R rule. Only
        // `width <= h_T` is the genuine fold/residual territory that routes to
        // R (as does the landed fixed budget, where `budget` is `None`).
        let tangential = classes
            .iter()
            .any(|class| matches!(class, GateFaceClass::Tangential));
        if tangential && tangential_routes_to_residual(params.budget.is_some(), width, params.h_min)
        {
            census.residual_tangential += 1;
            census.record_budget_refusal(width);
            gate_residual(pair, node, box_, &mut leaves, &mut census);
            continue;
        }
        if classes
            .iter()
            .any(|class| matches!(class, GateFaceClass::Capped))
        {
            census.residual_capped += 1;
            census.record_budget_refusal(width);
            gate_residual(pair, node, box_, &mut leaves, &mut census);
            continue;
        }
        if width <= params.h_min {
            census.residual_width += 1;
            census.record_budget_refusal(width);
            gate_residual(pair, node, box_, &mut leaves, &mut census);
            continue;
        }
        if census.nodes >= params.n_max {
            census.residual_nodes += 1;
            census.record_budget_refusal(width);
            gate_residual(pair, node, box_, &mut leaves, &mut census);
            continue;
        }
        let root_boxes: Vec<Box4> = roots.iter().map(|seed| seed.domain).collect();
        let (low, high, shifted, validated) =
            gate_validated_split(pair, &box_, &root_boxes, config, &mut cache, &mut census);
        census.splits += 1;
        if validated {
            census.validated_splits += 1;
        }
        if shifted {
            census.split_shifts += 1;
        }
        stack.push((node.child(false), low));
        stack.push((node.child(true), high));
    }
    if !census.smallest_width.is_finite() {
        census.smallest_width = 0.0;
    }
    // TOPO-T3-P2-G1 (G1/G2/G4): assemble the canonical graph over the gate's
    // terminal leaves and record the vertex and dangling-vertex counts.
    let leaf_tuples: Vec<(Box4, Vec<BoundarySeed>, bool)> = leaves
        .iter()
        .map(|leaf| {
            (
                leaf.cell,
                leaf.seeds.clone(),
                leaf.verdict == GateVerdict::Residual,
            )
        })
        .collect();
    let graph = assemble_gluing_graph(cell, &leaf_tuples);
    census.graph_vertices = graph.graph_vertices;
    census.graph_dangling = graph.graph_dangling;
    RecursiveGateOutcome { leaves, census }
}

/// TOPO-GATE-1: records one R leaf with its direction tag `K(L)`.
fn gate_residual<P: CharacteristicPair>(
    pair: &P,
    node: NodeKey,
    cell: Box4,
    leaves: &mut Vec<GateLeaf>,
    census: &mut RecursiveGateCensus,
) {
    let tag = gate_tag(pair, &cell);
    census.residual_leaves += 1;
    gate_push_leaf(
        leaves,
        census,
        GateLeaf {
            node,
            cell,
            verdict: GateVerdict::Residual,
            tag,
            seeds: Vec::new(),
            fold: None,
        },
    );
}

/// TOPO-GATE-1 / obligation O8: the unclipped residual certificate box for
/// `S_{e_k}`. The box is centred at the proposal `point` and is allowed to
/// cross the leaf's faces; it is clipped only to the margin-extended pair cell
/// (the same `face_margin` device the face solves use), never to the leaf.
pub fn residual_box_around(
    point: &Point4,
    radius: f64,
    cell: &Box4,
    config: CharacteristicConfig,
) -> Option<Box4> {
    let mut domain = [degenerate(0.0); 4];
    for axis in 0..4 {
        let lo = (point[axis] - radius).max(cell[axis][0] - config.face_margin);
        let hi = (point[axis] + radius).min(cell[axis][1] + config.face_margin);
        if lo > hi {
            return None;
        }
        domain[axis] = [lo, hi];
    }
    Some(domain)
}

// ---------------------------------------------------------------------------
// TOPO-T3-P2-G1 -- the fold leaf (T3), multi-crossing pairing (P2/P2-C), the
// 2-face exclusion (F2) and the canonical face store / gluing report (G1/G2/G4).
// ---------------------------------------------------------------------------

/// TOPO-T3-P2-G1 (F2): the typed outcome of the 2-face (codimension-2 box edge)
/// exclusion over one leaf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeExclusion {
    /// Every 2-face of the box certified `0 not-in [G]`.
    Excluded,
    /// Some 2-face's exclusion exhausted the shared face budget: the typed
    /// `edge_meets_z` outcome, routed to R exactly as a Tangential face.
    EdgeMeetsZ,
}

/// TOPO-T3-P2-G1 (F2): the six unordered free-axis pairs of a 4-box, canonical
/// order.
fn two_face_axes() -> [(usize, usize); 6] {
    let mut out = [(0usize, 0usize); 6];
    let mut slot = 0usize;
    for a in 0..4 {
        for b in (a + 1)..4 {
            out[slot] = (a, b);
            slot += 1;
        }
    }
    out
}

/// TOPO-T3-P2-G1 (F2): recursively certify `0 not-in [G]` on one codimension-2
/// edge box, subdividing the two free axes under the SHARED face budget
/// (`max_depth`/`max_nodes`/`min_width`). E3 guarantees termination when Z
/// misses the edge; an exhausted budget is `edge_meets_z`.
fn edge_exclusion_recurse<P: CharacteristicPair>(
    pair: &P,
    edge: &Box4,
    free: [usize; 2],
    roots: &[BoundarySeed],
    depth: u32,
    visited: &mut usize,
    config: CharacteristicConfig,
) -> bool {
    if *visited >= config.max_nodes {
        return false;
    }
    *visited += 1;
    // A 2-face carrying a certified crossing is already discharged by the
    // landed 3-face solve chain (the corner/edge root); F2 certifies the other
    // 2-faces, where (H) requires Z to be absent.
    if roots
        .iter()
        .any(|seed| enclosures_intersect(&seed.domain, edge))
    {
        return true;
    }
    if gate_empty(pair, edge) {
        return true;
    }
    let width = free
        .iter()
        .map(|&a| edge[a][1] - edge[a][0])
        .fold(0.0_f64, f64::max);
    if depth >= config.max_depth || width <= config.min_width {
        return false;
    }
    let mut axis = free[0];
    let mut best = edge[free[0]][1] - edge[free[0]][0];
    for &a in free.iter().skip(1) {
        let candidate = edge[a][1] - edge[a][0];
        if candidate > best {
            best = candidate;
            axis = a;
        }
    }
    let mid = iv_mid(edge[axis]);
    let mut low = *edge;
    let mut high = *edge;
    low[axis] = [edge[axis][0], mid];
    high[axis] = [mid, edge[axis][1]];
    edge_exclusion_recurse(pair, &low, free, roots, depth + 1, visited, config)
        && edge_exclusion_recurse(pair, &high, free, roots, depth + 1, visited, config)
}

/// TOPO-T3-P2-G1 (F2): certify Z off every 2-face (box edge) of `cell` that does
/// not carry a certified crossing. A 2-face whose exclusion exhausts the shared
/// face budget is the typed `edge_meets_z` outcome.
///
/// `outer` is the root domain `B0` when `cell` is a leaf of a subdivision: a
/// 2-face touching `∂B0` is excluded by A3 and is not re-certified (the landed
/// gate already tolerates the 3-face corner roots there). `None` certifies every
/// 2-face (the direct driver and the unit fixtures).
pub fn exclude_two_faces<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    roots: &[BoundarySeed],
    outer: Option<&Box4>,
    config: CharacteristicConfig,
) -> EdgeExclusion {
    let mut visited = 0usize;
    for (a, b) in two_face_axes() {
        let mut free = [0usize; 2];
        let mut slot = 0usize;
        for axis in 0..4 {
            if axis != a && axis != b {
                free[slot] = axis;
                slot += 1;
            }
        }
        for side_a in 0..2usize {
            for side_b in 0..2usize {
                let mut edge = *cell;
                edge[a] = degenerate(cell[a][side_a]);
                edge[b] = degenerate(cell[b][side_b]);
                if let Some(b0) = outer {
                    let on_outer = edge[a][0] == b0[a][0]
                        || edge[a][0] == b0[a][1]
                        || edge[b][0] == b0[b][0]
                        || edge[b][0] == b0[b][1];
                    if on_outer {
                        continue;
                    }
                }
                if !edge_exclusion_recurse(pair, &edge, free, roots, 0, &mut visited, config) {
                    return EdgeExclusion::EdgeMeetsZ;
                }
            }
        }
    }
    EdgeExclusion::Excluded
}

/// TOPO-T3-P2-G1 (P2): the certified slice-uniqueness data of one leaf.
#[derive(Debug, Clone, PartialEq)]
pub struct P2Certificate {
    /// The coordinate direction `d = e_{k*}` (S2(2): the best coordinate by
    /// `|tau_k(center)|`, never a general direction).
    pub direction: [f64; 4],
    /// The best coordinate index `k*`.
    pub axis: usize,
    /// The interval norm `||I - C M||_inf` over the enclosure.
    pub norm_inf: f64,
}

/// TOPO-T3-P2-G1 (P2/T3): the best coordinate direction `d = e_{k*}` by
/// `|tau_k(center)|` (the landed S2(2) rule, pre-made judgement 1).
pub fn best_coordinate_direction<P: CharacteristicPair>(pair: &P, cell: &Box4) -> [f64; 4] {
    let center = box_midpoint(cell);
    let jacobian = point_jacobian(pair, center);
    let tau = tau_star_point(&jacobian);
    let mut axis = 0usize;
    let mut best = tau[0].abs();
    for k in 1..4 {
        if tau[k].abs() > best {
            best = tau[k].abs();
            axis = k;
        }
    }
    let mut direction = [0.0_f64; 4];
    direction[axis] = 1.0;
    direction
}

/// TOPO-T3-D: the tangent-turning direction `d = Dτ·τ*` at the leaf centre, in
/// floats, normalized. `[Dτ]` is the landed interval cofactor-tangent gradient
/// ([`dtau_star_interval`] over the E4 differences); its midpoint and the
/// midpoint cofactor tangent give the float estimate (spec §0.2: the direction
/// is a float parameter and affects only which certificate succeeds). Returns
/// `None` when the tangent field is stationary to first order (the genuine B2
/// class): there is then no tangent-turning direction to try and the leaf falls
/// back to the landed R path with its direction record.
pub fn tangent_turning_direction<P: CharacteristicPair>(pair: &P, cell: &Box4) -> Option<[f64; 4]> {
    let center = box_midpoint(cell);
    let point = point_box(&center);
    let cleared = gate_cleared(pair, cell);
    let jacobian = if cleared {
        pair.cleared_jacobian(&point)
    } else {
        pair.jacobian(&point)
    };
    let hessian = if cleared {
        pair.cleared_hessian(&point)
    } else {
        pair.hessian(&point)
    };
    let dtau = dtau_star_interval(&jacobian, &hessian);
    let tau = tau_star_interval(&jacobian);
    let mut tangent = [0.0_f64; 4];
    for axis in 0..4 {
        tangent[axis] = iv_mid(tau[axis]);
    }
    let mut direction = [0.0_f64; 4];
    let mut norm2 = 0.0_f64;
    for axis in 0..4 {
        let mut sum = 0.0_f64;
        for variable in 0..4 {
            sum += iv_mid(dtau[axis][variable]) * tangent[variable];
        }
        direction[axis] = sum;
        norm2 += sum * sum;
    }
    let norm = norm2.sqrt();
    if !norm.is_finite() || norm <= f64::MIN_POSITIVE {
        return None;
    }
    for component in direction.iter_mut() {
        *component /= norm;
    }
    Some(direction)
}

/// TOPO-T3-D: the fold-direction ladder cap. The ladder is the landed best
/// coordinate, the remaining coordinate directions and the tangent-turning
/// direction; the cap bounds the Krawczyk steps per leaf (a typed
/// dodge-budget-class refusal, never a hang).
pub const FOLD_DIRECTION_LADDER_CAP: usize = 5;

/// TOPO-T3-P2-G1 (P2): the interval `4 x 4` product `C M` with `C` a float
/// matrix.
fn iv_mat_mul4(c: &[[f64; 4]; 4], m: &[[Interval; 4]; 4]) -> [[Interval; 4]; 4] {
    let mut out = [[degenerate(0.0); 4]; 4];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, entry) in row.iter_mut().enumerate() {
            let mut sum = degenerate(0.0);
            for k in 0..4 {
                sum = iv_add(sum, iv_mul(degenerate(c[i][k]), m[k][j]));
            }
            *entry = sum;
        }
    }
    out
}

/// TOPO-T3-P2-G1 (P2): the interval matrix `M = [[J](X); d^T]` through the
/// cleared Jacobian when it is admissible (the same zero set and sign).
fn p2_matrix<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    direction: [f64; 4],
) -> [[Interval; 4]; 4] {
    let jacobian = if gate_cleared(pair, cell) {
        pair.cleared_jacobian(cell)
    } else {
        pair.jacobian(cell)
    };
    let mut matrix = [[degenerate(0.0); 4]; 4];
    matrix[..3].copy_from_slice(&jacobian);
    for (slot, value) in matrix[3].iter_mut().enumerate() {
        *value = degenerate(direction[slot]);
    }
    matrix
}

/// TOPO-T3-P2-G1 (P2): certify the slice-uniqueness matrix `M` is regular by the
/// interval norm test `||I - C M||_inf < 1`, `C` the float inverse of the
/// midpoint. `None` when the float inverse fails or the test does not close.
pub fn p2_slice_unique<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    _config: CharacteristicConfig,
) -> Option<P2Certificate> {
    let direction = best_coordinate_direction(pair, cell);
    let axis = (0..4).find(|&k| direction[k] == 1.0).unwrap_or(0);
    let matrix = p2_matrix(pair, cell, direction);
    let midpoint = midpoint_matrix4(&matrix);
    let inverse = inverse4(&midpoint)?;
    let product = iv_mat_mul4(&inverse, &matrix);
    let mut norm = 0.0_f64;
    for (i, row) in product.iter().enumerate() {
        for (j, entry) in row.iter().enumerate() {
            let value = if i == j {
                iv_sub(*entry, degenerate(1.0))
            } else {
                *entry
            };
            norm = norm.max(value[0].abs()).max(value[1].abs());
        }
    }
    if norm < 1.0 {
        Some(P2Certificate {
            direction,
            axis,
            norm_inf: norm,
        })
    } else {
        None
    }
}

/// TOPO-T3-P2-G1 (P2-C): one stored crossing's `l_d` enclosure and T2-O label.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CrossingEnclosure {
    /// The stored global root id.
    pub id: u64,
    /// The `l_d = d . p` enclosure of the stored crossing box.
    pub value: Interval,
    /// T2-O label: `true` iff the arc ENTERS at this crossing.
    pub entry: bool,
}

/// TOPO-T3-P2-G1 (P2-C): the consecutive-pairing outcome.
#[derive(Debug, Clone, PartialEq)]
pub enum P2Pairing {
    /// The consecutive pairs `(0,1),(2,3),...` of the `l_d`-sorted crossings.
    Paired(Vec<(u64, u64)>),
    /// A defect: overlapping consecutive `l_d` enclosures (`overlapping`) or a
    /// non-alternating entry/exit label sequence (`alternation`); the payload is
    /// the offending index.
    Defect {
        /// The offending consecutive index.
        index: usize,
        /// Whether the failure is overlapping enclosures.
        overlapping: bool,
        /// Whether the failure is a non-alternating label sequence.
        alternation: bool,
    },
}

/// TOPO-T3-P2-G1 (P2-C): pair the stored crossings CONSECUTIVELY by their
/// `l_d` enclosures. The enclosures must be pairwise disjoint (P2 clause 2); the
/// T2-O entry/exit labels must alternate. A violation is the defect record,
/// never a silent pairing.
pub fn p2_pair_crossings(mut crossings: Vec<CrossingEnclosure>) -> P2Pairing {
    crossings.sort_by(|a, b| {
        a.value[0]
            .total_cmp(&b.value[0])
            .then(a.value[1].total_cmp(&b.value[1]))
            .then(a.id.cmp(&b.id))
    });
    if crossings.len() % 2 != 0 {
        return P2Pairing::Defect {
            index: crossings.len().saturating_sub(1),
            overlapping: false,
            alternation: false,
        };
    }
    for index in 0..crossings.len().saturating_sub(1) {
        if !(crossings[index].value[1] < crossings[index + 1].value[0]) {
            return P2Pairing::Defect {
                index,
                overlapping: true,
                alternation: true,
            };
        }
        if crossings[index].entry == crossings[index + 1].entry {
            return P2Pairing::Defect {
                index,
                overlapping: false,
                alternation: false,
            };
        }
    }
    let mut pairs = Vec::with_capacity(crossings.len() / 2);
    for chunk in crossings.chunks_exact(2) {
        pairs.push((chunk[0].id, chunk[1].id));
    }
    P2Pairing::Paired(pairs)
}

/// TOPO-T3-P2-G1 (P2-C): the `l_d` enclosures and T2-O labels of the stored
/// crossings of one leaf face list.
pub fn crossing_enclosures<P: CharacteristicPair>(
    pair: &P,
    _cell: &Box4,
    seeds: &[BoundarySeed],
    direction: [f64; 4],
) -> Vec<CrossingEnclosure> {
    seeds
        .iter()
        .enumerate()
        .map(|(index, seed)| {
            let mut value = degenerate(0.0);
            for axis in 0..4 {
                value = iv_add(
                    value,
                    iv_mul(degenerate(direction[axis]), seed.domain[axis]),
                );
            }
            let face_axis = seed.face / 2;
            let side = seed.face % 2;
            let outward = if side == 0 { -1.0 } else { 1.0 };
            let jacobian = point_jacobian(pair, seed.point);
            let tau = tau_star_point(&jacobian);
            let exits = tau[face_axis] * outward > 0.0;
            CrossingEnclosure {
                id: index as u64 + 1,
                value,
                entry: !exits,
            }
        })
        .collect()
}

/// TOPO-T3-D: the rung of the fold-direction ladder that produced a
/// certificate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoldDirectionRung {
    /// The S2(2) best coordinate `d = e_{k*}` (the landed first rung).
    BestCoordinate,
    /// A remaining coordinate direction `d = e_k`, tried in canonical order
    /// after `e_{k*}` (the landed fallback, retained).
    CoordinateFallback,
    /// The tangent-turning direction `d = Dτ·τ*` normalized (TOPO-T3-D).
    TangentTurning,
}

/// TOPO-T3-D: the fold-direction ladder record. This is the B2 detector: a
/// two-crossing leaf whose every attempted direction failed carries the exact
/// direction list and rung order here.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FoldDirectionRecord {
    /// The directions attempted, in ladder order.
    pub directions: Vec<[f64; 4]>,
    /// The rung of each attempt (parallel to `directions`).
    pub rungs: Vec<FoldDirectionRung>,
    /// The number of ladder attempts (`== directions.len()`).
    pub attempts: usize,
    /// The rung that certified, when one did.
    pub certified_rung: Option<FoldDirectionRung>,
    /// The index of the certifying attempt, when one did.
    pub certified_index: Option<usize>,
}

/// TOPO-T3-P2-G1 (T3): the certified fold-leaf data.
#[derive(Debug, Clone, PartialEq)]
pub struct FoldCertificate {
    /// The unique `H`-zero (the strict extremum), the Krawczyk image midpoint.
    pub point: Point4,
    /// The extremum's certificate box ([`residual_box_around`], O8 semantics).
    pub domain: Box4,
    /// The direction `d` whose `H = (G, d·τ)` certified.
    pub direction: [f64; 4],
    /// TOPO-T3-D: the ladder rung that certified.
    pub rung: FoldDirectionRung,
    /// TOPO-T3-D: the number of ladder attempts made.
    pub attempts: usize,
}

/// TOPO-T3-P2-G1 (T3): the typed outcome of the fold attempt.
#[derive(Debug, Clone, PartialEq)]
pub enum FoldOutcome {
    /// A certified single-arc fold leaf with `|Z ∩ ∂X| = 2`.
    Fold(FoldCertificate),
    /// T3-A: Krawczyk on `H` succeeded with ZERO stored crossings: a defect
    /// record, never a verdict.
    DefectZeroCrossings,
    /// TOPO-T3-D: the ladder exhausted every attempted direction without a
    /// closing containment. The typed dodge-budget-class refusal, carrying the
    /// B2 direction record. The leaf routes to R exactly as the landed
    /// `NotApplicable` did.
    Exhausted(FoldDirectionRecord),
    /// The H-Krawczyk containment closed with a crossing count that is not two:
    /// not a fold (the landed routing stands).
    NotApplicable,
}

/// TOPO-T3-P2-G1 (T3): the interval `4 x 4` Jacobian of `H = (G, g)` with
/// `g = d . tau`, through the cleared map when it is admissible. `[grad g]` is
/// the landed interval AD over the E4 differences
/// ([`psi_gradient_minors_from`] / [`dtau_star_interval`]).
fn t3_square_jacobian<P: CharacteristicPair>(
    pair: &P,
    direction: [f64; 4],
    domain: &Box4,
) -> [[Interval; 4]; 4] {
    let cleared = gate_cleared(pair, domain);
    let jacobian = if cleared {
        pair.cleared_jacobian(domain)
    } else {
        pair.jacobian(domain)
    };
    let hessian = if cleared {
        pair.cleared_hessian(domain)
    } else {
        pair.hessian(domain)
    };
    let gradient = psi_gradient_minors_from(direction, &jacobian, &hessian);
    let mut matrix = [[degenerate(0.0); 4]; 4];
    matrix[..3].copy_from_slice(&jacobian);
    matrix[3].copy_from_slice(&gradient);
    matrix
}

/// TOPO-T3-P2-G1 (T3): one fold certificate attempt for a single coordinate
/// direction `d`. Krawczyk on `H = (G, d.tau)` over `cell`; `Some` when the
/// containment closes, with the extremum's certificate box.
fn t3_certify<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    direction: [f64; 4],
    config: CharacteristicConfig,
) -> Option<FoldCertificate> {
    let midpoint = box_midpoint(cell);
    let center_residual = if gate_cleared(pair, cell) {
        pair.cleared_residual_interval(&point_box(&midpoint))
    } else {
        pair.residual_interval(&point_box(&midpoint))
    };
    let center_psi = psi_interval(
        pair,
        direction,
        &point_box(&midpoint),
        SeedRoute::Minors,
        config,
    );
    let center = [
        center_residual[0],
        center_residual[1],
        center_residual[2],
        center_psi,
    ];
    let jacobian = t3_square_jacobian(pair, direction, cell);
    let image = krawczyk4(&center, &jacobian, cell)?;
    if !krawczyk_certifies(&image, cell) {
        return None;
    }
    let mut root = [0.0_f64; 4];
    for (axis, slot) in root.iter_mut().enumerate() {
        *slot = 0.5 * image[axis][0] + 0.5 * image[axis][1];
    }
    let mut radius = 0.0_f64;
    for interval in image {
        radius = radius.max(0.5 * (interval[1] - interval[0]));
    }
    let domain =
        residual_box_around(&root, radius.max(DERIVED_RADIUS_FLOOR), cell, config).unwrap_or(*cell);
    Some(FoldCertificate {
        point: root,
        domain,
        direction,
        rung: FoldDirectionRung::BestCoordinate,
        attempts: 0,
    })
}

/// TOPO-T3-D: the fold-direction ladder. Rung 1 is the S2(2) best coordinate
/// `d = e_{k*}` (the landed first rung, unchanged). Rung 2..4 are the remaining
/// coordinate directions in canonical order (the landed fallback, retained so
/// the landed fold fixture's certified direction is byte-identical). Rung 5 is
/// the general tangent-turning direction `d = Dτ·τ*` (the generalized
/// direction, spec §0.2: every `d` is a sound parameter). The ladder is bounded
/// by `FOLD_DIRECTION_LADDER_CAP` Krawczyk steps; exceeding it is a typed
/// `Exhausted` record, never a hang. The first closing containment certifies; a
/// closing containment with zero crossings is the T3-A defect, never a verdict.
pub fn t3_fold_leaf<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    crossings: usize,
    config: CharacteristicConfig,
) -> FoldOutcome {
    let preferred = best_coordinate_direction(pair, cell);
    let preferred_axis = (0..4).find(|&k| preferred[k] == 1.0).unwrap_or(0);
    let mut directions: Vec<([f64; 4], FoldDirectionRung)> =
        vec![(preferred, FoldDirectionRung::BestCoordinate)];
    for axis in 0..4 {
        if axis != preferred_axis {
            let mut direction = [0.0_f64; 4];
            direction[axis] = 1.0;
            directions.push((direction, FoldDirectionRung::CoordinateFallback));
        }
    }
    if let Some(tangent) = tangent_turning_direction(pair, cell) {
        directions.push((tangent, FoldDirectionRung::TangentTurning));
    }
    directions.truncate(FOLD_DIRECTION_LADDER_CAP);
    t3_fold_leaf_over(pair, cell, crossings, config, &directions)
}

/// TOPO-T3-D: the ladder core over an explicit rung list. Each rung costs one
/// Krawczyk step; the first closing containment certifies and every attempted
/// rung is recorded. When the list exhausts without a closure the typed
/// [`FoldOutcome::Exhausted`] carries the direction record (the B2 detector).
pub fn t3_fold_leaf_over<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    crossings: usize,
    config: CharacteristicConfig,
    directions: &[([f64; 4], FoldDirectionRung)],
) -> FoldOutcome {
    let mut record = FoldDirectionRecord::default();
    for (index, (direction, rung)) in directions.iter().enumerate() {
        record.directions.push(*direction);
        record.rungs.push(*rung);
        record.attempts = record.directions.len();
        let Some(cert) = t3_certify(pair, cell, *direction, config) else {
            continue;
        };
        if crossings == 0 {
            return FoldOutcome::DefectZeroCrossings;
        }
        record.certified_rung = Some(*rung);
        record.certified_index = Some(index);
        if crossings == 2 {
            return FoldOutcome::Fold(FoldCertificate {
                rung: *rung,
                attempts: record.attempts,
                ..cert
            });
        }
        return FoldOutcome::NotApplicable;
    }
    FoldOutcome::Exhausted(record)
}

/// TOPO-T3-P2-G1 (G1): one canonical stored crossing with its global root ID.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredCrossingRoot {
    /// The global root id (a u64 sequence number assigned at first solve,
    /// canonical by first observation order).
    pub id: u64,
    /// A representative certified point.
    pub point: Point4,
    /// The certified enclosure.
    pub domain: Box4,
    /// Whether the crossing lies on an outer face of `B0`.
    pub on_boundary: bool,
}

/// TOPO-T3-P2-G1 (G2/G4): the assembled topology graph of one pair.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GluingReport {
    /// The stored crossings with global root IDs (canonical order).
    pub vertices: Vec<StoredCrossingRoot>,
    /// The certified arcs as global-ID endpoint pairs.
    pub edges: Vec<(u64, u64)>,
    /// The dangling vertices (degree below the gluing degree).
    pub dangling: Vec<u64>,
    /// The REFUSED leaves present.
    pub refused_leaves: usize,
    /// The vertex count.
    pub graph_vertices: usize,
    /// The dangling-vertex count.
    pub graph_dangling: usize,
    /// Whether the G2 gluing invariant was asserted (no REFUSED leaves).
    pub gluing_asserted: bool,
}

/// TOPO-T3-P2-G1 (G1): whether a stored crossing lies on an outer face of `b0`.
fn crossing_on_boundary(b0: &Box4, seed: &BoundarySeed) -> bool {
    (0..4).any(|axis| face_of_interval(b0, axis, &seed.domain).is_some())
}

/// TOPO-T3-P2-G1 (G1/G2/G4): assemble the canonical topology graph from an
/// explicit leaf list. Each entry is `(cell, certified crossings, refused)`.
/// Crossings are interned by enclosure intersection, so two leaves sharing a
/// face reference the SAME global root id (invariant I1). With any REFUSED leaf
/// present the vertices left below their gluing degree are reported dangling
/// (G4); with none, the G2 gluing invariant is asserted.
pub fn assemble_gluing_graph(
    b0: &Box4,
    leaves: &[(Box4, Vec<BoundarySeed>, bool)],
) -> GluingReport {
    let mut report = GluingReport::default();
    let mut interned: Vec<(Box4, u64)> = Vec::new();
    let mut degree: Vec<usize> = Vec::new();
    for (_cell, seeds, refused) in leaves {
        if *refused {
            report.refused_leaves += 1;
            continue;
        }
        let mut ids: Vec<u64> = Vec::with_capacity(seeds.len());
        for seed in seeds {
            let existing = interned
                .iter()
                .position(|(domain, _)| enclosures_intersect(domain, &seed.domain));
            let id = match existing {
                Some(position) => interned[position].1,
                None => {
                    let id = report.vertices.len() as u64 + 1;
                    interned.push((seed.domain, id));
                    report.vertices.push(StoredCrossingRoot {
                        id,
                        point: seed.point,
                        domain: seed.domain,
                        on_boundary: crossing_on_boundary(b0, seed),
                    });
                    degree.push(0);
                    id
                }
            };
            ids.push(id);
        }
        if ids.len() == 2 {
            let (a, b) = (ids[0], ids[1]);
            report.edges.push((a, b));
            degree[(a - 1) as usize] += 1;
            degree[(b - 1) as usize] += 1;
        }
    }
    report.graph_vertices = report.vertices.len();
    if report.refused_leaves > 0 {
        for (position, vertex) in report.vertices.iter().enumerate() {
            let expected = if vertex.on_boundary { 1 } else { 2 };
            if degree[position] < expected {
                report.dangling.push(vertex.id);
            }
        }
    }
    report.graph_dangling = report.dangling.len();
    report.gluing_asserted = report.refused_leaves == 0;
    report
}

/// TOPO-T3-P2-G1 (G1/G2/G4): run the recursive certified gate on `cell` and
/// assemble the canonical topology graph from its terminal leaves.
pub fn assemble_gluing_report<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    config: CharacteristicConfig,
    params: RecursiveGateParams,
) -> GluingReport {
    let gate = recursive_certified_gate(pair, cell, config, params);
    let leaves: Vec<(Box4, Vec<BoundarySeed>, bool)> = gate
        .leaves
        .iter()
        .map(|leaf| {
            (
                leaf.cell,
                leaf.seeds.clone(),
                leaf.verdict == GateVerdict::Residual,
            )
        })
        .collect();
    assemble_gluing_graph(cell, &leaves)
}

/// TOPO-GATE-1 (amended attempt 0002): the production seam that supersedes the
/// FIRST-1 seed-local subdivision recursion with the recursive certified gate.
/// The gate's node-aligned E/T/R leaves map onto the landed
/// [`SeedSubdivPartition`] (Empty -> E, Trace -> T, Residual -> U) and the
/// landed [`SeedSubdivOutcome`] (`Unfinished` on any R leaf), so the
/// Dovetail(U) domain, the ledger and the typed refusal semantics are
/// byte-identical downstream; the dovetail is never edited. Each terminal
/// leaf's face outcome is replayed through the active per-pair shared-face
/// memo ([`boundary_seeds_inner`]), so the ledger sees the same leaf boundary
/// observations the FIRST-1 recursion produced and the gate's own face solves
/// hit the same memo. The canonical direction order is unchanged (C1: the
/// K(L) tag is trial-order metadata only).
#[doc(hidden)]
pub fn recursive_gate_partition<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    config: CharacteristicConfig,
    params: RecursiveGateParams,
) -> (
    SeedSubdivOutcome,
    SeedSubdivPartition,
    SeedSubdivCensus,
    RecursiveGateCensus,
) {
    SEED_PROBE_GATE_PARTITIONS.fetch_add(1, Ordering::Relaxed);
    // TOPO-GATE-BUDGETS: the per-pair computed r*-derived budget, when the
    // adapter owns the exact control net; otherwise the passed (landed) budget.
    let effective = match gate_budgets(pair, cell) {
        Some(budget) => RecursiveGateParams {
            h_min: budget.h_min,
            n_max: budget.node_ceiling,
            budget: Some(budget),
        },
        None => params,
    };
    let gate = recursive_certified_gate(pair, cell, config, effective);
    // LP-GATE-DIAG-5: armed only under LOOK_TRACE (or the explicit test hook);
    // the per-pair gate diagnostic drains deltas from this gate outcome and
    // probes each residual leaf on a cloned box. Unarmed runs are byte-identical.
    if seed_probe_diag_on() {
        accumulate_gate_diag(pair, &gate, &effective, config);
    }
    let mut partition = SeedSubdivPartition::default();
    let mut boundaries: Vec<(Box4, BoundaryOutcome)> = Vec::new();
    let subdiv = SeedSubdivCensus {
        gate_calls: gate.census.nodes,
        children: gate.census.nodes,
        subdivisions: gate.census.splits,
        split_shifts: gate.census.split_shifts,
        resolved: gate.census.trace_leaves,
        certified_empty: gate.census.empty_leaves,
        unfinished: gate.census.residual_leaves,
        depth_ceiling: gate.census.residual_width,
        node_ceiling: gate.census.residual_nodes,
        ..SeedSubdivCensus::default()
    };
    let mut any_residual = false;
    let mut any_trace = false;
    for leaf in &gate.leaves {
        let leaf_boundary = boundary_seeds_inner(pair, &leaf.cell, config);
        ledger_observe_leaf(&leaf.cell, &leaf_boundary);
        match leaf.verdict {
            GateVerdict::Empty => partition.empty.push((leaf.node, leaf.cell)),
            GateVerdict::Trace => {
                any_trace = true;
                partition.resolved.push((leaf.node, leaf.cell));
                boundaries.push((leaf.cell, leaf_boundary));
            }
            GateVerdict::Residual => {
                any_residual = true;
                partition.unfinished.push((leaf.node, leaf.cell));
            }
        }
    }
    let outcome = if any_residual {
        SeedSubdivOutcome::Unfinished
    } else if any_trace {
        SeedSubdivOutcome::Resolved { boundaries }
    } else {
        SeedSubdivOutcome::CertifiedEmpty
    };
    (outcome, partition, subdiv, gate.census)
}

/// TOPO-GATE-1: folds the recursive gate census into the seed census
/// (append-only key order; the counters the acceptance run ships).
#[cfg(not(test))]
fn fold_gate_census(census: &mut SeedCensus, source: &RecursiveGateCensus) {
    census.gate_nodes += source.nodes;
    census.gate_empty_leaves += source.empty_leaves;
    census.gate_trace_leaves += source.trace_leaves;
    census.gate_residual_leaves += source.residual_leaves;
    census.gate_face_solves += source.face_solves;
    census.gate_face_cache_hits += source.face_cache_hits;
    if source.max_depth > census.gate_max_depth {
        census.gate_max_depth = source.max_depth;
    }
    census.gate_smallest_width_bits =
        min_width_bits(census.gate_smallest_width_bits, source.smallest_width);
    census.gate_dodge_candidates += source.dodge_candidates_tried;
    census.gate_dodge_rounds += source.dodge_rounds;
    census.gate_dodge_budget_refusals += source.dodge_budget_refusals;
    census.gate_dodge_accepted_index = source.dodge_accepted_index;
    census.gate_totality_records += source.totality_records.len();
    census.fold_leaves += source.fold_leaves;
    census.p2_pairings += source.p2_pairings;
    census.edge_exclusions += source.edge_exclusions;
    census.t3a_assertions += source.t3a_assertions;
    census.gate_residual_edge_meets_z += source.residual_edge_meets_z;
    census.graph_vertices += source.graph_vertices;
    census.graph_dangling += source.graph_dangling;
    census.fold_direction_attempts += source.fold_direction_attempts;
    census.fold_direction_coordinate_certified += source.fold_direction_coordinate_certified;
    census.fold_direction_tangent_certified += source.fold_direction_tangent_certified;
    census.fold_direction_exhausted += source.fold_direction_exhausted;
    // TOPO-GATE-BUDGETS: the per-pair computed budget (the first active record).
    if let Some(budget) = source.budget {
        if census.gate_budget_r_star_bits == 0 {
            census.gate_budget_r_star_bits = budget.r_star_bits();
            census.gate_budget_depth_ceiling = budget.depth_ceiling;
            census.gate_budget_node_ceiling = budget.node_ceiling;
        }
    }
    census.gate_budget_min_refusal_width_bits = min_width_bits(
        census.gate_budget_min_refusal_width_bits,
        f64::from_bits(source.budget_min_refusal_width_bits()),
    );
}

/// TOPO-GATE-1: the order-preserving minimum of two width bit patterns (the
/// empirical `h_T` accumulator). `0` is the empty sentinel.
fn min_width_bits(current: u64, width: f64) -> u64 {
    if !width.is_finite() || width <= 0.0 {
        return current;
    }
    if current == 0 || width < f64::from_bits(current) {
        width.to_bits()
    } else {
        current
    }
}

// ---------------------------------------------------------------------------
// The boundary face solve.
// ---------------------------------------------------------------------------

/// The outcome of one face solve.
#[derive(Debug, Clone, PartialEq)]
pub enum FaceSolve {
    /// A certified root on the face.
    Root { point: Point4, domain: Box4 },
    /// The contact arc arrives tangentially.
    Nontransverse,
    /// No root on this face.
    None,
}

/// LP-L2-FLOAT-PROPOSERS: the per-face float-proposal / interval-decision split
/// census. The float Newton only ever proposes a box; `krawczyk3` +
/// `krawczyk_certifies` decides. A wrong proposal costs one failed containment
/// check and can never produce a false certificate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FaceSolveCensus {
    /// The float `3 x 3` Newton proposals attempted.
    pub newton_proposals: usize,
    /// The proposals that converged in f64.
    pub newton_converged: usize,
    /// The converged proposals whose Krawczyk containment did not close.
    pub newton_containment_failed: usize,
    /// The interval B&B nodes visited by the fallback arm.
    pub interval_nodes: usize,
    /// Whether the fallback arm hit the node cap before exhausting.
    pub interval_capped: usize,
    /// The wall time of the float-proposal arm, microseconds.
    pub newton_us: u64,
    /// The wall time of the interval fallback arm, microseconds.
    pub interval_us: u64,
    /// LP-S1-MEASUREMENT-SHIM: the B&B nodes closed by a certified-empty /
    /// certified-pruned verdict.
    pub nodes_pruned_certified: usize,
    /// LP-S1-MEASUREMENT-SHIM: the B&B nodes dropped at the resolution floor
    /// (the `max_depth` / `min_width` `continue`), neither root nor
    /// certified-empty.
    pub nodes_dropped_at_floor: usize,
    /// LP-W3-CONTRACTION: the iterated interval-Newton/Krawczyk contraction
    /// steps applied to this face's free box before the B&B.
    pub contraction_steps: usize,
    /// LP-W3-CONTRACTION: whether the contraction certified the free box empty
    /// (a certified face exclusion, counted as a pruned-certified node).
    pub contraction_excluded: usize,
    /// LP-W3-CONTRACTION: whether the contraction strictly shrank the free box
    /// before the B&B.
    pub contraction_tightened: usize,
    /// LP-W4-RADIUS-SELECT: the derived-radius first hits on this face.
    pub radius_selected_hits: usize,
    /// LP-W4-RADIUS-SELECT: the derived-radius attempts on this face that
    /// missed and so spun the landed ladder unchanged.
    pub radius_ladder_spins: usize,
}

impl FaceSolveCensus {
    /// LP-S1-MEASUREMENT-SHIM: whether this face's B&B exhausted the domain
    /// without hitting the node cap and without dropping a node at the
    /// resolution floor. The derived exhaustiveness flag the absence theorem
    /// consumes.
    pub fn exhaustive(&self) -> bool {
        self.interval_capped == 0 && self.nodes_dropped_at_floor == 0
    }
}

/// Solves one codimension-1 face with the "float proposes, interval decides"
/// split (LP-L2-FLOAT-PROPOSERS): a `3 x 3` plain-f64 Newton proposes from
/// canonical free-box seeds, and the landed interval Krawczyk certificate
/// decides. Exposed so the LP-L2 suite can assert the split on one face in
/// isolation; the certified result is bit-identical to [`solve_face_interval`].
pub fn solve_face<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    axis: usize,
    fixed: f64,
    config: CharacteristicConfig,
) -> FaceSolve {
    solve_face_counted(pair, cell, axis, fixed, config).0
}

/// LP-L2-FLOAT-PROPOSERS: [`solve_face`] with the split census. The float arm
/// runs first; if no proposal certifies, the unchanged interval B&B
/// ([`solve_face_interval`]) runs as the exhaustion-completeness fallback and
/// the host of the tangency classifier.
pub fn solve_face_counted<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    axis: usize,
    fixed: f64,
    config: CharacteristicConfig,
) -> (FaceSolve, FaceSolveCensus) {
    let free = free_axes3(axis);
    let initial = free.map(|a| {
        [
            cell[a][0] - config.face_margin,
            cell[a][1] + config.face_margin,
        ]
    });
    let mut census = FaceSolveCensus::default();

    let newton_clock = std::time::Instant::now();
    let mut whole_box_tried = false;
    for start in face_seed_starts(&initial) {
        census.newton_proposals += 1;
        let Some((proposal, correction)) = face_polish(pair, axis, fixed, &free, start) else {
            continue;
        };
        census.newton_converged += 1;
        let root = point4_free(axis, fixed, &free, &proposal);
        if !point_in_domain(&root, cell) {
            continue;
        }
        // The certificate decides. The whole free box is tried first: it is the
        // depth-0 node the interval arm would test, so a fixture the interval
        // arm certifies at depth 0 keeps a bit-identical enclosure. The landed
        // radius ladder (the `polish` / `box_around` pattern) follows.
        let mut candidates: Vec<[Interval; 3]> = Vec::with_capacity(5);
        let mut derived_index: Option<usize> = None;
        if !whole_box_tried {
            whole_box_tried = true;
            candidates.push(initial);
        }
        // LP-W4-RADIUS-SELECT: the derived radius, tested before the ladder. A
        // miss falls through to the ladder unchanged (A2's retraction).
        if let Some(domain) = box_around(&root, derived_radius(correction), cell) {
            derived_index = Some(candidates.len());
            candidates.push(free_box3(&domain, &free));
        }
        for radius in [1.0e-6_f64, 1.0e-4, 1.0e-2] {
            if let Some(domain) = box_around(&root, radius, cell) {
                candidates.push(free_box3(&domain, &free));
            }
        }
        for (index, free_box) in candidates.into_iter().enumerate() {
            let full = full_box4(axis, fixed, &free, &free_box);
            let jacobian = pair.jacobian(&full);
            let minor = free_minor3(&jacobian, &free);
            let center = pair.residual_interval(&degenerate_box4(axis, fixed, &free, &free_box));
            let certified = krawczyk3(&center, &minor, &free_box)
                .filter(|image| krawczyk_certifies(image, &free_box))
                .and_then(|image| {
                    let point = certified_point4(axis, fixed, &free, &image);
                    if point_in_domain(&point, cell) {
                        let domain = certified_domain4(axis, fixed, &free, &image);
                        Some(FaceSolve::Root { point, domain })
                    } else {
                        None
                    }
                });
            if let Some(solved) = certified {
                if derived_index == Some(index) {
                    census.radius_selected_hits += 1;
                }
                census.newton_us = newton_clock.elapsed().as_micros() as u64;
                return (solved, census);
            }
            if derived_index == Some(index) {
                census.radius_ladder_spins += 1;
            }
            census.newton_containment_failed += 1;
        }
    }
    census.newton_us = newton_clock.elapsed().as_micros() as u64;

    let (solved, interval) = solve_face_interval(pair, cell, axis, fixed, config);
    census.interval_nodes = interval.interval_nodes;
    census.interval_capped = interval.interval_capped;
    census.interval_us = interval.interval_us;
    census.nodes_pruned_certified = interval.nodes_pruned_certified;
    census.nodes_dropped_at_floor = interval.nodes_dropped_at_floor;
    census.contraction_steps = interval.contraction_steps;
    census.contraction_excluded = interval.contraction_excluded;
    census.contraction_tightened = interval.contraction_tightened;
    (solved, census)
}

/// TOPO-GATE-0-FACE-COMPLETE: [`solve_face_counted`] with the complete per-face
/// outcome. The float arm proposes from every canonical start and now KEEPS
/// every certified proposal (deduplicated by enclosure intersection) instead of
/// stopping at the first; the complete-list interval B&B
/// ([`solve_face_interval_roots`]) then still runs as the exhaustive completion
/// and adds any root the float arm missed. The derived-radius device counters
/// keep the landed single-hit semantics (only the first certified proposal
/// counts), so no landed counter expectation moves. The face's `nontransverse`
/// flag is the pre-packet first-terminal classification (set only when a
/// tangential arrival precedes every certified root), so the pair-level refusal
/// verdict is unchanged while the root list is complete.
fn solve_face_counted_roots<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    axis: usize,
    fixed: f64,
    config: CharacteristicConfig,
) -> (FaceOutcome, FaceSolveCensus) {
    let free = free_axes3(axis);
    let initial = free.map(|a| {
        [
            cell[a][0] - config.face_margin,
            cell[a][1] + config.face_margin,
        ]
    });
    let mut census = FaceSolveCensus::default();
    let mut roots: Vec<FaceRoot> = Vec::new();

    let newton_clock = std::time::Instant::now();
    let mut whole_box_tried = false;
    // The derived-radius device counters keep the landed single-hit semantics:
    // only the first certified proposal counts (the landed arm stopped there).
    let mut radius_counted = false;
    for start in face_seed_starts(&initial) {
        census.newton_proposals += 1;
        let Some((proposal, correction)) = face_polish(pair, axis, fixed, &free, start) else {
            continue;
        };
        census.newton_converged += 1;
        let root = point4_free(axis, fixed, &free, &proposal);
        if !point_in_domain(&root, cell) {
            continue;
        }
        // The whole free box is tried first (the depth-0 node the interval arm
        // would test), then the landed radius ladder.
        let mut candidates: Vec<[Interval; 3]> = Vec::with_capacity(5);
        let mut derived_index: Option<usize> = None;
        if !whole_box_tried {
            whole_box_tried = true;
            candidates.push(initial);
        }
        if let Some(domain) = box_around(&root, derived_radius(correction), cell) {
            derived_index = Some(candidates.len());
            candidates.push(free_box3(&domain, &free));
        }
        for radius in [1.0e-6_f64, 1.0e-4, 1.0e-2] {
            if let Some(domain) = box_around(&root, radius, cell) {
                candidates.push(free_box3(&domain, &free));
            }
        }
        for (index, free_box) in candidates.into_iter().enumerate() {
            let full = full_box4(axis, fixed, &free, &free_box);
            let jacobian = pair.jacobian(&full);
            let minor = free_minor3(&jacobian, &free);
            let center = pair.residual_interval(&degenerate_box4(axis, fixed, &free, &free_box));
            let certified = krawczyk3(&center, &minor, &free_box)
                .filter(|image| krawczyk_certifies(image, &free_box))
                .and_then(|image| {
                    let point = certified_point4(axis, fixed, &free, &image);
                    if point_in_domain(&point, cell) {
                        let domain = certified_domain4(axis, fixed, &free, &image);
                        Some(FaceRoot { point, domain })
                    } else {
                        None
                    }
                });
            if let Some(solved) = certified {
                if !radius_counted {
                    if derived_index == Some(index) {
                        census.radius_selected_hits += 1;
                    }
                    radius_counted = true;
                }
                if !roots
                    .iter()
                    .any(|existing| enclosures_intersect(&existing.domain, &solved.domain))
                {
                    roots.push(solved);
                }
                // One root per float seed; the remaining starts may reach
                // further roots. The interval B&B below is the exhaustive
                // completion.
                break;
            }
            if !radius_counted && derived_index == Some(index) {
                census.radius_ladder_spins += 1;
            }
            census.newton_containment_failed += 1;
        }
    }
    census.newton_us = newton_clock.elapsed().as_micros() as u64;
    let newton_roots_certified = !roots.is_empty();

    let (interval_roots, first_event, interval) =
        solve_face_interval_roots(pair, cell, axis, fixed, config);
    census.interval_nodes = interval.interval_nodes;
    census.interval_capped = interval.interval_capped;
    census.interval_us = interval.interval_us;
    census.nodes_pruned_certified = interval.nodes_pruned_certified;
    census.nodes_dropped_at_floor = interval.nodes_dropped_at_floor;
    census.contraction_steps = interval.contraction_steps;
    census.contraction_excluded = interval.contraction_excluded;
    census.contraction_tightened = interval.contraction_tightened;
    for root in interval_roots {
        if !roots
            .iter()
            .any(|existing| enclosures_intersect(&existing.domain, &root.domain))
        {
            roots.push(root);
        }
    }
    let nontransverse = !newton_roots_certified && matches!(first_event, FaceSolve::Nontransverse);
    (
        FaceOutcome {
            roots,
            nontransverse,
        },
        census,
    )
}

// ---------------------------------------------------------------------------
// LP-W3-CONTRACTION -- the iterated interval-Newton/Krawczyk domain contraction.
// ---------------------------------------------------------------------------

/// LP-W3-CONTRACTION: the pre-decided iteration cap of the iterated
/// interval-Newton/Krawczyk domain contraction. A small fixed constant: the
/// contraction is a monotone domain reduction re-applied to a shrinking box,
/// never a containment verdict retried across radii (the radius ladder stays
/// dead), so the cap only bounds the work when the interval enclosure reaches a
/// fixed point before the box empties.
pub const CONTRACTION_MAX_STEPS: u32 = 8;

/// LP-W3-CONTRACTION: the outcome of the iterated interval-Newton/Krawczyk
/// contraction of one face's free `3`-box.
#[derive(Debug, Clone, PartialEq)]
pub struct FaceContraction {
    /// The contracted free box: the original box intersected with every
    /// contraction step's Krawczyk enclosing region.
    pub domain: [Interval; 3],
    /// The contraction steps actually applied.
    pub steps: usize,
    /// Whether the box emptied: a certified exclusion (no root of the face
    /// system lies in the original free box), sound by interval-Newton
    /// containment.
    pub excluded: bool,
    /// Whether at least one step strictly shrank the box.
    pub tightened: bool,
    /// Whether a step's Krawczyk containment closed (`K(X) subset int(X)`): the
    /// current box carries a certified root and is handed unchanged to the
    /// existing face certification.
    pub certified: bool,
}

/// LP-W3-CONTRACTION: iterates the landed interval-Newton/Krawczyk containment
/// on one face's free `3 x 3` system.
///
/// Each step computes the Krawczyk image
/// `K(X) = m - Y F(m) + (I - Y J(X))(X - m)` with `Y` the float inverse of the
/// midpoint free minor and intersects the old box with it. Every root of the
/// face system in `X` lies in `K(X)`, so the intersection still contains every
/// root: the contraction can only SHRINK the search domain, never lose one. The
/// loop stops on
///
/// * an empty intersection -- a certified exclusion (no root in the box);
/// * a closed Krawczyk containment `K(X) subset int(X)` -- the current box is
///   handed to the existing certification (the containment is NOT monotone in
///   box width, so the box is not shrunk past the point where it certifies);
/// * a fixed point (the box stops shrinking) or the [`CONTRACTION_MAX_STEPS`]
///   cap -- the surviving box feeds the existing B&B.
pub fn contract_free_box3<P: CharacteristicPair>(
    pair: &P,
    axis: usize,
    fixed: f64,
    free: &[usize; 3],
    initial: &[Interval; 3],
) -> FaceContraction {
    let mut domain = *initial;
    let mut steps = 0usize;
    let mut tightened = false;
    for _ in 0..CONTRACTION_MAX_STEPS {
        let full = full_box4(axis, fixed, free, &domain);
        let jacobian = pair.jacobian(&full);
        let minor = free_minor3(&jacobian, free);
        let center = pair.residual_interval(&degenerate_box4(axis, fixed, free, &domain));
        let Some(image) = krawczyk3(&center, &minor, &domain) else {
            break;
        };
        let mut next = [degenerate(0.0); 3];
        let mut empty = false;
        for slot in 0..3 {
            let lo = image[slot][0].max(domain[slot][0]);
            let hi = image[slot][1].min(domain[slot][1]);
            if lo > hi {
                empty = true;
                break;
            }
            next[slot] = [lo, hi];
        }
        steps += 1;
        if empty {
            return FaceContraction {
                domain,
                steps,
                excluded: true,
                tightened,
                certified: false,
            };
        }
        if krawczyk_certifies(&image, &domain) {
            return FaceContraction {
                domain,
                steps,
                excluded: false,
                tightened,
                certified: true,
            };
        }
        if next == domain {
            break;
        }
        tightened = true;
        domain = next;
    }
    FaceContraction {
        domain,
        steps,
        excluded: false,
        tightened,
        certified: false,
    }
}

/// LP-W3-CONTRACTION: the outcome of the iterated interval-Newton/Krawczyk
/// contraction of the leaf's `4`-box under one square system `S_a = (F, psi_a)`.
#[derive(Debug, Clone, PartialEq)]
pub struct SquareContraction {
    /// The contracted box: the original box intersected with every contraction
    /// step's Krawczyk enclosing region.
    pub domain: Box4,
    /// The contraction steps actually applied.
    pub steps: usize,
    /// Whether the box emptied: a certified exclusion (no root of `S_a` lies in
    /// the original box), sound by interval-Newton containment.
    pub excluded: bool,
    /// Whether at least one step strictly shrank the box.
    pub tightened: bool,
    /// Whether a step's Krawczyk containment closed (`K(X) subset int(X)`): the
    /// current box carries a certified root and is handed to the existing
    /// direction certification.
    pub certified: bool,
}

thread_local! {
    /// TOPO-GATE-1 / LP-DIAG-5: the per-leaf contraction wall accumulator. The
    /// guard in [`contract_square4`] adds each call's elapsed; the seed entry
    /// point drains it into `SeedCensus::contraction_us`. A timer only.
    static CONTRACTION_MICROS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// TOPO-GATE-1 / LP-DIAG-5: the per-leaf float-Newton face wall accumulator
    /// (all `solve_face_active` arms). Drained into `SeedCensus::newton_us`.
    static FACE_NEWTON_MICROS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// TOPO-GATE-1 / LP-DIAG-5: the per-leaf interval-Krawczyk face wall
    /// accumulator. Drained into `SeedCensus::krawczyk_us`.
    static FACE_INTERVAL_MICROS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// TOPO-E4-FLOATARM: the per-seed-cell E4 float-Newton proposal attempts
    /// (only counted when the adapter answered the E4 route). Drained into
    /// `SeedCensus::e4_newton_proposals`.
    static E4_NEWTON_PROPOSALS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// TOPO-E4-FLOATARM: the E4 proposals that converged in f64. Drained into
    /// `SeedCensus::e4_newton_converged`.
    static E4_NEWTON_CONVERGED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// TOPO-E4-FLOATARM: the largest tested E4 proposal basin radius (the
    /// PROBE-2 D5 method: the biggest `h` whose perturbed start still converges),
    /// held as the `f64` bit pattern. Drained into
    /// `SeedCensus::e4_proposal_basin`.
    static E4_PROPOSAL_BASIN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// TOPO-E4-ENTRY: the proposal-entry tag of the direction dovetail currently
    /// running. `interior_critical_seeds` (the whole-cell gate-bypass entry)
    /// leaves this at [`E4Entry::Bypass`]; `interior_critical_seeds_over_domain`
    /// (the R-leaf entry) sets [`E4Entry::RLeaf`] around its per-leaf calls, so
    /// the single shared proposal site attributes each E4 proposal to the entry
    /// that reached it.
    static E4_ENTRY: std::cell::Cell<E4Entry> = const { std::cell::Cell::new(E4Entry::Bypass) };
    /// TOPO-E4-ENTRY: the E4 proposal attempts made on the gate-bypass entry.
    static E4_NEWTON_PROPOSALS_BYPASS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// TOPO-E4-ENTRY: the E4 proposal attempts made on the R-leaf entry.
    static E4_NEWTON_PROPOSALS_RLEAF: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// TOPO-E4-ENTRY: the two entries into the shared per-direction proposal site.
/// The tag affects only which census bucket an E4 proposal lands in; the
/// proposal itself, its constants and the unchanged Krawczyk acceptance are
/// identical for both (choose-then-verify, spec §0.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum E4Entry {
    /// The whole-cell `interior_critical_seeds` dovetail (the gate-bypass
    /// class, 89/119).
    #[default]
    Bypass,
    /// The `interior_critical_seeds_over_domain` dovetail over the recursive
    /// gate's Residual leaves (105/147/108/144).
    RLeaf,
}

/// TOPO-E4-ENTRY: zeroes the E4 float-Newton proposal accumulators. Called at
/// the seed-cell entry beside the timer resets.
fn reset_e4_newton_census() {
    E4_NEWTON_PROPOSALS.with(|cell| cell.set(0));
    E4_NEWTON_CONVERGED.with(|cell| cell.set(0));
    E4_PROPOSAL_BASIN.with(|cell| cell.set(0));
    E4_ENTRY.with(|cell| cell.set(E4Entry::Bypass));
    E4_NEWTON_PROPOSALS_BYPASS.with(|cell| cell.set(0));
    E4_NEWTON_PROPOSALS_RLEAF.with(|cell| cell.set(0));
}

/// TOPO-E4-FLOATARM: drains the E4 float-Newton proposal accumulators as
/// `(proposals, converged, basin_bits)`.
fn drain_e4_newton_census() -> (usize, usize, u64) {
    (
        E4_NEWTON_PROPOSALS.with(|cell| cell.replace(0)),
        E4_NEWTON_CONVERGED.with(|cell| cell.replace(0)),
        E4_PROPOSAL_BASIN.with(|cell| cell.replace(0)),
    )
}

/// TOPO-E4-ENTRY: drains the two entry-attributed E4 proposal counters as
/// `(gate_bypass, r_leaf)`. The top-level total stays in
/// [`drain_e4_newton_census`].
fn drain_e4_entry_census() -> (usize, usize) {
    (
        E4_NEWTON_PROPOSALS_BYPASS.with(|cell| cell.replace(0)),
        E4_NEWTON_PROPOSALS_RLEAF.with(|cell| cell.replace(0)),
    )
}

/// TOPO-E4-ENTRY: test hook. Runs `body` with the shared proposal site tagged
/// as `entry`, restoring the enclosing tag on exit. Production reaches the same
/// tagging through [`interior_critical_seeds_inner`].
#[doc(hidden)]
pub fn with_e4_entry<R>(entry: E4Entry, body: impl FnOnce() -> R) -> R {
    let previous = E4_ENTRY.with(|cell| cell.replace(entry));
    let result = body();
    E4_ENTRY.with(|cell| cell.set(previous));
    result
}

/// TOPO-E4-ENTRY: test hook. The entry-attributed E4 proposal counts accumulated
/// since the last [`reset_e4_newton_census`], as `(gate_bypass, r_leaf)`.
#[doc(hidden)]
pub fn e4_entry_proposals() -> (usize, usize) {
    (
        E4_NEWTON_PROPOSALS_BYPASS.with(std::cell::Cell::get),
        E4_NEWTON_PROPOSALS_RLEAF.with(std::cell::Cell::get),
    )
}

/// TOPO-E4-ENTRY: test hook. Zeroes the E4 proposal accumulators (timers and
/// entry attribution) between fixtures.
#[doc(hidden)]
pub fn reset_e4_entry_census() {
    reset_e4_newton_census();
}

/// TOPO-GATE-1 / LP-DIAG-5: the RAII contraction wall guard (adds on every
/// return path, including the early certified/excluded returns).
struct ContractionWall(std::time::Instant);

impl Drop for ContractionWall {
    fn drop(&mut self) {
        let elapsed = self.0.elapsed().as_micros() as u64;
        CONTRACTION_MICROS.with(|cell| cell.set(cell.get().saturating_add(elapsed)));
    }
}

/// LP-W3-CONTRACTION: iterates the landed `4 x 4` interval-Newton/Krawczyk
/// operator on the leaf's free box under the square system `S_a = (F, psi_a)`.
/// The `4 x 4` mirror of [`contract_free_box3`]: every root of `S_a` in the
/// original box stays in every contracted box, an empty intersection is a
/// certified no-critical-point exclusion for the direction, and a fixed point or
/// the [`CONTRACTION_MAX_STEPS`] cap hands the surviving box to the existing
/// direction certification.
pub fn contract_square4<P: CharacteristicPair>(
    pair: &P,
    direction: [f64; 4],
    cell: &Box4,
    config: CharacteristicConfig,
) -> SquareContraction {
    let _wall = ContractionWall(std::time::Instant::now());
    let mut domain = *cell;
    let mut steps = 0usize;
    let mut tightened = false;
    for _ in 0..CONTRACTION_MAX_STEPS {
        let midpoint = box_midpoint(&domain);
        let center_f = pair.residual_interval(&point_box(&midpoint));
        let center_psi = psi_interval(
            pair,
            direction,
            &point_box(&midpoint),
            SeedRoute::Minors,
            config,
        );
        let center = [center_f[0], center_f[1], center_f[2], center_psi];
        let jacobian = square_jacobian(pair, direction, &domain, SeedRoute::Minors, config);
        let Some(image) = krawczyk4(&center, &jacobian, &domain) else {
            break;
        };
        let mut next = [degenerate(0.0); 4];
        let mut empty = false;
        for axis in 0..4 {
            let lo = image[axis][0].max(domain[axis][0]);
            let hi = image[axis][1].min(domain[axis][1]);
            if lo > hi {
                empty = true;
                break;
            }
            next[axis] = [lo, hi];
        }
        steps += 1;
        if empty {
            return SquareContraction {
                domain,
                steps,
                excluded: true,
                tightened,
                certified: false,
            };
        }
        if krawczyk_certifies(&image, &domain) {
            return SquareContraction {
                domain,
                steps,
                excluded: false,
                tightened,
                certified: true,
            };
        }
        if next == domain {
            break;
        }
        tightened = true;
        domain = next;
    }
    SquareContraction {
        domain,
        steps,
        excluded: false,
        tightened,
        certified: false,
    }
}

/// Solves one codimension-1 face by a bounded certified branch-and-bound over
/// the three free coordinates. Exposed so the LP-ADM-2N2R2 suite can assert the
/// tightened transversality decision on one face in isolation.
///
/// LP-SEED-LEAF-ACCOUNTING judgement 3 finding (`setup_not_separable`): this
/// face solve is MONOLITHIC over the box, so there is no pair-invariant setup
/// to hoist across leaves. Its only per-pair inputs are the pair adapter, the
/// fixed axis/side and the free box, and every certificate quantity -- the
/// interval residual, the free `3 x 3` minor, the midpoint inverse, the
/// Krawczyk image -- is evaluated directly from the pair over the current
/// sub-box. There is no cleared-denominator/polynomial form, no preconditioner
/// basis and no resultant construction to compute once per pair; the per-leaf
/// solves solve different leaf-local problems (mostly interior to the leaf) and
/// sharing a pair-level verdict restricted to a leaf would be unsound. Nothing
/// is hoisted; leaf-scale exclusion (above) is the only saving, exactly as the
/// stop condition prescribes.
///
/// TOPO-GATE-0-FACE-COMPLETE: this is the single-root legacy view of the
/// complete solve ([`solve_face_interval_roots`]); it returns the FIRST terminal
/// event in the pre-packet visitation order, so its verdict is bit-identical to
/// the landed solve.
pub fn solve_face_interval<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    axis: usize,
    fixed: f64,
    config: CharacteristicConfig,
) -> (FaceSolve, FaceSolveCensus) {
    let (_roots, first_event, census) = solve_face_interval_roots(pair, cell, axis, fixed, config);
    (first_event, census)
}

/// TOPO-GATE-0-FACE-COMPLETE: the complete-list face branch-and-bound.
///
/// Returns every certified root of the face system in the free box, the legacy
/// first-terminal event (for [`solve_face_interval`] / [`solve_face_counted`])
/// and the census. A certified root box is RETIRED exactly like a
/// certified-empty box: the containing node is not split further and the search
/// continues over its disjoint siblings, so a face crossed several times yields
/// several roots. The certified enclosures are therefore disjoint by
/// construction and each is individually Krawczyk-certified. A tangential
/// arrival retires its node and is recorded (never a loop abort).
fn solve_face_interval_roots<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    axis: usize,
    fixed: f64,
    config: CharacteristicConfig,
) -> (Vec<FaceRoot>, FaceSolve, FaceSolveCensus) {
    let free = free_axes3(axis);
    let initial = free.map(|a| {
        [
            cell[a][0] - config.face_margin,
            cell[a][1] + config.face_margin,
        ]
    });
    let clock = std::time::Instant::now();
    let mut census = FaceSolveCensus::default();
    // LP-W3-CONTRACTION: the iterated interval-Newton/Krawczyk contraction of the
    // face's free box runs BEFORE the branch-and-bound spends a node. An empty
    // contraction is a certified exclusion (no root on the face, counted as
    // pruned-certified); a contracted box on which the containment closed is
    // handed to the existing B&B.
    let contraction = contract_free_box3(pair, axis, fixed, &free, &initial);
    census.contraction_steps = contraction.steps;
    if contraction.excluded {
        census.contraction_excluded = 1;
        census.nodes_pruned_certified = 1;
        census.interval_us = clock.elapsed().as_micros() as u64;
        return (Vec::new(), FaceSolve::None, census);
    }
    if contraction.tightened {
        census.contraction_tightened = 1;
    }
    // The Krawczyk containment is NOT monotone in box width (the radius ladder
    // stays dead), so an uncertified shrunken box is not handed to the B&B: the
    // pre-packet box is retained. Only a box on which the containment actually
    // closed (the root is isolated) is fed to the existing certification.
    let start = if contraction.certified {
        contraction.domain
    } else {
        initial
    };
    let mut queue: Vec<([Interval; 3], u32)> = Vec::new();
    queue.push((start, 0));
    let mut visited = 0usize;
    let mut roots: Vec<FaceRoot> = Vec::new();
    let mut first_event = FaceSolve::None;

    'branch_and_bound: while visited < config.max_nodes {
        let Some((free_box, depth)) = queue.pop() else {
            break;
        };
        visited += 1;
        let full = full_box4(axis, fixed, &free, &free_box);
        let residual = pair.residual_interval(&full);
        if residual
            .iter()
            .any(|component| !iv_contains_zero(*component))
        {
            // LP-S1-MEASUREMENT-SHIM: a certified-empty prune, counted.
            census.nodes_pruned_certified += 1;
            continue;
        }

        let jacobian = pair.jacobian(&full);
        let minor = free_minor3(&jacobian, &free);
        let center = pair.residual_interval(&degenerate_box4(axis, fixed, &free, &free_box));
        if let Some(image) = krawczyk3(&center, &minor, &free_box) {
            if krawczyk_certifies(&image, &free_box) {
                let point = certified_point4(axis, fixed, &free, &image);
                if point_in_domain(&point, cell) {
                    let domain = certified_domain4(axis, fixed, &free, &image);
                    if matches!(first_event, FaceSolve::None) {
                        first_event = FaceSolve::Root { point, domain };
                    }
                    // TOPO-GATE-0-FACE-COMPLETE: retire the certified root box
                    // (a leaf of the certified partition) and keep exploring
                    // its disjoint siblings for further roots. The second belt
                    // is the enclosure-intersection deduplication below.
                    if !roots
                        .iter()
                        .any(|existing| enclosures_intersect(&existing.domain, &domain))
                    {
                        roots.push(FaceRoot { point, domain });
                    }
                    continue 'branch_and_bound;
                }
            }
        }

        let width = free_box
            .iter()
            .map(|interval| interval[1] - interval[0])
            .fold(0.0_f64, f64::max);
        if width <= config.tangency_width
            && face_tangency_evidence(pair, &full, axis, config.tangency_test_depth)
        {
            // TOPO-GATE-0-FACE-COMPLETE: record the tangential arrival and
            // retire its node; the remaining faces (and this face's siblings)
            // are still attempted.
            if matches!(first_event, FaceSolve::None) {
                first_event = FaceSolve::Nontransverse;
            }
            continue 'branch_and_bound;
        }
        if depth >= config.max_depth || width <= config.min_width {
            // LP-S1-MEASUREMENT-SHIM: the resolution-floor drop, neither a
            // root nor a certified-empty; the A3(iii) soundness hole counted.
            census.nodes_dropped_at_floor += 1;
            continue;
        }
        // Pushed high-then-low so the LIFO pop visits the low child first
        // (canonical order).
        let (low, high) = split_free_box3(&free_box);
        queue.push((high, depth + 1));
        queue.push((low, depth + 1));
    }

    census.interval_nodes = visited;
    census.interval_capped = usize::from(visited >= config.max_nodes && !queue.is_empty());
    census.interval_us = clock.elapsed().as_micros() as u64;
    (roots, first_event, census)
}

/// LP-L2-FLOAT-PROPOSERS: the `3 x 3` plain-f64 Newton polish of the face
/// system at a fixed coordinate. It mirrors the landed `polish` (`4 x 4`,
/// interior): f64 residual from the pair's point evaluator, the f64 free
/// `3 x 3` minor of the point Jacobian, the generic float inverse, at most 64
/// iterations. The result is a PROPOSAL only, paired with the magnitude of the
/// final Newton correction (the LP-W4-RADIUS-SELECT radius input).
fn face_polish<P: CharacteristicPair>(
    pair: &P,
    axis: usize,
    fixed: f64,
    free: &[usize; 3],
    start: [f64; 3],
) -> Option<([f64; 3], f64)> {
    let mut point = start;
    for _ in 0..64 {
        let full = point4_free(axis, fixed, free, &point);
        let value = pair.residual(full);
        let jacobian = point_jacobian(pair, full);
        let minor = free_minor3_point(&jacobian, free);
        let inverse = inverse3(&minor)?;
        let mut delta = [0.0_f64; 3];
        for row in 0..3 {
            for col in 0..3 {
                delta[row] += inverse[row][col] * value[col];
            }
        }
        let mut scale = 0.0_f64;
        for coordinate in point {
            scale = scale.max(coordinate.abs());
        }
        for slot in 0..3 {
            point[slot] -= delta[slot];
        }
        let correction = delta.iter().fold(0.0_f64, |acc, step| acc.max(step.abs()));
        if delta
            .iter()
            .all(|step| step.abs() <= 1.0e-14 * (1.0 + scale))
        {
            return Some((point, correction));
        }
    }
    None
}

/// LP-L2-FLOAT-PROPOSERS: the canonical float-Newton start seeds of a face free
/// box: the free-box midpoint first, then the eight free-box corners (the
/// analogue of the interior sample grid).
fn face_seed_starts(free_box: &[Interval; 3]) -> Vec<[f64; 3]> {
    let midpoint = [
        iv_mid(free_box[0]),
        iv_mid(free_box[1]),
        iv_mid(free_box[2]),
    ];
    let mut starts = vec![midpoint];
    for corner in 0..8usize {
        let mut point = [0.0_f64; 3];
        for (slot, interval) in free_box.iter().enumerate() {
            point[slot] = if (corner >> slot) & 1 == 0 {
                interval[0]
            } else {
                interval[1]
            };
        }
        starts.push(point);
    }
    starts
}

/// Whether the free `3 x 3` minor of the incident face excludes zero over the
/// seed's certified box (the §5.1.3(2) regularity admission).
fn incident_face_regular<P: CharacteristicPair>(
    pair: &P,
    axis: usize,
    fixed: f64,
    domain: &Box4,
) -> bool {
    let free = free_axes3(axis);
    let mut free_box = [degenerate(0.0); 3];
    for (slot, a) in free.iter().enumerate() {
        free_box[slot] = domain[*a];
    }
    let full = full_box4(axis, fixed, &free, &free_box);
    let jacobian = pair.jacobian(&full);
    let minor = free_minor3(&jacobian, &free);
    !iv_contains_zero(det3(&minor))
}

// ---------------------------------------------------------------------------
// The tightened transversality test (LP-ADM-2N2R2).
// ---------------------------------------------------------------------------

/// The direct interval evaluation of the face's free `3 x 3` minor determinant
/// over `full` (the raw interval route the landed test used).
pub fn face_minor_direct<P: CharacteristicPair>(pair: &P, full: &Box4, axis: usize) -> Interval {
    let jacobian = pair.jacobian(full);
    let free = free_axes3(axis);
    det3(&free_minor3(&jacobian, &free))
}

/// The centered (mean-value) evaluation of the face's free `3 x 3` minor
/// determinant over `full`: `det(c) + D det(X) (x - c)` with the exact midpoint
/// `c` and the 2N1 cofactor-tangent derivative hull `D det(X)`. This is the
/// tightened test: it removes the interval dependency that inflates the direct
/// hull on wide real-rational boxes.
pub fn face_minor_centered<P: CharacteristicPair>(pair: &P, full: &Box4, axis: usize) -> Interval {
    let jacobian = pair.jacobian(full);
    let hessian = pair.hessian(full);
    let center = box_midpoint(full);
    let center_jacobian = point_jacobian(pair, center);
    let center_tau = tau_star_point(&center_jacobian);
    let dtau = dtau_star_interval(&jacobian, &hessian);
    let mut enclosure = degenerate(center_tau[axis]);
    for variable in 0..4 {
        let offset = iv_sub(full[variable], degenerate(center[variable]));
        enclosure = iv_add(enclosure, iv_mul(dtau[axis][variable], offset));
    }
    enclosure
}

/// Whether the tightened evidence for a possible singular free minor survives
/// on `full` after at most `depth` dyadic subdivisions. `false` means some node
/// of the subdivision tree has a centered form excluding zero (the face is
/// regular there); `true` means every tested node still admits a zero.
pub fn face_tangency_evidence<P: CharacteristicPair>(
    pair: &P,
    full: &Box4,
    axis: usize,
    depth: u32,
) -> bool {
    if !iv_contains_zero(face_minor_centered(pair, full, axis)) {
        return false;
    }
    if depth == 0 {
        return true;
    }
    let (low, high) = split_box4(full);
    face_tangency_evidence(pair, &low, axis, depth - 1)
        || face_tangency_evidence(pair, &high, axis, depth - 1)
}

// ---------------------------------------------------------------------------
// The interior critical solve.
// ---------------------------------------------------------------------------

/// The direction-invariant canonical start grid of one cell: every sample
/// point together with the `max` absolute component of its point residual,
/// which is the direction-independent part of the candidate score. Hoisting
/// this out of the per-direction loop is the W1 mechanical-eval reduction: the
/// grid and its residual term are computed once per cell.
fn start_grid<P: CharacteristicPair>(pair: &P, cell: &Box4, samples: usize) -> Vec<(Point4, f64)> {
    let n = samples.max(2);
    let mut grid: Vec<(Point4, f64)> = Vec::with_capacity((n + 1).saturating_pow(4));
    for iu in 0..=n {
        for iv in 0..=n {
            for is in 0..=n {
                for it in 0..=n {
                    let point = [
                        cell[0][0] + (cell[0][1] - cell[0][0]) * iu as f64 / n as f64,
                        cell[1][0] + (cell[1][1] - cell[1][0]) * iv as f64 / n as f64,
                        cell[2][0] + (cell[2][1] - cell[2][0]) * is as f64 / n as f64,
                        cell[3][0] + (cell[3][1] - cell[3][0]) * it as f64 / n as f64,
                    ];
                    let residual = pair.residual(point);
                    let mut residual_max = 0.0_f64;
                    for value in residual {
                        residual_max = residual_max.max(value.abs());
                    }
                    grid.push((point, residual_max));
                }
            }
        }
    }
    grid
}

/// LP-W4-RADIUS-SELECT: the result of one dovetail direction's solve: the seed
/// (if any), the two route box counts actually computed, and the derived-radius
/// selection counters.
struct DirectionSolve {
    seed: Option<CriticalSeed>,
    used_expanded: usize,
    used_minors: usize,
    radius_selected_hits: usize,
    radius_ladder_spins: usize,
}

/// Runs one dovetail direction over the precomputed start grid: scores each
/// grid point by `max(|psi_a|, |F|_inf)`, polishes the best `budget` starts by
/// `4 x 4` point Newton, and accepts a Krawczyk containment from either `psi_a`
/// route. Returns the seed (if any) and both route box counts.
///
/// The Minors route is checked FIRST and the Expanded route is computed only
/// when Minors produced nothing, so `used_expanded` / `used_minors` count the
/// routes actually computed.
///
/// LP-W4-RADIUS-SELECT: the radius derived from the Newton correction is tested
/// FIRST (Minors then Expanded). A miss falls through to the landed
/// `[1.0e-6, 1.0e-4, 1.0e-2]` ladder in its existing order, unchanged.
///
/// `select` is the packet's only switch: production passes `true`; the
/// `#[cfg(test)]` reference below passes `false` so the required suite can
/// compare the certified set with and without selection.
fn solve_direction_inner<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    direction: [f64; 4],
    budget: usize,
    config: CharacteristicConfig,
    grid: &[(Point4, f64)],
    select: bool,
) -> DirectionSolve {
    SEED_PROBE_SDI_CALLS.fetch_add(1, Ordering::Relaxed);
    let mut candidates: Vec<(f64, Point4)> = Vec::with_capacity(grid.len());
    for (point, residual_max) in grid {
        let chi = psi_point(pair, direction, *point);
        candidates.push((chi.abs().max(*residual_max), *point));
    }
    candidates.sort_by(|left, right| left.0.total_cmp(&right.0));

    let mut used_expanded = 0usize;
    let mut used_minors = 0usize;
    let mut radius_selected_hits = 0usize;
    let mut radius_ladder_spins = 0usize;
    let mut seed: Option<CriticalSeed> = None;
    'search: for (_, start) in candidates.into_iter().take(budget) {
        // TOPO-E4-FLOATARM: the landed evaluator polish proposes first; if it
        // fails, the cleared-net E4 Newton proposes instead (spec §8 item 7).
        // The proposal route never certifies; the unchanged Krawczyk below does.
        let (proposal, route) = match polish(pair, direction, start) {
            Some(found) => (Some(found), SeedProbeRoute::Square),
            None => match e4_propose(pair, start) {
                Some((root, correction, _basin)) => {
                    (Some((root, correction)), SeedProbeRoute::Contact)
                }
                None => (None, SeedProbeRoute::Square),
            },
        };
        let Some((root, correction)) = proposal else {
            continue;
        };
        // LP-SEED-DIAG-3: record the accepted float proposal BEFORE the
        // leaf-box containment gate, so the VETO itself is measured (the
        // record carries `inside`/`outside_rel`). Armed only under LOOK_TRACE
        // or the explicit test hook; the `continue` below is byte-identical
        // with or without the flag, so this records the veto and never
        // changes it.
        SEED_PROBE_SITE_REACHED.fetch_add(1, Ordering::Relaxed);
        if seed_probe_diag_on() {
            SEED_PROBE_PUSH_OK.fetch_add(1, Ordering::Relaxed);
            push_seed_probe(build_seed_probe_record(
                pair, direction, &root, route, cell, config,
            ));
        } else {
            SEED_PROBE_FLAG_OFF.fetch_add(1, Ordering::Relaxed);
        }
        if !point_in_domain(&root, cell) {
            continue;
        }
        let mut from_derived = false;
        let mut certified: Option<CriticalSeed> = None;
        if select {
            if let Some(domain) = box_around(&root, derived_radius(correction), cell) {
                used_minors += 1;
                certified = certify_square4(pair, direction, &domain, SeedRoute::Minors, config)
                    .map(|cert| critical_seed_from_certificate(cert, direction, SeedRoute::Minors));
                if certified.is_none() {
                    used_expanded += 1;
                    certified =
                        certify_square4(pair, direction, &domain, SeedRoute::Expanded, config).map(
                            |cert| {
                                critical_seed_from_certificate(cert, direction, SeedRoute::Expanded)
                            },
                        );
                }
                if certified.is_some() {
                    from_derived = true;
                } else {
                    radius_ladder_spins += 1;
                }
            }
        }
        if certified.is_none() {
            for radius in [1.0e-6_f64, 1.0e-4, 1.0e-2] {
                let Some(domain) = box_around(&root, radius, cell) else {
                    continue;
                };
                used_minors += 1;
                certified = certify_square4(pair, direction, &domain, SeedRoute::Minors, config)
                    .map(|cert| critical_seed_from_certificate(cert, direction, SeedRoute::Minors));
                if certified.is_none() {
                    used_expanded += 1;
                    certified =
                        certify_square4(pair, direction, &domain, SeedRoute::Expanded, config).map(
                            |cert| {
                                critical_seed_from_certificate(cert, direction, SeedRoute::Expanded)
                            },
                        );
                }
                if certified.is_some() {
                    break;
                }
            }
        }
        if let Some(found) = certified {
            if from_derived {
                radius_selected_hits += 1;
            }
            seed = Some(found);
            break 'search;
        }
    }
    DirectionSolve {
        seed,
        used_expanded,
        used_minors,
        radius_selected_hits,
        radius_ladder_spins,
    }
}

/// The `4 x 4` point-Newton polish of `S_a` (a proposal only; the Krawczyk
/// containment is the certificate), paired with the magnitude of the final
/// Newton correction (the LP-W4-RADIUS-SELECT radius input).
fn polish<P: CharacteristicPair>(
    pair: &P,
    direction: [f64; 4],
    start: Point4,
) -> Option<(Point4, f64)> {
    let mut point = start;
    for _ in 0..64 {
        let value = square_point(pair, direction, point);
        let jacobian = square_point_jacobian(pair, direction, point);
        let inverse = inverse4(&jacobian)?;
        let mut delta = [0.0_f64; 4];
        for row in 0..4 {
            for col in 0..4 {
                delta[row] += inverse[row][col] * value[col];
            }
        }
        let mut scale = 0.0_f64;
        for value in point {
            scale = scale.max(value.abs());
        }
        for axis in 0..4 {
            point[axis] -= delta[axis];
        }
        let correction = delta.iter().fold(0.0_f64, |acc, step| acc.max(step.abs()));
        if delta
            .iter()
            .all(|step| step.abs() <= 1.0e-14 * (1.0 + scale))
        {
            return Some((point, correction));
        }
    }
    None
}

/// LP-TANGENT-ROUTE-2: [`polish`] with the best iterate tracked. Besides the
/// landed proposal (present only when the correction met the same hardcoded
/// tolerance), it returns the iterate of least `||Sⱼ||∞` seen -- including the
/// final iterate after the last correction -- with the last correction
/// magnitude, so the fold route can hand a stagnating proposer's best guess to
/// Krawczyk.
fn polish_tracked<P: CharacteristicPair>(
    pair: &P,
    direction: [f64; 4],
    start: Point4,
) -> (Option<(Point4, f64)>, Point4, f64, f64) {
    let mut point = start;
    let mut best_point = start;
    let mut best_norm = square_point(pair, direction, start)
        .iter()
        .fold(0.0_f64, |acc, value| acc.max(value.abs()));
    let mut correction = 0.0_f64;
    for _ in 0..64 {
        let value = square_point(pair, direction, point);
        let norm = value
            .iter()
            .fold(0.0_f64, |acc, component| acc.max(component.abs()));
        if norm < best_norm {
            best_norm = norm;
            best_point = point;
        }
        let jacobian = square_point_jacobian(pair, direction, point);
        let Some(inverse) = inverse4(&jacobian) else {
            break;
        };
        let mut delta = [0.0_f64; 4];
        for row in 0..4 {
            for col in 0..4 {
                delta[row] += inverse[row][col] * value[col];
            }
        }
        let mut scale = 0.0_f64;
        for value in point {
            scale = scale.max(value.abs());
        }
        for axis in 0..4 {
            point[axis] -= delta[axis];
        }
        correction = delta.iter().fold(0.0_f64, |acc, step| acc.max(step.abs()));
        if delta
            .iter()
            .all(|step| step.abs() <= 1.0e-14 * (1.0 + scale))
        {
            return (Some((point, correction)), best_point, best_norm, correction);
        }
    }
    let final_norm = square_point(pair, direction, point)
        .iter()
        .fold(0.0_f64, |acc, value| acc.max(value.abs()));
    if final_norm < best_norm {
        best_point = point;
        best_norm = final_norm;
    }
    (None, best_point, best_norm, correction)
}

/// LP-TANGENT-ROUTE-2 test entry: the Sⱼ polish proposal on `pair` (the raw,
/// quotient-form evaluator) and on the [`ClearedPair`] wrapper, from the SAME
/// start. Exposed so the required suite can demonstrate the quotient
/// stagnation and the cleared convergence on one start; production never calls
/// it.
#[doc(hidden)]
pub fn fold_propose_probe<P: CharacteristicPair>(
    pair: &P,
    direction: [f64; 4],
    start: Point4,
) -> (Option<(Point4, f64)>, Option<(Point4, f64)>) {
    let quotient = polish(pair, direction, start);
    let cleared = polish(&ClearedPair(pair), direction, start);
    (quotient, cleared)
}

/// TOPO-E4-FLOATARM: one float-Newton sequence on the 4-D system
/// `[G(x); d.(x - x0)]` whose Jacobian rows come from the E4 control-net
/// differences of the cleared map `G` (Lemma E4) -- never `patch_hessian`. By
/// E2(3) the cleared cofactor tangent `tau_G` is the rational one scaled by the
/// positive `(W1 W2)^3`, so the proposal direction and the zero it seeks are
/// unchanged. Returns the converged point and its final correction magnitude.
fn e4_newton_core<P: CharacteristicPair>(
    pair: &P,
    x0: Point4,
    d: [f64; 4],
    iters: usize,
    tol: f64,
) -> Option<(Point4, f64)> {
    let mut x = x0;
    for _ in 0..iters {
        let g = pair.e4_residual(x)?;
        let secant = d[0] * (x[0] - x0[0])
            + d[1] * (x[1] - x0[1])
            + d[2] * (x[2] - x0[2])
            + d[3] * (x[3] - x0[3]);
        let value = [g[0], g[1], g[2], secant];
        let gradient = pair.e4_gradient(x)?;
        let mut jacobian = [[0.0_f64; 4]; 4];
        for row in 0..3 {
            for col in 0..4 {
                jacobian[row][col] = gradient[row][col];
            }
        }
        jacobian[3] = d;
        let inverse = inverse4(&jacobian)?;
        let mut delta = [0.0_f64; 4];
        for row in 0..4 {
            for col in 0..4 {
                delta[row] += inverse[row][col] * value[col];
            }
        }
        let correction = delta.iter().fold(0.0_f64, |acc, step| acc.max(step.abs()));
        for axis in 0..4 {
            x[axis] -= delta[axis];
        }
        if x.iter().any(|value| !value.is_finite()) {
            return None;
        }
        let scale = x.iter().fold(0.0_f64, |acc, value| acc.max(value.abs()));
        if delta.iter().all(|step| step.abs() <= tol * (1.0 + scale)) {
            return Some((x, correction));
        }
    }
    None
}

/// TOPO-E4-FLOATARM test entry: one E4 cleared-net float-Newton proposal from
/// `start`, plus the largest tested basin radius that still converges. Exposed so
/// the required suite can drive the production proposal arm against a synthetic
/// adapter; production calls [`e4_propose`] through the same function.
#[doc(hidden)]
pub fn e4_propose_point<P: CharacteristicPair>(
    pair: &P,
    start: Point4,
) -> Option<(Point4, f64, f64)> {
    e4_propose(pair, start)
}

/// TOPO-E4-FLOATARM: the float proposal on the cleared map `G` with E4
/// derivatives, plus the largest tested basin radius that still converges (the
/// PROBE-2 D5 method). Counts one proposal whenever the E4 route answered, and
/// one convergence on success. The certificate stays the unchanged Krawczyk
/// path: this only PROPOSES (spec §0.2, choose-then-verify).
fn e4_propose<P: CharacteristicPair>(pair: &P, start: Point4) -> Option<(Point4, f64, f64)> {
    let j0 = pair.e4_gradient(start)?;
    E4_NEWTON_PROPOSALS.with(|cell| cell.set(cell.get().saturating_add(1)));
    // TOPO-E4-ENTRY: attribute the proposal to the entry that reached the shared
    // site (whichever of the two dovetail entries is running).
    match E4_ENTRY.with(std::cell::Cell::get) {
        E4Entry::Bypass => {
            E4_NEWTON_PROPOSALS_BYPASS.with(|cell| cell.set(cell.get().saturating_add(1)));
        }
        E4Entry::RLeaf => {
            E4_NEWTON_PROPOSALS_RLEAF.with(|cell| cell.set(cell.get().saturating_add(1)));
        }
    }
    let tau = tau_star_point(&j0);
    let mut norm = 0.0_f64;
    for value in tau {
        norm += value * value;
    }
    let norm = norm.sqrt();
    if !(norm > 0.0) || !norm.is_finite() {
        return None;
    }
    let d = [tau[0] / norm, tau[1] / norm, tau[2] / norm, tau[3] / norm];
    let (root, correction) = e4_newton_core(pair, start, d, 64, 1.0e-12)?;
    E4_NEWTON_CONVERGED.with(|cell| cell.set(cell.get().saturating_add(1)));
    let mut basin = 0.0_f64;
    for h in [1.0e-2_f64, 1.0e-3, 1.0e-4, 1.0e-5, 1.0e-6, 1.0e-7, 1.0e-8] {
        let mut perturbed = start;
        perturbed[0] += h;
        if e4_newton_core(pair, perturbed, d, 64, 1.0e-12).is_some() {
            basin = h;
            break;
        }
    }
    E4_PROPOSAL_BASIN.with(|cell| {
        let current = cell.get();
        if current == 0 || (basin > 0.0 && basin > f64::from_bits(current)) {
            cell.set(basin.to_bits());
        }
    });
    Some((root, correction, basin))
}

/// The certified `4 x 4` Krawczyk root certificate of `S_a` over `domain` under
/// `route`, or `None` when the route's enclosure does not close.
///
/// LP-TOPO-LOCAL-D (C4 + domain): the returned [`RootCertificate`] stores BOTH
/// the enclosure `R = K(X) ∩ X` (outward) and the certified domain `X`. The
/// landed [`CriticalSeed`] carried only `R`; Theorem 2.3 needs `X` to know
/// which child boxes the certificate is valid for (uniqueness inheritance) and
/// to dedup the same root across regions.
fn certify_square4<P: CharacteristicPair>(
    pair: &P,
    direction: [f64; 4],
    domain: &Box4,
    route: SeedRoute,
    config: CharacteristicConfig,
) -> Option<RootCertificate> {
    certify_square4_record(pair, direction, domain, route, config, true)
}

/// LP-SEED-DIAG-2: [`certify_square4`] with the certified-site failure
/// instrument switched on or off. The preview side channel calls it with
/// `record = false`, so the preview refusals never pollute the ledger.
fn certify_square4_record<P: CharacteristicPair>(
    pair: &P,
    direction: [f64; 4],
    domain: &Box4,
    route: SeedRoute,
    config: CharacteristicConfig,
    record: bool,
) -> Option<RootCertificate> {
    let midpoint = box_midpoint(domain);
    let center_f = pair.residual_interval(&point_box(&midpoint));
    let center_psi = psi_interval(pair, direction, &point_box(&midpoint), route, config);
    let center = [center_f[0], center_f[1], center_f[2], center_psi];
    let jacobian = square_jacobian(pair, direction, domain, route, config);
    let Some(image) = krawczyk4(&center, &jacobian, domain) else {
        if record && seed_probe_diag_on() {
            record_seed_cert_fail(
                SeedCertFailMode::MidpointDivergence,
                f64::INFINITY,
                box_width4(domain),
            );
        }
        return None;
    };
    if !krawczyk_certifies(&image, domain) {
        if record && seed_probe_diag_on() {
            record_seed_cert_fail(
                SeedCertFailMode::Containment,
                contraction_factor4(&image, domain),
                box_width4(domain),
            );
        }
        return None;
    }
    let mut root = [0.0_f64; 4];
    for axis in 0..4 {
        root[axis] = 0.5 * image[axis][0] + 0.5 * image[axis][1];
    }
    // C4: R = K(X) ∩ X, outward. With `krawczyk_certifies` the intersection is
    // the image itself, but the explicit clip keeps the stored enclosure sound
    // even if the containment test is ever relaxed.
    let enclosure = intersect_box(&image, domain).unwrap_or(image);
    Some(RootCertificate {
        root,
        enclosure,
        domain: *domain,
    })
}

/// LP-TOPO-LOCAL-D: maps a certified [`RootCertificate`] back to the landed
/// [`CriticalSeed`] shape (`domain` is the enclosure `R`, unchanged).
fn critical_seed_from_certificate(
    certificate: RootCertificate,
    direction: [f64; 4],
    route: SeedRoute,
) -> CriticalSeed {
    CriticalSeed {
        point: certificate.root,
        domain: certificate.enclosure,
        direction,
        route,
    }
}

/// LP-H7-RENDER-1 (Part B): certifies one root of the direction-pinned system
/// `Phi_d = (F, d^T (x - x_hat))` over `domain` with the landed Krawczyk engine
/// and the `psi_a` gauge row SWAPPED for the constant row `d^T` anchored at
/// `x_hat`. The interval Jacobian is `pair.jacobian(domain)` plus the constant
/// row `d`; the center is `[F(mid); d^T (mid - x_hat)]`.
///
/// Soundness for free: the strict inclusion `K(X) subset int(X)` certifies a
/// unique `p in B` with `F(p) = 0`, and -- by the regularity corollary of the
/// Krawczyk theorem (Neumaier, *Interval Methods for Systems of Equations*,
/// 1990; Rump 1983; exercised in `docs/ADMISSION_WITNESS_REDUCTION_THEORY.md`,
/// Corollary 3.1) -- every matrix in the interval Jacobian `S'(X)` is
/// nonsingular, so the pinned Jacobian `[DF(p); d^T]` is regular and
/// `rank DF(p) = 3` (a rank-`<= 2` `DF(p)` would force the `4 x 4` singular),
/// i.e. `d^T tau(p) != 0` and `tau(p) != 0`. `d` is a frozen CONSTANT defining
/// the system -- it is never itself certified. A spurious E4 convergence is
/// absorbed: no root in `B` => Krawczyk refuses, never a false seed.
///
/// LP-H7-RENDER-1 (Part B): exposed (`#[doc(hidden)]`) so the required suite can
/// drive the certification directly; production reaches it through the
/// trace-exit route.
#[doc(hidden)]
pub fn certify_direction_root<P: CharacteristicPair>(
    pair: &P,
    d: [f64; 4],
    x_hat: Point4,
    domain: &Box4,
) -> Option<RootCertificate> {
    let midpoint = box_midpoint(domain);
    let center_f = pair.residual_interval(&point_box(&midpoint));
    let secant = d[0] * (midpoint[0] - x_hat[0])
        + d[1] * (midpoint[1] - x_hat[1])
        + d[2] * (midpoint[2] - x_hat[2])
        + d[3] * (midpoint[3] - x_hat[3]);
    let center = [center_f[0], center_f[1], center_f[2], degenerate(secant)];
    let jacobian3 = pair.jacobian(domain);
    let mut jacobian = [[degenerate(0.0); 4]; 4];
    for row in 0..3 {
        for col in 0..4 {
            jacobian[row][col] = jacobian3[row][col];
        }
    }
    for col in 0..4 {
        jacobian[3][col] = degenerate(d[col]);
    }
    let image = krawczyk4(&center, &jacobian, domain)?;
    if !krawczyk_certifies(&image, domain) {
        return None;
    }
    let mut root = [0.0_f64; 4];
    for axis in 0..4 {
        root[axis] = 0.5 * image[axis][0] + 0.5 * image[axis][1];
    }
    let enclosure = intersect_box(&image, domain).unwrap_or(image);
    Some(RootCertificate {
        root,
        enclosure,
        domain: *domain,
    })
}

/// LP-CERT-FIXTURE-1: the six certification artifacts one
/// `certified_root_cofactor_zero` event turns on, as raw data. Test-only
/// instrumentation: no production decision reads it.
#[cfg(test)]
#[doc(hidden)]
#[derive(Debug, Clone)]
pub struct CertFixtureArtifacts {
    /// The certification box `X`.
    pub domain: Box4,
    /// The certified root (the midpoint of the Krawczyk image).
    pub root: Point4,
    /// The certified enclosure `K(X) intersect X` (`K(X)` when the intersection
    /// is empty, which cannot happen under strict containment).
    pub enclosure: Box4,
    /// Whether `K(X) subset int(X)` held.
    pub certified: bool,
    /// The `4 x 4` interval Jacobian `S'(X) = [DF(X); d^T]`.
    pub interval_jacobian: [[Interval; 4]; 4],
    /// The componentwise midpoints of `S'(X)` (the preconditioner input).
    pub midpoint_jacobian: [[f64; 4]; 4],
    /// The preconditioner `C` (the float inverse of the midpoint Jacobian), or
    /// the zero matrix when the midpoint Jacobian is singular.
    pub preconditioner: [[f64; 4]; 4],
    /// `det(C^-1)` = the determinant of the midpoint Jacobian, the condition
    /// surrogate (near zero => the midpoint solve is ill-conditioned).
    pub midpoint_det: f64,
    /// The Krawczyk image `K(X)`.
    pub image: [Interval; 4],
    /// The per-axis containment margin `min(K_lo - X_lo, X_hi - K_hi)`; all
    /// positive under strict containment.
    pub margins: [f64; 4],
}

/// LP-CERT-FIXTURE-1: recomputes the `certify_direction_root` artifacts from
/// the same private assembly and helpers, so the fixture can print the
/// certification box, `S'(X)`, `C`, the midpoint determinant, `K(X)` and its
/// margins. Test-only instrumentation; it makes no decision.
#[cfg(test)]
#[doc(hidden)]
pub fn cert_fixture_artifacts<P: CharacteristicPair>(
    pair: &P,
    d: [f64; 4],
    x_hat: Point4,
    domain: &Box4,
) -> CertFixtureArtifacts {
    let midpoint = box_midpoint(domain);
    let center_f = pair.residual_interval(&point_box(&midpoint));
    let secant = d[0] * (midpoint[0] - x_hat[0])
        + d[1] * (midpoint[1] - x_hat[1])
        + d[2] * (midpoint[2] - x_hat[2])
        + d[3] * (midpoint[3] - x_hat[3]);
    let center = [center_f[0], center_f[1], center_f[2], degenerate(secant)];
    let jacobian3 = pair.jacobian(domain);
    let mut jacobian = [[degenerate(0.0); 4]; 4];
    for row in 0..3 {
        for col in 0..4 {
            jacobian[row][col] = jacobian3[row][col];
        }
    }
    for col in 0..4 {
        jacobian[3][col] = degenerate(d[col]);
    }
    let midpoint_jacobian = midpoint_matrix4(&jacobian);
    let preconditioner = inverse4(&midpoint_jacobian).unwrap_or([[0.0_f64; 4]; 4]);
    let midpoint_det = det4_fixture(&midpoint_jacobian);
    let image = krawczyk4(&center, &jacobian, domain).unwrap_or([degenerate(f64::NAN); 4]);
    let certified = krawczyk_certifies(&image, domain);
    let mut root = [0.0_f64; 4];
    for axis in 0..4 {
        root[axis] = 0.5 * image[axis][0] + 0.5 * image[axis][1];
    }
    let enclosure = intersect_box(&image, domain).unwrap_or(image);
    let margins = std::array::from_fn(|axis| {
        (image[axis][0] - domain[axis][0]).min(domain[axis][1] - image[axis][1])
    });
    CertFixtureArtifacts {
        domain: *domain,
        root,
        enclosure,
        certified,
        interval_jacobian: jacobian,
        midpoint_jacobian,
        preconditioner,
        midpoint_det,
        image,
        margins,
    }
}

/// LP-CERT-FIXTURE-1: the float `4 x 4` determinant by cofactor expansion along
/// the first row (test-only condition surrogate).
#[cfg(test)]
fn det4_fixture(m: &[[f64; 4]; 4]) -> f64 {
    fn det3_fixture(m: &[[f64; 3]; 3]) -> f64 {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    }
    let mut total = 0.0_f64;
    for col in 0..4 {
        let mut minor = [[0.0_f64; 3]; 3];
        for row in 1..4 {
            let mut c = 0usize;
            for source in 0..4 {
                if source == col {
                    continue;
                }
                minor[row - 1][c] = m[row][source];
                c += 1;
            }
        }
        let sign = if col % 2 == 0 { 1.0 } else { -1.0 };
        total += sign * m[0][col] * det3_fixture(&minor);
    }
    total
}

/// The `S_a` point value `[F(x), psi_a(x)]`.
fn square_point<P: CharacteristicPair>(pair: &P, direction: [f64; 4], point: Point4) -> [f64; 4] {
    let residual = pair.residual(point);
    [
        residual[0],
        residual[1],
        residual[2],
        psi_point(pair, direction, point),
    ]
}

/// The `4 x 4` point Jacobian of `S_a`.
fn square_point_jacobian<P: CharacteristicPair>(
    pair: &P,
    direction: [f64; 4],
    point: Point4,
) -> [[f64; 4]; 4] {
    let point_jacobian = point_jacobian(pair, point);
    let gradient = psi_gradient(pair, direction, &point_box(&point), SeedRoute::Minors, 0);
    let mut jacobian = [[0.0_f64; 4]; 4];
    for row in 0..3 {
        for col in 0..4 {
            jacobian[row][col] = point_jacobian[row][col];
        }
    }
    for col in 0..4 {
        jacobian[3][col] = iv_mid(gradient[col]);
    }
    jacobian
}

/// The `4 x 4` interval Jacobian of `S_a` under `route`.
fn square_jacobian<P: CharacteristicPair>(
    pair: &P,
    direction: [f64; 4],
    domain: &Box4,
    route: SeedRoute,
    config: CharacteristicConfig,
) -> [[Interval; 4]; 4] {
    let jacobian = pair.jacobian(domain);
    let gradient = match route {
        SeedRoute::Minors => {
            let hessian = pair.hessian(domain);
            psi_gradient_minors_from(direction, &jacobian, &hessian)
        }
        SeedRoute::Expanded => {
            psi_gradient_expanded(pair, direction, domain, config.expanded_depth)
        }
    };
    let mut out = [[degenerate(0.0); 4]; 4];
    for row in 0..3 {
        for col in 0..4 {
            out[row][col] = jacobian[row][col];
        }
    }
    out[3].copy_from_slice(&gradient);
    out
}

/// The outward-rounded interval enclosure of `psi_a` under `route`.
fn psi_interval<P: CharacteristicPair>(
    pair: &P,
    direction: [f64; 4],
    domain: &Box4,
    route: SeedRoute,
    config: CharacteristicConfig,
) -> Interval {
    match route {
        SeedRoute::Minors => psi_interval_minors(pair, direction, domain),
        SeedRoute::Expanded => {
            psi_interval_expanded(pair, direction, domain, config.expanded_depth)
        }
    }
}

/// The raw interval minors route: `sum_i a_i tau*_i(J)`.
fn psi_interval_minors<P: CharacteristicPair>(
    pair: &P,
    direction: [f64; 4],
    domain: &Box4,
) -> Interval {
    let tau = tau_star_interval(&pair.jacobian(domain));
    let mut sum = degenerate(0.0);
    for axis in 0..4 {
        sum = iv_add(sum, iv_mul(degenerate(direction[axis]), tau[axis]));
    }
    sum
}

/// The expanded hull route: canonical widest-axis subdivision, unioning the
/// minors route over the leaf cells.
fn psi_interval_expanded<P: CharacteristicPair>(
    pair: &P,
    direction: [f64; 4],
    domain: &Box4,
    depth: u32,
) -> Interval {
    if depth == 0 {
        return psi_interval_minors(pair, direction, domain);
    }
    let (low, high) = split_box4(domain);
    iv_union(
        psi_interval_expanded(pair, direction, &low, depth - 1),
        psi_interval_expanded(pair, direction, &high, depth - 1),
    )
}

/// The outward-rounded interval gradient of `psi_a` under `route`.
fn psi_gradient<P: CharacteristicPair>(
    pair: &P,
    direction: [f64; 4],
    domain: &Box4,
    route: SeedRoute,
    depth: u32,
) -> [Interval; 4] {
    match route {
        SeedRoute::Minors => psi_gradient_minors(pair, direction, domain),
        SeedRoute::Expanded => psi_gradient_expanded(pair, direction, domain, depth),
    }
}

/// The raw interval gradient route.
fn psi_gradient_minors<P: CharacteristicPair>(
    pair: &P,
    direction: [f64; 4],
    domain: &Box4,
) -> [Interval; 4] {
    let jacobian = pair.jacobian(domain);
    let hessian = pair.hessian(domain);
    psi_gradient_minors_from(direction, &jacobian, &hessian)
}

/// The raw interval gradient of the minors route from already-evaluated
/// enclosures: `sum_c a_c dtau*_c/dx`. This is the W1 mechanical-eval dedup:
/// the interval Jacobian and Hessian are evaluated once and shared with the
/// caller instead of recomputed by both `psi_interval_minors` and
/// `psi_gradient_minors`.
fn psi_gradient_minors_from(
    direction: [f64; 4],
    jacobian: &[[Interval; 4]; 3],
    hessian: &[[[Interval; 4]; 4]; 3],
) -> [Interval; 4] {
    let dtau = dtau_star_interval(jacobian, hessian);
    let mut gradient = [degenerate(0.0); 4];
    for axis in 0..4 {
        let mut sum = degenerate(0.0);
        for component in 0..4 {
            sum = iv_add(
                sum,
                iv_mul(degenerate(direction[component]), dtau[component][axis]),
            );
        }
        gradient[axis] = sum;
    }
    gradient
}

/// The expanded gradient route: componentwise union over the subdivided cells.
fn psi_gradient_expanded<P: CharacteristicPair>(
    pair: &P,
    direction: [f64; 4],
    domain: &Box4,
    depth: u32,
) -> [Interval; 4] {
    if depth == 0 {
        return psi_gradient_minors(pair, direction, domain);
    }
    let (low, high) = split_box4(domain);
    let left = psi_gradient_expanded(pair, direction, &low, depth - 1);
    let right = psi_gradient_expanded(pair, direction, &high, depth - 1);
    let mut union = [degenerate(0.0); 4];
    for axis in 0..4 {
        union[axis] = iv_union(left[axis], right[axis]);
    }
    union
}

/// `psi_a` at a point (proposals only).
fn psi_point<P: CharacteristicPair>(pair: &P, direction: [f64; 4], point: Point4) -> f64 {
    let jacobian = point_jacobian(pair, point);
    let tau = tau_star_point(&jacobian);
    let mut sum = 0.0_f64;
    for axis in 0..4 {
        sum += direction[axis] * tau[axis];
    }
    sum
}

/// The float point Jacobian of `F`.
fn point_jacobian<P: CharacteristicPair>(pair: &P, point: Point4) -> [[f64; 4]; 3] {
    let jacobian = pair.jacobian(&point_box(&point));
    let mut out = [[0.0_f64; 4]; 3];
    for row in 0..3 {
        for col in 0..4 {
            out[row][col] = iv_mid(jacobian[row][col]);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Cofactor tangent.
// ---------------------------------------------------------------------------

/// The interval cofactor tangent `tau*(J)`: the signed `3 x 3` minors.
fn tau_star_interval(jacobian: &[[Interval; 4]; 3]) -> [Interval; 4] {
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

/// The float cofactor tangent of a point Jacobian.
fn tau_star_point(jacobian: &[[f64; 4]; 3]) -> [f64; 4] {
    let mut tau = [0.0_f64; 4];
    for axis in 0..4 {
        let minor = minor3_point(jacobian, axis);
        let determinant = det3_point(&minor);
        tau[axis] = if axis % 2 == 0 {
            determinant
        } else {
            -determinant
        };
    }
    tau
}

/// The interval gradient of the cofactor tangent,
/// `d tau*_i / d x_k = (-1)^i sum_{r,c} cofactor(M_i)[r][c] * H[r][var(c)][k]`.
fn dtau_star_interval(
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

/// The `3 x 3` float minor of a `3 x 4` Jacobian with column `axis` deleted.
fn minor3_point(jacobian: &[[f64; 4]; 3], axis: usize) -> [[f64; 3]; 3] {
    let mut minor = [[0.0_f64; 3]; 3];
    let mut col = 0usize;
    for source in 0..4 {
        if source == axis {
            continue;
        }
        for row in 0..3 {
            minor[row][col] = jacobian[row][source];
        }
        col += 1;
    }
    minor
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

/// LP-SLAB-CHAIN-1: whether the pivot-`axis` minor `M_axis` is sign-definite on
/// the box `b` -- the carrying condition `M_a != 0` of Lemma A / fact F3. The
/// signed minor is the landed interval `minor3`/`det3` computation on the pair's
/// interval Jacobian restricted to `b`; sign-definite means the interval
/// excludes zero, so the contact arc crosses the face `{x_axis = c}`
/// TRANSVERSALLY throughout `b`. `b` is the pivot-`a` normal form `B_phi x T_B`
/// (`axis` is the pivot).
#[doc(hidden)]
pub fn pivot_minor_sign_definite<P: CharacteristicPair>(pair: &P, b: &Box4, axis: usize) -> bool {
    let (minor, _) = minor3(&pair.jacobian(b), axis);
    let determinant = det3(&minor);
    determinant[0] > 0.0 || determinant[1] < 0.0
}

/// The float `3 x 3` determinant.
fn det3_point(matrix: &[[f64; 3]; 3]) -> f64 {
    matrix[0][0] * (matrix[1][1] * matrix[2][2] - matrix[1][2] * matrix[2][1])
        - matrix[0][1] * (matrix[1][0] * matrix[2][2] - matrix[1][2] * matrix[2][0])
        + matrix[0][2] * (matrix[1][0] * matrix[2][1] - matrix[1][1] * matrix[2][0])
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

/// Whether the cofactor tangent is (numerically) the zero vector: the §5.7 rank
/// floor signal.
fn tau_is_zero(tau: &[Interval; 4]) -> bool {
    tau.iter()
        .all(|component| component[0].abs() <= 1.0e-9 && component[1].abs() <= 1.0e-9)
}

// ---------------------------------------------------------------------------
// The generic square Krawczyk certificate.
// ---------------------------------------------------------------------------

/// The interval Krawczyk image `K(X) = m - Y F(m) + (I - Y J(X))(X - m)` of a
/// square system, with `Y` the float inverse of the midpoint Jacobian.
fn krawczyk3(
    center: &[Interval; 3],
    jacobian: &[[Interval; 3]; 3],
    domain: &[Interval; 3],
) -> Option<[Interval; 3]> {
    let midpoint = midpoint3(domain);
    let point_jacobian = midpoint_matrix3(jacobian);
    let inverse = inverse3(&point_jacobian)?;
    let mut image = [degenerate(0.0); 3];
    for row in 0..3 {
        let mut contraction = degenerate(0.0);
        for col in 0..3 {
            contraction = iv_add(
                contraction,
                iv_mul(degenerate(inverse[row][col]), center[col]),
            );
        }
        let mut linear = degenerate(0.0);
        for col in 0..3 {
            let mut inner = degenerate(if col == row { 1.0 } else { 0.0 });
            for k in 0..3 {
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

/// The `4 x 4` Krawczyk image of `S_a`.
fn krawczyk4(
    center: &[Interval; 4],
    jacobian: &[[Interval; 4]; 4],
    domain: &Box4,
) -> Option<[Interval; 4]> {
    let midpoint = box_midpoint(domain);
    let point_jacobian = midpoint_matrix4(jacobian);
    let inverse = inverse4(&point_jacobian)?;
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
fn krawczyk_certifies<const N: usize>(image: &[Interval; N], domain: &[Interval; N]) -> bool {
    (0..N).all(|axis| {
        image[axis][0] <= image[axis][1]
            && image[axis][0] > domain[axis][0]
            && image[axis][1] < domain[axis][1]
    })
}

/// LP-W4-RADIUS-SELECT: the pre-decided floor of the derived certification
/// radius. A converged Newton correction below it still gets a non-degenerate
/// box, so the derived candidate is never the degenerate point box.
const DERIVED_RADIUS_FLOOR: f64 = 1.0e-9;

/// LP-W4-RADIUS-SELECT: the candidate radius derived from the Newton correction
/// magnitude at the polished point: `r* = max(|dp|, floor)`. The correction is
/// the information the pipeline already has; testing this box first is strictly
/// non-worse than the blind ladder because a miss falls through to the ladder
/// unchanged (A2's retraction: a failed radius condemns nothing).
fn derived_radius(correction: f64) -> f64 {
    correction.abs().max(DERIVED_RADIUS_FLOOR)
}

// ---------------------------------------------------------------------------
// LP-SEED-DIAG-2 -- the probe-level seed-failure discriminator.
//
// Diagnosis only (instruments + a side-channel preview): nothing here is
// consumed by any bracket, verdict, golden or schedule. The accumulator is a
// thread-local `RefCell`, written only when the diag is active (`LOOK_TRACE` in
// production, or the explicit `with_seed_probe_diag` test hook), so a run
// without the flag performs at most one thread-local read per accepted probe
// and is byte-identical.
// ---------------------------------------------------------------------------

/// LP-SEED-DIAG-2: which residual the accepted float iteration actually drove.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeedProbeRoute {
    /// The landed `4 x 4` direction-pinned polish on `S_a = (F, psi_a)`.
    Square,
    /// The bypass E4 cleared-net Newton on the `3`-equation contact system `F`.
    Contact,
}

/// LP-SEED-DIAG-2: the discriminating outcome of one accepted float probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeedProbeClass {
    /// A root of the square system exists in the box and the a-posteriori
    /// epsilon-inflation preview certifies it: the certified refusal was the
    /// width/radius gate, not existence (fix A wins).
    HWidth,
    /// The float route settled at the gap scale: the surfaces do not meet and
    /// the certified refusal is CORRECT (fix: separation strength).
    HDisjoint,
    /// `F` is driven to zero but the direction-pinned gauge `psi_a` has no zero
    /// in the box: the square system genuinely has no root there (fix:
    /// curve-level certification).
    HGauge,
    /// The readings do not fit the three framings (the readings win).
    MeasuredDifferent,
}

/// LP-SEED-DIAG-2: the residual tolerance that separates "driven to zero" from
/// "settled at the gap scale", in model units.
pub const SEED_PROBE_TOL: f64 = 1.0e-8;

/// LP-SEED-DIAG-2: the fix-A preview's epsilon-inflation ladder `c`.
pub const PREVIEW_LADDER: [f64; 3] = [2.0, 10.0, 100.0];

/// LP-SEED-DIAG-2: the fix-A preview's absolute floor `eps_abs` (the Rump
/// absolute term) so a converged probe always yields a non-degenerate box.
pub const PREVIEW_EPS_ABS: f64 = 1.0e-12;

/// LP-SEED-DIAG-2: one accepted float probe with every field the hypothesis
/// discriminator reads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeedProbeRecord {
    /// Which residual the iteration drove.
    pub route: SeedProbeRoute,
    /// `max_i |F_i(endpoint)|` (the three-equation contact residual).
    pub f_residual_max: f64,
    /// `|psi_a(endpoint)|` (the direction-pinned gauge).
    pub psi_abs: f64,
    /// `max(|F|_inf, |psi_a|)` -- the square-system residual.
    pub s_residual_max: f64,
    /// Whether the endpoint lies inside the seed box.
    pub inside_box: bool,
    /// The `4 x 4` point-Jacobian conditioning `||J||_inf * ||J^-1||_inf`
    /// (`f64::INFINITY` when the point Jacobian is singular).
    pub conditioning: f64,
    /// The angle (radians) between the two surface normals at the endpoint.
    pub normal_angle: f64,
    /// The fix-A preview: whether ONE midpoint-preconditioned Krawczyk step on a
    /// box of radius `c * max(s_residual_max, PREVIEW_EPS_ABS)` centered at the
    /// endpoint certifies, for `c in PREVIEW_LADDER`.
    pub preview_certified: [bool; 3],
    /// LP-SEED-DIAG-3: the leaf-box containment verdict the funnel's veto reads
    /// (`point_in_domain`), recorded BEFORE the veto so an outside root is
    /// recorded rather than dropped. Equal to [`Self::inside_box`] by
    /// construction; named for the veto split.
    pub inside: bool,
    /// LP-SEED-DIAG-3: the root's displacement beyond the dyadic leaf box,
    /// relative to the box width on each axis and maximized over the four axes.
    /// `0.0` when inside; the veto magnitude otherwise.
    pub outside_rel: f64,
    /// LP-SEED-DIAG-4: the hash of the thread that pushed this record. Compared
    /// numerically against the pair emission line's `arm_thread` to confirm or
    /// refute the thread-local mismatch (H-THREAD).
    pub push_thread: u64,
}

/// LP-SEED-DIAG-2: the certified-site failure mode of `certify_square4`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeedCertFailMode {
    /// `krawczyk4` could not form an image at all (singular midpoint Jacobian):
    /// the midpoint solve diverged.
    MidpointDivergence,
    /// The image formed but did not satisfy the strict interior containment
    /// `K(X) subset int(X)`.
    Containment,
}

/// LP-SEED-DIAG-2: one `certify_square4` refusal record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeedCertFailRecord {
    /// The typed failure mode.
    pub mode: SeedCertFailMode,
    /// The observed contraction factor `max_axis radius(K(X)) / radius(X)`, or
    /// `INFINITY` when no image was formed.
    pub contraction_factor: f64,
    /// The widest axis width of the box at refusal.
    pub box_width: f64,
}

/// LP-SEED-DIAG-2: the per-pair probe ledger.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeedProbeDiag {
    /// Every accepted float probe.
    pub probes: Vec<SeedProbeRecord>,
    /// Every `certify_square4` refusal at a certified site.
    pub cert_fails: Vec<SeedCertFailRecord>,
    /// The number of probes whose preview certified at each ladder rung.
    pub preview_certified_counts: [usize; 3],
    /// LP-SEED-DIAG-3: the probes the leaf-box containment gate VETOED
    /// (`inside == false`). The accepted float roots the funnel discarded.
    pub vetoed: usize,
    /// LP-SEED-DIAG-3: the `outside_rel` distribution of every probe. Bucket 0
    /// is `0.0` (inside); buckets 1-4 are the logarithmic bands of the
    /// relative displacement beyond the box face.
    pub outside_rel_hist: [usize; 5],
}

impl Default for SeedProbeDiag {
    fn default() -> Self {
        SeedProbeDiag {
            probes: Vec::new(),
            cert_fails: Vec::new(),
            preview_certified_counts: [0; 3],
            vetoed: 0,
            outside_rel_hist: [0; 5],
        }
    }
}

/// LP-SEED-DIAG-4: the process-wide, thread-independent push/path counters. The
/// three push counters discriminate H-THREAD / H-FLAG / H-PATH under the rayon
/// pair pool and the release-only gate path; the four path counters answer
/// whether the corpus direction solves traverse the instrumented function and
/// through which interior entry. All are additive and never consumed by a
/// verdict.
static SEED_PROBE_SITE_REACHED: AtomicU64 = AtomicU64::new(0);
static SEED_PROBE_PUSH_OK: AtomicU64 = AtomicU64::new(0);
static SEED_PROBE_FLAG_OFF: AtomicU64 = AtomicU64::new(0);
static SEED_PROBE_SDI_CALLS: AtomicU64 = AtomicU64::new(0);
static SEED_PROBE_ENTRIES_OVER_DOMAIN: AtomicU64 = AtomicU64::new(0);
static SEED_PROBE_ENTRIES_WHOLE_CELL: AtomicU64 = AtomicU64::new(0);
static SEED_PROBE_GATE_PARTITIONS: AtomicU64 = AtomicU64::new(0);

/// LP-SEED-DIAG-4: one snapshot of the process-wide probe-site counters. The
/// per-pair delta `after - before` is the same drain pattern the origin and
/// phase0 censuses use, so a worker's increments are not lost to a thread-local
/// drain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SeedProbeSiteCensus {
    /// The direction-loop bodies that reached the push site.
    pub site: u64,
    /// The reaches that pushed (the ledger was armed).
    pub ok: u64,
    /// The reaches that did not push (the ledger was disarmed).
    pub flagoff: u64,
    /// `solve_direction_inner` invocations.
    pub sdi_calls: u64,
    /// `interior_critical_seeds_over_domain` invocations (the R-leaf entry).
    pub entries_over_domain: u64,
    /// `interior_critical_seeds` invocations (the whole-cell entry).
    pub entries_whole_cell: u64,
    /// `recursive_gate_partition` invocations (the release-only gate path).
    pub gate_partitions: u64,
}

impl SeedProbeSiteCensus {
    /// The current process-wide totals.
    pub fn read() -> SeedProbeSiteCensus {
        SeedProbeSiteCensus {
            site: SEED_PROBE_SITE_REACHED.load(Ordering::Relaxed),
            ok: SEED_PROBE_PUSH_OK.load(Ordering::Relaxed),
            flagoff: SEED_PROBE_FLAG_OFF.load(Ordering::Relaxed),
            sdi_calls: SEED_PROBE_SDI_CALLS.load(Ordering::Relaxed),
            entries_over_domain: SEED_PROBE_ENTRIES_OVER_DOMAIN.load(Ordering::Relaxed),
            entries_whole_cell: SEED_PROBE_ENTRIES_WHOLE_CELL.load(Ordering::Relaxed),
            gate_partitions: SEED_PROBE_GATE_PARTITIONS.load(Ordering::Relaxed),
        }
    }

    /// The per-pair delta `after - before`.
    pub fn delta(after: SeedProbeSiteCensus, before: SeedProbeSiteCensus) -> SeedProbeSiteCensus {
        SeedProbeSiteCensus {
            site: after.site.saturating_sub(before.site),
            ok: after.ok.saturating_sub(before.ok),
            flagoff: after.flagoff.saturating_sub(before.flagoff),
            sdi_calls: after.sdi_calls.saturating_sub(before.sdi_calls),
            entries_over_domain: after
                .entries_over_domain
                .saturating_sub(before.entries_over_domain),
            entries_whole_cell: after
                .entries_whole_cell
                .saturating_sub(before.entries_whole_cell),
            gate_partitions: after.gate_partitions.saturating_sub(before.gate_partitions),
        }
    }
}

thread_local! {
    /// LP-SEED-DIAG-2: the active probe ledger (this thread).
    static SEED_PROBE_DIAG: RefCell<SeedProbeDiag> = RefCell::new(SeedProbeDiag::default());
    /// LP-SEED-DIAG-2: whether the probe ledger is armed on this thread.
    static SEED_PROBE_DIAG_ON: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// LP-SEED-DIAG-4: the site-counter snapshot at the last per-pair reset.
    static SEED_PROBE_SITE_BASE: std::cell::Cell<SeedProbeSiteCensus> =
        const { std::cell::Cell::new(SeedProbeSiteCensus {
            site: 0,
            ok: 0,
            flagoff: 0,
            sdi_calls: 0,
            entries_over_domain: 0,
            entries_whole_cell: 0,
            gate_partitions: 0,
        }) };
    /// LP-SEED-DIAG-4: the hash of the thread that armed the ledger for the
    /// current pair.
    static SEED_PROBE_ARM_THREAD: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// LP-SEED-DIAG-4: the stable `u64` hash of the calling thread's id.
fn seed_probe_thread_id() -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    std::thread::current().id().hash(&mut hasher);
    hasher.finish()
}

/// LP-SEED-DIAG-2: whether the probe ledger is armed on this thread.
fn seed_probe_diag_on() -> bool {
    SEED_PROBE_DIAG_ON.with(std::cell::Cell::get)
}

/// LP-SEED-DIAG-4: the process-wide probe-site totals.
pub fn seed_probe_site_census() -> SeedProbeSiteCensus {
    SeedProbeSiteCensus::read()
}

/// LP-SEED-DIAG-4: the id hash of the thread that armed the current pair's
/// ledger.
pub fn seed_probe_arm_thread() -> u64 {
    SEED_PROBE_ARM_THREAD.with(std::cell::Cell::get)
}

/// LP-SEED-DIAG-4: the probe-site delta since the last reset/drain, pattern-
/// matched to the per-pair origin drain.
pub fn drain_seed_probe_site_census() -> SeedProbeSiteCensus {
    let now = SeedProbeSiteCensus::read();
    let base = SEED_PROBE_SITE_BASE.with(std::cell::Cell::get);
    SEED_PROBE_SITE_BASE.with(|slot| slot.set(now));
    SeedProbeSiteCensus::delta(now, base)
}

/// LP-SEED-DIAG-2: whether the probe ledger should arm (`LOOK_TRACE` or the
/// thread-local test hook).
pub fn seed_probe_diag_enabled() -> bool {
    seed_probe_diag_on() || std::env::var_os("LOOK_TRACE").is_some()
}

/// LP-SEED-DIAG-2: arms the probe ledger for `body`, restoring the previous
/// arm state. Production reaches the same arm through the `LOOK_TRACE` check in
/// [`seed_pair_inner`].
#[doc(hidden)]
pub fn with_seed_probe_diag<R>(enabled: bool, body: impl FnOnce() -> R) -> R {
    let previous = SEED_PROBE_DIAG_ON.with(|cell| cell.replace(enabled));
    if enabled {
        SEED_PROBE_ARM_THREAD.with(|slot| slot.set(seed_probe_thread_id()));
    }
    let result = body();
    SEED_PROBE_DIAG_ON.with(|cell| cell.set(previous));
    result
}

/// LP-SEED-DIAG-2: zeroes the probe ledger.
/// LP-SEED-DIAG-4: also snapshots the process-wide site counters as the
/// per-pair delta baseline.
pub fn reset_seed_probe_diag() {
    SEED_PROBE_DIAG.with(|cell| *cell.borrow_mut() = SeedProbeDiag::default());
    SEED_PROBE_SITE_BASE.with(|slot| slot.set(SeedProbeSiteCensus::read()));
}

/// LP-SEED-DIAG-2: the current probe ledger (a clone).
pub fn seed_probe_diag() -> SeedProbeDiag {
    SEED_PROBE_DIAG.with(|cell| cell.borrow().clone())
}

/// LP-SEED-DIAG-2: records one accepted probe in the ledger.
fn push_seed_probe(record: SeedProbeRecord) {
    SEED_PROBE_DIAG.with(|cell| {
        let mut diag = cell.borrow_mut();
        for rung in 0..3 {
            if record.preview_certified[rung] {
                diag.preview_certified_counts[rung] =
                    diag.preview_certified_counts[rung].saturating_add(1);
            }
        }
        // LP-SEED-DIAG-3: the containment split. Every recorded probe lands in
        // exactly one bucket, so the histogram sums to `probes.len()`.
        if !record.inside {
            diag.vetoed = diag.vetoed.saturating_add(1);
        }
        let bucket = outside_rel_bucket(record.outside_rel);
        if let Some(slot) = diag.outside_rel_hist.get_mut(bucket) {
            *slot = slot.saturating_add(1);
        }
        diag.probes.push(record);
    });
}

/// LP-SEED-DIAG-2: records one certified-site refusal.
fn record_seed_cert_fail(mode: SeedCertFailMode, contraction_factor: f64, box_width: f64) {
    if !seed_probe_diag_on() {
        return;
    }
    SEED_PROBE_DIAG.with(|cell| {
        cell.borrow_mut().cert_fails.push(SeedCertFailRecord {
            mode,
            contraction_factor,
            box_width,
        });
    });
}

/// LP-SEED-DIAG-2: the observed contraction factor `max_axis width(K)/width(X)`.
fn contraction_factor4(image: &[Interval; 4], domain: &Box4) -> f64 {
    let mut worst = 0.0_f64;
    for axis in 0..4 {
        let width = domain[axis][1] - domain[axis][0];
        if width <= 0.0 {
            continue;
        }
        worst = worst.max((image[axis][1] - image[axis][0]) / width);
    }
    worst
}

/// LP-SEED-DIAG-2: the infinity-norm of a float `4 x 4` matrix.
fn inf_norm4(matrix: &[[f64; 4]; 4]) -> f64 {
    matrix
        .iter()
        .map(|row| row.iter().map(|value| value.abs()).sum::<f64>())
        .fold(0.0_f64, f64::max)
}

/// LP-SEED-DIAG-2: the `4 x 4` point-Jacobian conditioning `||J||_inf *
/// ||J^-1||_inf` (`INFINITY` when singular).
fn square_point_conditioning<P: CharacteristicPair>(
    pair: &P,
    direction: [f64; 4],
    point: &Point4,
) -> f64 {
    let matrix = square_point_jacobian(pair, direction, *point);
    let Some(inverse) = inverse4(&matrix) else {
        return f64::INFINITY;
    };
    inf_norm4(&matrix) * inf_norm4(&inverse)
}

/// LP-SEED-DIAG-2: the angle (radians) between the two surface normals at the
/// endpoint (a flat pair reads `0`).
fn surface_normal_angle<P: CharacteristicPair>(pair: &P, point: &Point4) -> f64 {
    let np = pair.normal_p(degenerate(point[0]), degenerate(point[1]));
    let nq = pair.normal_q(degenerate(point[2]), degenerate(point[3]));
    let a = [iv_mid(np[0]), iv_mid(np[1]), iv_mid(np[2])];
    let b = [iv_mid(nq[0]), iv_mid(nq[1]), iv_mid(nq[2])];
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let na = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    let nb = (b[0] * b[0] + b[1] * b[1] + b[2] * b[2]).sqrt();
    if !(na > 0.0) || !(nb > 0.0) {
        return 0.0;
    }
    (dot / (na * nb)).clamp(-1.0, 1.0).acos()
}

/// LP-SEED-DIAG-2: the fix-A preview. For each rung `c` of the epsilon-inflation
/// ladder, run ONE midpoint-preconditioned Krawczyk step on a box centered at
/// the float endpoint with radius `c * max(residual, PREVIEW_EPS_ABS)` and report
/// whether it certifies. Side channel only: the preview boxes are cloned and the
/// preview refusals are never recorded in the cert-failure ledger.
pub fn preview_certify_ladder<P: CharacteristicPair>(
    pair: &P,
    direction: [f64; 4],
    endpoint: &Point4,
    residual: f64,
    cell: &Box4,
    config: CharacteristicConfig,
) -> [bool; 3] {
    let base = residual.abs().max(PREVIEW_EPS_ABS);
    let mut out = [false; 3];
    for (rung, c) in PREVIEW_LADDER.iter().enumerate() {
        let radius = c * base;
        if let Some(domain) = residual_box_around(endpoint, radius, cell, config) {
            if certify_square4_record(pair, direction, &domain, SeedRoute::Minors, config, false)
                .is_some()
            {
                out[rung] = true;
            }
        }
    }
    out
}

/// LP-SEED-DIAG-2: builds the discriminator record of one accepted probe.
fn build_seed_probe_record<P: CharacteristicPair>(
    pair: &P,
    direction: [f64; 4],
    endpoint: &Point4,
    route: SeedProbeRoute,
    cell: &Box4,
    config: CharacteristicConfig,
) -> SeedProbeRecord {
    let residual = pair.residual(*endpoint);
    let f_residual_max = residual
        .iter()
        .fold(0.0_f64, |acc, value| acc.max(value.abs()));
    let psi_abs = psi_point(pair, direction, *endpoint).abs();
    let s_residual_max = f_residual_max.max(psi_abs);
    let inside = point_in_domain(endpoint, cell);
    SeedProbeRecord {
        route,
        f_residual_max,
        psi_abs,
        s_residual_max,
        inside_box: inside,
        conditioning: square_point_conditioning(pair, direction, endpoint),
        normal_angle: surface_normal_angle(pair, endpoint),
        preview_certified: preview_certify_ladder(
            pair,
            direction,
            endpoint,
            s_residual_max,
            cell,
            config,
        ),
        inside,
        outside_rel: outside_rel(endpoint, cell),
        push_thread: seed_probe_thread_id(),
    }
}

/// LP-SEED-DIAG-2: classifies one probe record into the three-hypothesis
/// discriminator (MEASURED-DIFFERENT is an allowed outcome).
pub fn classify_seed_probe(record: &SeedProbeRecord) -> SeedProbeClass {
    let certified = record.preview_certified.iter().any(|&rung| rung);
    if certified {
        // A root of the square system exists in the box and the a-posteriori
        // epsilon inflation certifies it: the certified gate was width/radius.
        SeedProbeClass::HWidth
    } else if record.f_residual_max <= SEED_PROBE_TOL && record.psi_abs > SEED_PROBE_TOL {
        // F is driven to zero but the gauge never sweeps the perpendicular
        // hyperplane inside the box.
        SeedProbeClass::HGauge
    } else if record.f_residual_max > SEED_PROBE_TOL {
        // No contact root: the float route settled at the gap scale.
        SeedProbeClass::HDisjoint
    } else {
        SeedProbeClass::MeasuredDifferent
    }
}

/// LP-SEED-DIAG-2 test hook: runs the float proposal exactly as the dovetail
/// acceptance site does (landed `4 x 4` polish first, bypass E4 Newton second)
/// and returns the discriminator record of the accepted proposal.
/// LP-SEED-DIAG-3: the record is built BEFORE the leaf-box containment gate
/// (`probe_pair_at` now mirrors that order), so an out-of-box endpoint is
/// returned with `inside == false` and its `outside_rel` rather than dropped.
/// `None` only when no proposal converges.
#[doc(hidden)]
pub fn probe_pair_at<P: CharacteristicPair>(
    pair: &P,
    direction: [f64; 4],
    start: Point4,
    cell: &Box4,
    config: CharacteristicConfig,
) -> Option<SeedProbeRecord> {
    let (proposal, route) = match polish(pair, direction, start) {
        Some(found) => (Some(found), SeedProbeRoute::Square),
        None => match e4_propose(pair, start) {
            Some((root, correction, _basin)) => (Some((root, correction)), SeedProbeRoute::Contact),
            None => (None, SeedProbeRoute::Square),
        },
    };
    let (root, _correction) = proposal?;
    let record = build_seed_probe_record(pair, direction, &root, route, cell, config);
    if seed_probe_diag_on() {
        push_seed_probe(record.clone());
    }
    Some(record)
}

/// LP-SEED-DIAG-2 test hook: the closest-point (gap-scale) probe of a pair that
/// does not meet. The canonical sample grid's minimum-`|F|` point is the
/// closest-point reading, built with the contact route and the (empty) preview
/// ladder.
#[doc(hidden)]
pub fn gap_probe_at<P: CharacteristicPair>(
    pair: &P,
    direction: [f64; 4],
    cell: &Box4,
    config: CharacteristicConfig,
) -> SeedProbeRecord {
    let grid = start_grid(pair, cell, config.samples);
    let (point, _residual) = grid
        .into_iter()
        .min_by(|left, right| left.1.total_cmp(&right.1))
        .unwrap_or((box_midpoint(cell), f64::INFINITY));
    let record = build_seed_probe_record(
        pair,
        direction,
        &point,
        SeedProbeRoute::Contact,
        cell,
        config,
    );
    if seed_probe_diag_on() {
        push_seed_probe(record.clone());
    }
    record
}

/// LP-SEED-DIAG-2: one `log10` residual bucket for the per-pair histogram line.
fn residual_bucket(value: f64) -> usize {
    if !value.is_finite() || value > 1.0e-2 {
        4
    } else if value > 1.0e-4 {
        3
    } else if value > 1.0e-6 {
        2
    } else if value > 1.0e-8 {
        1
    } else {
        0
    }
}

/// LP-SEED-DIAG-3: one `outside_rel` bucket: `0` is exactly inside; `1`-`4`
/// are the logarithmic bands of the relative displacement beyond the face.
fn outside_rel_bucket(value: f64) -> usize {
    if !(value > 0.0) {
        0
    } else if value <= 1.0e-6 {
        1
    } else if value <= 1.0e-3 {
        2
    } else if value <= 1.0e-1 {
        3
    } else {
        4
    }
}

/// LP-SEED-DIAG-3: the maximum over the four axes of the root's displacement
/// beyond the leaf box face, relative to that axis's box width. `0.0` when the
/// root is inside. A degenerate axis (`width <= 0`) contributes its absolute
/// displacement so the reading stays finite and deterministic.
fn outside_rel(endpoint: &Point4, cell: &Box4) -> f64 {
    let mut worst = 0.0_f64;
    for axis in 0..4 {
        let lo = cell[axis][0];
        let hi = cell[axis][1];
        let displacement = if endpoint[axis] < lo {
            lo - endpoint[axis]
        } else if endpoint[axis] > hi {
            endpoint[axis] - hi
        } else {
            0.0
        };
        if displacement <= 0.0 {
            continue;
        }
        let width = hi - lo;
        let relative = if width > 0.0 {
            displacement / width
        } else {
            displacement
        };
        worst = worst.max(relative);
    }
    worst
}

/// LP-SEED-DIAG-2: one angle bucket for the per-pair histogram line.
fn angle_bucket(angle: f64) -> usize {
    if angle <= 1.0e-6 {
        0
    } else if angle <= 0.1 {
        1
    } else if angle <= 1.0 {
        2
    } else {
        3
    }
}

/// LP-SEED-DIAG-2: renders the per-pair probe ledger as the `seed_probe_diag ...`
/// trace body (one line per pair, histogram aggregates by verdict class).
pub fn format_seed_probe_diag(verdict: &str, diag: &SeedProbeDiag) -> String {
    let mut route_square = 0usize;
    let mut route_contact = 0usize;
    let mut inside = 0usize;
    let mut class = [0usize; 4];
    let mut f_hist = [0usize; 5];
    let mut angle_hist = [0usize; 4];
    let mut cond_singular = 0usize;
    let mut cond_hist = [0usize; 4];
    for record in &diag.probes {
        match record.route {
            SeedProbeRoute::Square => route_square += 1,
            SeedProbeRoute::Contact => route_contact += 1,
        }
        if record.inside_box {
            inside += 1;
        }
        match classify_seed_probe(record) {
            SeedProbeClass::HWidth => class[0] += 1,
            SeedProbeClass::HDisjoint => class[1] += 1,
            SeedProbeClass::HGauge => class[2] += 1,
            SeedProbeClass::MeasuredDifferent => class[3] += 1,
        }
        f_hist[residual_bucket(record.f_residual_max)] += 1;
        angle_hist[angle_bucket(record.normal_angle)] += 1;
        if record.conditioning.is_finite() {
            if record.conditioning > 1.0e6 {
                cond_hist[3] += 1;
            } else if record.conditioning > 1.0e3 {
                cond_hist[2] += 1;
            } else if record.conditioning > 10.0 {
                cond_hist[1] += 1;
            } else {
                cond_hist[0] += 1;
            }
        } else {
            cond_singular += 1;
        }
    }
    let mut cert_midpoint = 0usize;
    let mut cert_containment = 0usize;
    for fail in &diag.cert_fails {
        match fail.mode {
            SeedCertFailMode::MidpointDivergence => cert_midpoint += 1,
            SeedCertFailMode::Containment => cert_containment += 1,
        }
    }
    format!(
        "seed_probe_diag verdict={verdict} probes={} route_square={route_square} \
         route_contact={route_contact} inside={inside} class_hwidth={} class_hdisjoint={} \
         class_hgauge={} class_measured={} f_hist={f_hist:?} angle_hist={angle_hist:?} \
         cond_hist={cond_hist:?} cond_singular={cond_singular} cert_fail_midpoint={cert_midpoint} \
         cert_fail_containment={cert_containment} preview_c2={} preview_c10={} preview_c100={} \
         vetoed={} outside_rel_hist={:?}",
        diag.probes.len(),
        class[0],
        class[1],
        class[2],
        class[3],
        diag.preview_certified_counts[0],
        diag.preview_certified_counts[1],
        diag.preview_certified_counts[2],
        diag.vetoed,
        diag.outside_rel_hist,
    )
}

/// LP-SEED-DIAG-4: renders the process-wide site counter suffix appended to the
/// per-pair probe line, with the arming thread's id hash.
fn format_seed_probe_site_diag(census: &SeedProbeSiteCensus, arm_thread: u64) -> String {
    format!(
        "site={} ok={} flagoff={} sdi_calls={} entries_over_domain={} entries_whole_cell={} \
         gate_partitions={} arm_thread={}",
        census.site,
        census.ok,
        census.flagoff,
        census.sdi_calls,
        census.entries_over_domain,
        census.entries_whole_cell,
        census.gate_partitions,
        arm_thread
    )
}

/// LP-SEED-DIAG-2: emits the per-pair probe ledger line (LOOK_TRACE only).
/// LP-SEED-DIAG-4: the process-wide site counters are drained per pair (the
/// same delta pattern as the origin fold) and appended on the same line.
fn emit_seed_probe_diag(verdict: &str) {
    let diag = seed_probe_diag();
    let now = SeedProbeSiteCensus::read();
    let base = SEED_PROBE_SITE_BASE.with(std::cell::Cell::get);
    SEED_PROBE_SITE_BASE.with(|slot| slot.set(now));
    let site = SeedProbeSiteCensus::delta(now, base);
    let arm_thread = SEED_PROBE_ARM_THREAD.with(std::cell::Cell::get);
    eprintln!(
        "{} {}",
        format_seed_probe_diag(verdict, &diag),
        format_seed_probe_site_diag(&site, arm_thread)
    );
    // LP-GATE-DIAG-5: the per-pair gate line, plus the totality-record dump
    // (one `totality_rec` line per consumed leaf, canonical order).
    let gate = gate_diag();
    eprintln!("{}", format_gate_diag(verdict, &gate));
    let records = format_totality_records(&gate);
    if !records.is_empty() {
        eprint!("{records}");
    }
    reset_gate_diag();
}

// ---------------------------------------------------------------------------
// LP-GATE-DIAG-5 -- the gate-path instrument: the per-pair `gate_diag` line,
// the totality-record dump and the discriminating residual-box float probe.
// Side-channel only: the probes run on cloned boxes and nothing is consumed
// (Theorem 19 posture); unarmed runs are byte-identical.
// ---------------------------------------------------------------------------

/// LP-GATE-DIAG-5: the float probe's verdict for one residual box at
/// termination. The trichotomy selects the fix lever: `Curve` a T-closure
/// failure, `Free` an E-closure failure, `Degenerate` the non-transversal class
/// that needs a different certificate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResidualProbeClass {
    /// A curve point was reached: the box holds contact.
    Curve,
    /// No curve point: the float route settled at the gap scale.
    Free,
    /// A curve point with near-parallel contact normals.
    Degenerate,
    /// No probe start converged.
    NoConv,
}

/// LP-GATE-DIAG-5: why subdivision stopped at one residual leaf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResidualStopReason {
    /// The `h_min` width floor fired.
    WidthCeiling,
    /// The `N_max` node ceiling fired.
    NodeCeiling,
    /// A budget refusal (Tangential/Capped/edge/multi-arc).
    Budget,
}

/// LP-GATE-DIAG-5: the absolute residual tolerance a probe must beat to count
/// as a reached curve point.
const RES_PROBE_TOL: f64 = 1.0e-9;
/// LP-GATE-DIAG-5: the damped Gauss-Newton stationarity step tolerance.
const RES_PROBE_STEP_TOL: f64 = 1.0e-12;
/// LP-GATE-DIAG-5: the probe iteration cap.
const RES_PROBE_MAX_ITERS: usize = 64;
/// LP-GATE-DIAG-5: the damping added to the normal-equation diagonal (the
/// cleared Jacobian is `3 x 4`, so the probe is a damped least-squares solve).
const RES_PROBE_DAMP: f64 = 1.0e-10;
/// LP-GATE-DIAG-5: `||n1 x n2|| / (||n1|| ||n2||)` at or below this tags the
/// near-degenerate (non-transversal) contact class.
const RES_PROBE_DEGENERATE_CROSS: f64 = 1.0e-3;

/// LP-GATE-DIAG-5: the per-pair gate diagnostic accumulator. Counters only;
/// every field is additive and consumed by the `gate_diag` trace line.
#[derive(Debug, Clone, PartialEq)]
pub struct GateDiag {
    /// The popped gate nodes.
    pub nodes: usize,
    /// The boxes split.
    pub splits: usize,
    /// E leaves.
    pub empty: usize,
    /// T leaves.
    pub trace: usize,
    /// R leaves.
    pub residual: usize,
    /// The smallest residual-leaf width (the `f64` bit pattern; `0` empty).
    pub residual_min_width_bits: u64,
    /// The effective `N_max` node ceiling.
    pub node_ceiling: usize,
    /// The dodge rounds run.
    pub dodge_rounds: usize,
    /// The dodge candidate planes evaluated.
    pub dodge_candidates: usize,
    /// The dodge budget refusals.
    pub dodge_refusals: usize,
    /// The fold-direction ladder attempts.
    pub fold_dir_attempts: usize,
    /// The fold-direction leaves certified (coordinate or tangent rung).
    pub fold_dir_certified: usize,
    /// The two-crossing leaves whose ladder exhausted.
    pub fold_dir_exhausted: usize,
    /// The E4 float-Newton proposals attributed to this pair.
    pub e4_proposals: usize,
    /// The E4 float-Newton proposals that converged.
    pub e4_converged: usize,
    /// LP-TANGENT-ROUTE-2: the fold-route Sⱼ polish proposals attempted.
    pub fold_propose_attempts: usize,
    /// LP-TANGENT-ROUTE-2: the fold-route proposals whose polish converged.
    pub fold_propose_converged: usize,
    /// LP-TANGENT-ROUTE-2: the fold-route stagnation fallbacks run.
    pub fold_propose_stagnation_fallbacks: usize,
    /// Residual boxes whose probe reached a non-degenerate curve point.
    pub res_probe_curve: usize,
    /// Residual boxes whose probe settled curve-free.
    pub res_probe_free: usize,
    /// Residual boxes whose probe reached a near-degenerate curve point.
    pub res_probe_degenerate: usize,
    /// Residual boxes whose probe did not converge.
    pub res_probe_noconv: usize,
    /// The residual-leaf width histogram (logarithmic buckets).
    pub res_width_hist: [usize; 5],
    /// The residual-leaf depth histogram (bucketed at 7).
    pub res_depth_hist: [usize; 8],
    /// Residual leaves fired by the width floor.
    pub res_stop_width: usize,
    /// Residual leaves fired by the node ceiling.
    pub res_stop_nodes: usize,
    /// Residual leaves fired by a budget refusal.
    pub res_stop_budget: usize,
    /// One verdict record per consumed leaf.
    pub totality_records: Vec<TotalityRecord>,
}

impl Default for GateDiag {
    fn default() -> Self {
        GateDiag {
            nodes: 0,
            splits: 0,
            empty: 0,
            trace: 0,
            residual: 0,
            residual_min_width_bits: 0,
            node_ceiling: 0,
            dodge_rounds: 0,
            dodge_candidates: 0,
            dodge_refusals: 0,
            fold_dir_attempts: 0,
            fold_dir_certified: 0,
            fold_dir_exhausted: 0,
            e4_proposals: 0,
            e4_converged: 0,
            fold_propose_attempts: 0,
            fold_propose_converged: 0,
            fold_propose_stagnation_fallbacks: 0,
            res_probe_curve: 0,
            res_probe_free: 0,
            res_probe_degenerate: 0,
            res_probe_noconv: 0,
            res_width_hist: [0; 5],
            res_depth_hist: [0; 8],
            res_stop_width: 0,
            res_stop_nodes: 0,
            res_stop_budget: 0,
            totality_records: Vec::new(),
        }
    }
}

thread_local! {
    /// LP-GATE-DIAG-5: the active per-pair gate diagnostic (this thread).
    static GATE_DIAG: RefCell<GateDiag> = RefCell::new(GateDiag::default());
}

/// LP-GATE-DIAG-5: zeroes the per-pair gate diagnostic.
pub fn reset_gate_diag() {
    GATE_DIAG.with(|cell| *cell.borrow_mut() = GateDiag::default());
}

/// LP-GATE-DIAG-5: the current per-pair gate diagnostic (a clone).
pub fn gate_diag() -> GateDiag {
    GATE_DIAG.with(|cell| cell.borrow().clone())
}

/// LP-GATE-DIAG-5: one logarithmic width bucket for the residual histogram.
fn residual_width_bucket(width: f64) -> usize {
    if !width.is_finite() || width <= 1.0e-6 {
        0
    } else if width <= 1.0e-3 {
        1
    } else if width <= 1.0e-1 {
        2
    } else if width <= 1.0 {
        3
    } else {
        4
    }
}

/// LP-GATE-DIAG-5: folds one gate outcome into the per-pair diagnostic, probing
/// every residual leaf on a cloned box in the side channel.
fn accumulate_gate_diag<P: CharacteristicPair>(
    pair: &P,
    gate: &RecursiveGateOutcome,
    params: &RecursiveGateParams,
    config: CharacteristicConfig,
) {
    GATE_DIAG.with(|slot| {
        let mut diag = slot.borrow_mut();
        let census = &gate.census;
        diag.nodes += census.nodes;
        diag.splits += census.splits;
        diag.empty += census.empty_leaves;
        diag.trace += census.trace_leaves;
        diag.residual += census.residual_leaves;
        if params.n_max > diag.node_ceiling {
            diag.node_ceiling = params.n_max;
        }
        diag.dodge_rounds += census.dodge_rounds;
        diag.dodge_candidates += census.dodge_candidates_tried;
        diag.dodge_refusals += census.dodge_budget_refusals;
        diag.fold_dir_attempts += census.fold_direction_attempts;
        diag.fold_dir_certified +=
            census.fold_direction_coordinate_certified + census.fold_direction_tangent_certified;
        diag.fold_dir_exhausted += census.fold_direction_exhausted;
        diag.res_stop_width += census.residual_width;
        diag.res_stop_nodes += census.residual_nodes;
        diag.res_stop_budget += census
            .residual_leaves
            .saturating_sub(census.residual_width + census.residual_nodes);
        for record in &census.totality_records {
            diag.totality_records.push(record.clone());
        }
        for leaf in &gate.leaves {
            if leaf.verdict != GateVerdict::Residual {
                continue;
            }
            let width = box_width4(&leaf.cell);
            let bits = if width.is_finite() && width > 0.0 {
                width.to_bits()
            } else {
                0
            };
            if bits != 0
                && (diag.residual_min_width_bits == 0 || bits < diag.residual_min_width_bits)
            {
                diag.residual_min_width_bits = bits;
            }
            diag.res_width_hist[residual_width_bucket(width)] += 1;
            diag.res_depth_hist[(leaf.node.depth as usize).min(7)] += 1;
            match classify_residual_box(pair, &leaf.cell, config) {
                ResidualProbeClass::Curve => diag.res_probe_curve += 1,
                ResidualProbeClass::Free => diag.res_probe_free += 1,
                ResidualProbeClass::Degenerate => diag.res_probe_degenerate += 1,
                ResidualProbeClass::NoConv => diag.res_probe_noconv += 1,
            }
        }
    });
}

/// LP-GATE-DIAG-5: the float cleared-form Jacobian of `F` at a point.
fn cleared_point_jacobian<P: CharacteristicPair>(pair: &P, point: Point4) -> [[f64; 4]; 3] {
    let jacobian = pair.cleared_jacobian(&point_box(&point));
    let mut out = [[0.0_f64; 4]; 3];
    for row in 0..3 {
        for col in 0..4 {
            out[row][col] = iv_mid(jacobian[row][col]);
        }
    }
    out
}

/// LP-GATE-DIAG-5: one probe step outcome.
enum ResidualProbeStep {
    /// A curve point was reached: the residual fell below `RES_PROBE_TOL`.
    Curve(Point4),
    /// The float route reached a stationary point of `||G||` above the
    /// tolerance: a curve-free box.
    Free,
    /// No stationary point was reached.
    NoConv,
}

/// LP-GATE-DIAG-5: the damped Gauss-Newton probe of the cleared form `G` from
/// `start`. A pure float side channel: the initial residual, the `3 x 4` Jacobian
/// stationarity and the settled residual decide the class; nothing leaves the
/// box and no verdict reads it.
fn residual_probe_newton<P: CharacteristicPair>(pair: &P, start: Point4) -> ResidualProbeStep {
    let mut point = start;
    for _ in 0..RES_PROBE_MAX_ITERS {
        let residual = pair.cleared_residual(point);
        let mut norm2 = 0.0_f64;
        for value in residual {
            norm2 += value * value;
        }
        if norm2.sqrt() <= RES_PROBE_TOL {
            return ResidualProbeStep::Curve(point);
        }
        let jacobian = cleared_point_jacobian(pair, point);
        let mut gram = [[0.0_f64; 4]; 4];
        for a in 0..4 {
            for b in 0..4 {
                let mut sum = 0.0_f64;
                for row in 0..3 {
                    sum += jacobian[row][a] * jacobian[row][b];
                }
                gram[a][b] = sum;
            }
        }
        for axis in 0..4 {
            gram[axis][axis] += RES_PROBE_DAMP;
        }
        let Some(inverse) = inverse4(&gram) else {
            return ResidualProbeStep::NoConv;
        };
        let mut gradient = [0.0_f64; 4];
        for axis in 0..4 {
            let mut sum = 0.0_f64;
            for row in 0..3 {
                sum += jacobian[row][axis] * residual[row];
            }
            gradient[axis] = sum;
        }
        let mut delta = [0.0_f64; 4];
        for axis in 0..4 {
            let mut sum = 0.0_f64;
            for col in 0..4 {
                sum += inverse[axis][col] * gradient[col];
            }
            delta[axis] = sum;
        }
        let mut step = 0.0_f64;
        let mut scale = 0.0_f64;
        for axis in 0..4 {
            step = step.max(delta[axis].abs());
            scale = scale.max(point[axis].abs());
        }
        for axis in 0..4 {
            point[axis] -= delta[axis];
        }
        if point.iter().any(|value| !value.is_finite()) {
            return ResidualProbeStep::NoConv;
        }
        if step <= RES_PROBE_STEP_TOL * (1.0 + scale) {
            let settled = pair.cleared_residual(point);
            let mut settled2 = 0.0_f64;
            for value in settled {
                settled2 += value * value;
            }
            return if settled2.sqrt() <= RES_PROBE_TOL {
                ResidualProbeStep::Curve(point)
            } else {
                ResidualProbeStep::Free
            };
        }
    }
    ResidualProbeStep::NoConv
}

/// LP-GATE-DIAG-5: `||n1 x n2|| / (||n1|| ||n2||)` at a point; `0.0` when a
/// normal vanishes (already degenerate).
fn surface_normal_cross_ratio<P: CharacteristicPair>(pair: &P, point: &Point4) -> f64 {
    let n1 = pair.normal_p(degenerate(point[0]), degenerate(point[1]));
    let n2 = pair.normal_q(degenerate(point[2]), degenerate(point[3]));
    let a = [iv_mid(n1[0]), iv_mid(n1[1]), iv_mid(n1[2])];
    let b = [iv_mid(n2[0]), iv_mid(n2[1]), iv_mid(n2[2])];
    let cross = [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ];
    let cross_norm = (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
    let a_norm = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    let b_norm = (b[0] * b[0] + b[1] * b[1] + b[2] * b[2]).sqrt();
    if !(a_norm > 0.0) || !(b_norm > 0.0) {
        return 0.0;
    }
    (cross_norm / (a_norm * b_norm)).clamp(0.0, 1.0)
}

/// LP-GATE-DIAG-5: the 17 probe starts of a box: the midpoint then the 16
/// corners, in canonical order.
fn residual_probe_starts(cell: &Box4) -> Vec<Point4> {
    let mut starts = Vec::with_capacity(17);
    starts.push(box_midpoint(cell));
    for mask in 0..16usize {
        let mut point = [0.0_f64; 4];
        for axis in 0..4 {
            point[axis] = cell[axis][(mask >> axis) & 1];
        }
        starts.push(point);
    }
    starts
}

/// LP-GATE-DIAG-5: classifies one residual box by the float probe of the cleared
/// form driven from the box midpoint and corners. Degenerate dominates curve,
/// which dominates free, which dominates no-convergence. Pure side channel.
pub fn classify_residual_box<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    _config: CharacteristicConfig,
) -> ResidualProbeClass {
    let mut curve = false;
    let mut free = false;
    for start in residual_probe_starts(cell) {
        match residual_probe_newton(pair, start) {
            ResidualProbeStep::Curve(point) => {
                curve = true;
                if surface_normal_cross_ratio(pair, &point) <= RES_PROBE_DEGENERATE_CROSS {
                    return ResidualProbeClass::Degenerate;
                }
            }
            ResidualProbeStep::Free => free = true,
            ResidualProbeStep::NoConv => {}
        }
    }
    if curve {
        ResidualProbeClass::Curve
    } else if free {
        ResidualProbeClass::Free
    } else {
        ResidualProbeClass::NoConv
    }
}

/// LP-GATE-DIAG-5: the stable slug of a totality consumer path.
fn totality_consumer_slug(consumer: TotalityConsumer) -> &'static str {
    match consumer {
        TotalityConsumer::RecursiveGatePartition => "recursive_gate_partition",
        TotalityConsumer::FirstOrder => "first_order",
        TotalityConsumer::StraightToDovetail => "straight_to_dovetail",
    }
}

/// LP-GATE-DIAG-5: the stable slug of a totality verdict.
fn totality_verdict_slug(verdict: &TotalityVerdict) -> String {
    match verdict {
        TotalityVerdict::Excluded => "excluded".to_string(),
        TotalityVerdict::Certified => "certified".to_string(),
        TotalityVerdict::Residual => "residual".to_string(),
        TotalityVerdict::Refused { provenance } => format!("refused:{provenance}"),
    }
}

/// LP-GATE-DIAG-5: renders the per-pair `gate_diag ...` trace body.
pub fn format_gate_diag(verdict: &str, diag: &GateDiag) -> String {
    format!(
        "gate_diag verdict={verdict} nodes={} splits={} empty={} trace={} residual={} \
         residual_min_width_bits={} node_ceiling={} dodge_rounds={} dodge_candidates={} \
         dodge_refusals={} fold_dir_attempts={} fold_dir_certified={} fold_dir_exhausted={} \
         e4_proposals={} e4_converged={} fold_propose_attempts={} fold_propose_converged={} \
         fold_propose_stagnation_fallbacks={} res_probe_curve={} res_probe_free={} \
         res_probe_degenerate={} res_probe_noconv={} res_width_hist={:?} res_depth_hist={:?} \
         res_stop_width={} res_stop_nodes={} res_stop_budget={}",
        diag.nodes,
        diag.splits,
        diag.empty,
        diag.trace,
        diag.residual,
        diag.residual_min_width_bits,
        diag.node_ceiling,
        diag.dodge_rounds,
        diag.dodge_candidates,
        diag.dodge_refusals,
        diag.fold_dir_attempts,
        diag.fold_dir_certified,
        diag.fold_dir_exhausted,
        diag.e4_proposals,
        diag.e4_converged,
        diag.fold_propose_attempts,
        diag.fold_propose_converged,
        diag.fold_propose_stagnation_fallbacks,
        diag.res_probe_curve,
        diag.res_probe_free,
        diag.res_probe_degenerate,
        diag.res_probe_noconv,
        diag.res_width_hist,
        diag.res_depth_hist,
        diag.res_stop_width,
        diag.res_stop_nodes,
        diag.res_stop_budget,
    )
}

/// LP-GATE-DIAG-5: renders one `totality_rec` line per consumed leaf, in
/// canonical record order. Empty when no leaf was consumed.
pub fn format_totality_records(diag: &GateDiag) -> String {
    let mut out = String::new();
    for record in &diag.totality_records {
        out.push_str(&format!(
            "totality_rec leaf={} consumer={} verdict={}\n",
            record.leaf,
            totality_consumer_slug(record.consumer),
            totality_verdict_slug(&record.verdict),
        ));
    }
    out
}

// ---------------------------------------------------------------------------
// LP-TOPO-LOCAL-D -- root-certificate inheritance (Theorem 2.3), straddle
// resolution (Definition 2.5) and seeded contraction (A3).
// ---------------------------------------------------------------------------

/// LP-TOPO-LOCAL-D (C4): the full root certificate of one square system.
///
/// `domain` is the certified input box `X`; `enclosure` is `R = K(X) ∩ X`
/// (outward); `root` is the midpoint of the Krawczyk image (the landed
/// [`CriticalSeed::point`]). Theorem 2.3 needs child boxes to be subsets of
/// `domain`, and cross-region dedup is impossible without `X`.
#[derive(Debug, Clone, PartialEq)]
pub struct RootCertificate {
    /// The certified root point (the Krawczyk image midpoint).
    pub root: Point4,
    /// The enclosure `R = K(X) ∩ X` (outward) -- the inheritance currency.
    pub enclosure: Box4,
    /// The certified domain `X` the certificate is valid over.
    pub domain: Box4,
}

/// LP-TOPO-LOCAL-D (Theorem 2.3): the three-case child disposition of a
/// certified root enclosure. Comparisons only -- no Krawczyk on the child.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RootInheritance {
    /// `R ⊆ Y`: the child contains exactly one root of the system.
    Unique,
    /// `R ∩ Y = ∅`: a certified absence.
    Absent,
    /// The straddle case: `R` neither contains nor excludes `Y`.
    ParentOwned,
}

/// LP-TOPO-LOCAL-D (Definition 2.5): the ownership verdict of a straddled
/// certificate over a set of children.
#[derive(Debug, Clone, PartialEq)]
pub enum Ownership {
    /// Theorem 2.3 case 1 holds for exactly one child; `owner` contains `R`
    /// and `absent` are certified empty.
    Unique {
        /// The owning child index.
        owner: usize,
        /// The children certified empty.
        absent: Vec<usize>,
    },
    /// Otherwise the root is parent-owned (Definition 2.5), attached to the
    /// children whose intersection with `R` is non-empty (Theorem 2.3(4));
    /// `absent` are the children certified empty.
    ParentOwned {
        /// The children meeting `R`.
        attached: Vec<usize>,
        /// The children certified empty.
        absent: Vec<usize>,
    },
}

/// Whether `outer` contains `inner` on every axis (closed boxes).
fn box_contains(outer: &Box4, inner: &Box4) -> bool {
    (0..4).all(|axis| outer[axis][0] <= inner[axis][0] && inner[axis][1] <= outer[axis][1])
}

/// Whether two closed boxes are disjoint on at least one axis.
fn box_disjoint(left: &Box4, right: &Box4) -> bool {
    (0..4).any(|axis| left[axis][1] < right[axis][0] || right[axis][1] < left[axis][0])
}

/// The closed-box intersection, or `None` when disjoint.
fn intersect_box(left: &Box4, right: &Box4) -> Option<Box4> {
    let mut out = [degenerate(0.0); 4];
    for axis in 0..4 {
        let lo = left[axis][0].max(right[axis][0]);
        let hi = left[axis][1].min(right[axis][1]);
        if lo > hi {
            return None;
        }
        out[axis] = [lo, hi];
    }
    Some(out)
}

/// LP-TOPO-LOCAL-D (Theorem 2.3): the comparisons-only disposition of one child
/// against a certified root enclosure. Uniqueness inheritance REQUIRES a
/// derivative enclosure over all of `X` (Remark 2.2), which is what the
/// certificate's [`RootCertificate::domain`] records.
pub fn inherit(certificate: &RootCertificate, child: &Box4) -> RootInheritance {
    if box_contains(child, &certificate.enclosure) {
        RootInheritance::Unique
    } else if box_disjoint(&certificate.enclosure, child) {
        RootInheritance::Absent
    } else {
        RootInheritance::ParentOwned
    }
}

/// LP-TOPO-LOCAL-D (Definition 2.5): resolves a straddled certificate over a
/// child cover with at most `k_max` deterministic refinement steps.
///
/// Each step bisects the still-straddling children (canonical widest-axis
/// dyadic split) and re-runs the comparisons-only [`inherit`]; the frontier is
/// schedule-independent, so the verdict is deterministic. A child is `Unique`
/// once any fragment contains `R`, `Absent` once every fragment is disjoint
/// from `R`, and straddling otherwise. After `k_max` steps the remaining
/// straddles fall back to parent-ownership, because a root on a shared face is
/// decided by Theorem 2.3(4) and no number of steps can decide it.
pub fn resolve_straddle(
    certificate: &RootCertificate,
    children: &[Box4],
    k_max: usize,
) -> Ownership {
    let enclosure = &certificate.enclosure;
    let mut fragments: Vec<(usize, Box4)> = children.iter().copied().enumerate().collect();
    let mut step = 0usize;
    loop {
        let mut unique = vec![false; children.len()];
        let mut straddle = vec![false; children.len()];
        let mut absent = vec![false; children.len()];
        for (index, box_) in &fragments {
            match inherit(certificate, box_) {
                RootInheritance::Unique => unique[*index] = true,
                RootInheritance::Absent => absent[*index] = true,
                RootInheritance::ParentOwned => straddle[*index] = true,
            }
        }
        let owners: Vec<usize> = (0..children.len())
            .filter(|&index| unique[index] && !straddle[index])
            .collect();
        let pending: Vec<usize> = (0..children.len())
            .filter(|&index| straddle[index] && !unique[index])
            .collect();
        let certified_absent: Vec<usize> = (0..children.len())
            .filter(|&index| absent[index] && !unique[index] && !straddle[index])
            .collect();
        if owners.len() == 1 && pending.is_empty() {
            return Ownership::Unique {
                owner: owners[0],
                absent: certified_absent,
            };
        }
        if owners.len() > 1 {
            let mut attached = owners;
            attached.extend(pending.iter().copied());
            attached.sort_unstable();
            attached.dedup();
            return Ownership::ParentOwned {
                attached,
                absent: certified_absent,
            };
        }
        if pending.is_empty() || step == k_max {
            let attached: Vec<usize> = (0..children.len())
                .filter(|&index| !box_disjoint(enclosure, &children[index]))
                .collect();
            let absent: Vec<usize> = (0..children.len())
                .filter(|&index| box_disjoint(enclosure, &children[index]))
                .collect();
            return Ownership::ParentOwned { attached, absent };
        }
        let mut refined: Vec<(usize, Box4)> = Vec::with_capacity(fragments.len() + pending.len());
        for (index, box_) in &fragments {
            if pending.contains(index) {
                let (low, high) = split_box4(box_);
                refined.push((*index, low));
                refined.push((*index, high));
            } else {
                refined.push((*index, *box_));
            }
        }
        fragments = refined;
        step += 1;
    }
}

/// LP-TOPO-LOCAL-D: the root-identity rule. Two certificates name the same root
/// only if one enclosure lies in the other's certified domain.
pub fn same_root(left: &RootCertificate, right: &RootCertificate) -> bool {
    box_contains(&right.domain, &left.enclosure) || box_contains(&left.domain, &right.enclosure)
}

/// LP-TOPO-LOCAL-D (A3): the seed-inflation box `X₀ = R + [−δ, δ]·w(R)`,
/// widened outward by one ulp. It is evaluated AS GIVEN -- never intersected
/// with a child box (an interface root's child clamp can degenerate to a
/// zero-width sliver, which no Krawczyk containment can ever close).
pub fn inflate_enclosure(certificate: &RootCertificate, delta: f64) -> Box4 {
    let mut inflated = [degenerate(0.0); 4];
    for axis in 0..4 {
        let width = certificate.enclosure[axis][1] - certificate.enclosure[axis][0];
        let pad = delta * width;
        inflated[axis] = [
            next_down(certificate.enclosure[axis][0] - pad),
            next_up(certificate.enclosure[axis][1] + pad),
        ];
    }
    inflated
}

/// LP-TOPO-LOCAL-D (A3): the seeded contraction. Starting from the rooted
/// certificate's enclosure, try the ε-inflation radii `δ = 0.1` then `δ = 1.0`
/// (Rump's ε-inflation; the `derived_radius` precedent prepended to the radius
/// ladder), then fall back to the certificate's own domain by enumeration. The
/// working box is handed to [`contract_square4`] as given: it is never
/// intersected with the consuming child box.
pub fn contract_square4_seeded<P: CharacteristicPair>(
    pair: &P,
    direction: [f64; 4],
    certificate: &RootCertificate,
    config: CharacteristicConfig,
) -> SquareContraction {
    for delta in [0.1_f64, 1.0] {
        let inflated = inflate_enclosure(certificate, delta);
        let outcome = contract_square4(pair, direction, &inflated, config);
        if outcome.certified || outcome.excluded {
            return outcome;
        }
    }
    contract_square4(pair, direction, &certificate.domain, config)
}

/// The float inverse of a `3 x 3` matrix, or `None` when singular.
fn inverse3(matrix: &[[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    inverse_square(matrix)
}

/// The float inverse of a `4 x 4` matrix, or `None` when singular.
fn inverse4(matrix: &[[f64; 4]; 4]) -> Option<[[f64; 4]; 4]> {
    inverse_square(matrix)
}

/// The Gauss-Jordan float inverse of a square matrix.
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
// Box helpers.
// ---------------------------------------------------------------------------

/// The three free axes of a fixed axis, ascending.
fn free_axes3(fixed: usize) -> [usize; 3] {
    let mut axes = [0usize; 3];
    let mut slot = 0usize;
    for axis in 0..4 {
        if axis != fixed {
            axes[slot] = axis;
            slot += 1;
        }
    }
    axes
}

/// The full 4-box with `axis` fixed at `fixed` and the free axes set from
/// `free_box`.
fn full_box4(axis: usize, fixed: f64, free: &[usize; 3], free_box: &[Interval; 3]) -> Box4 {
    let mut full = [degenerate(0.0); 4];
    full[axis] = degenerate(fixed);
    for (slot, a) in free.iter().enumerate() {
        full[*a] = free_box[slot];
    }
    full
}

/// The degenerate full 4-box at the free-box midpoint with `axis` fixed.
fn degenerate_box4(axis: usize, fixed: f64, free: &[usize; 3], free_box: &[Interval; 3]) -> Box4 {
    let mut full = [degenerate(0.0); 4];
    full[axis] = degenerate(fixed);
    for (slot, a) in free.iter().enumerate() {
        full[*a] = degenerate(iv_mid(free_box[slot]));
    }
    full
}

/// LP-L2-FLOAT-PROPOSERS: the free `3`-box of a full 4-box on `free` axes.
fn free_box3(domain: &Box4, free: &[usize; 3]) -> [Interval; 3] {
    let mut out = [degenerate(0.0); 3];
    for (slot, axis) in free.iter().enumerate() {
        out[slot] = domain[*axis];
    }
    out
}

/// LP-L2-FLOAT-PROPOSERS: the full point with `axis` fixed and the free axes
/// taken from the free point.
fn point4_free(axis: usize, fixed: f64, free: &[usize; 3], point: &[f64; 3]) -> Point4 {
    let mut full = [0.0_f64; 4];
    full[axis] = fixed;
    for (slot, a) in free.iter().enumerate() {
        full[*a] = point[slot];
    }
    full
}

/// The certified point of a face root.
fn certified_point4(axis: usize, fixed: f64, free: &[usize; 3], image: &[Interval; 3]) -> Point4 {
    let mut point = [0.0_f64; 4];
    point[axis] = fixed;
    for (slot, a) in free.iter().enumerate() {
        point[*a] = iv_mid(image[slot]);
    }
    point
}

/// The certified box of a face root.
fn certified_domain4(axis: usize, fixed: f64, free: &[usize; 3], image: &[Interval; 3]) -> Box4 {
    let mut domain = [degenerate(0.0); 4];
    domain[axis] = degenerate(fixed);
    for (slot, a) in free.iter().enumerate() {
        domain[*a] = image[slot];
    }
    domain
}

/// The `3 x 3` free minor of a `3 x 4` Jacobian.
fn free_minor3(jacobian: &[[Interval; 4]; 3], free: &[usize; 3]) -> [[Interval; 3]; 3] {
    let mut minor = [[degenerate(0.0); 3]; 3];
    for row in 0..3 {
        for (col, a) in free.iter().enumerate() {
            minor[row][col] = jacobian[row][*a];
        }
    }
    minor
}

/// LP-L2-FLOAT-PROPOSERS: the `3 x 3` float free minor of a `3 x 4` float
/// Jacobian (the `free_minor3` mirror for the float Newton).
fn free_minor3_point(jacobian: &[[f64; 4]; 3], free: &[usize; 3]) -> [[f64; 3]; 3] {
    let mut minor = [[0.0_f64; 3]; 3];
    for row in 0..3 {
        for (col, a) in free.iter().enumerate() {
            minor[row][col] = jacobian[row][*a];
        }
    }
    minor
}

/// Splits a free 3-box on its widest axis at the midpoint.
fn split_free_box3(free_box: &[Interval; 3]) -> ([Interval; 3], [Interval; 3]) {
    let mut axis = 0usize;
    let mut best = free_box[0][1] - free_box[0][0];
    for index in 1..3 {
        let width = free_box[index][1] - free_box[index][0];
        if width > best {
            best = width;
            axis = index;
        }
    }
    let mut low = *free_box;
    let mut high = *free_box;
    let mid = iv_mid(free_box[axis]);
    low[axis] = [free_box[axis][0], mid];
    high[axis] = [mid, free_box[axis][1]];
    (low, high)
}

/// Splits a 4-box on its widest axis at the midpoint.
fn split_box4(domain: &Box4) -> (Box4, Box4) {
    let mut axis = 0usize;
    let mut best = domain[0][1] - domain[0][0];
    for index in 1..4 {
        let width = domain[index][1] - domain[index][0];
        if width > best {
            best = width;
            axis = index;
        }
    }
    let mut low = *domain;
    let mut high = *domain;
    let mid = iv_mid(domain[axis]);
    low[axis] = [domain[axis][0], mid];
    high[axis] = [mid, domain[axis][1]];
    (low, high)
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

/// A box of `radius` around a point, clipped to the cell; `None` when the clip
/// empties an axis.
fn box_around(point: &Point4, radius: f64, cell: &Box4) -> Option<Box4> {
    let mut domain = [degenerate(0.0); 4];
    for axis in 0..4 {
        let lo = (point[axis] - radius).max(cell[axis][0]);
        let hi = (point[axis] + radius).min(cell[axis][1]);
        if lo > hi {
            return None;
        }
        domain[axis] = [lo, hi];
    }
    Some(domain)
}

/// Whether a point lies in the closed domain box (with an outward tolerance).
fn point_in_domain(point: &Point4, cell: &Box4) -> bool {
    (0..4)
        .all(|axis| point[axis] >= cell[axis][0] - 1.0e-9 && point[axis] <= cell[axis][1] + 1.0e-9)
}

/// The face (side, coordinate) a certified enclosure touches on `axis`, if any.
/// The enclosure is the Krawczyk image containing the root, so touching the
/// domain boundary value proves the root lies on the incident face.
fn face_of_interval(cell: &Box4, axis: usize, domain: &Box4) -> Option<(usize, f64)> {
    if domain[axis][0] <= cell[axis][0] && cell[axis][0] <= domain[axis][1] {
        Some((0, cell[axis][0]))
    } else if domain[axis][0] <= cell[axis][1] && cell[axis][1] <= domain[axis][1] {
        Some((1, cell[axis][1]))
    } else {
        None
    }
}

/// Whether two certified enclosures intersect on every axis.
fn enclosures_intersect(left: &Box4, right: &Box4) -> bool {
    (0..4).all(|axis| left[axis][0] <= right[axis][1] && right[axis][0] <= left[axis][1])
}

/// The componentwise midpoints of a `3 x 3` interval matrix.
fn midpoint_matrix3(matrix: &[[Interval; 3]; 3]) -> [[f64; 3]; 3] {
    let mut out = [[0.0_f64; 3]; 3];
    for row in 0..3 {
        for col in 0..3 {
            out[row][col] = iv_mid(matrix[row][col]);
        }
    }
    out
}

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

/// The componentwise midpoints of a `3`-box.
fn midpoint3(domain: &[Interval; 3]) -> [f64; 3] {
    [iv_mid(domain[0]), iv_mid(domain[1]), iv_mid(domain[2])]
}

// ---------------------------------------------------------------------------
// Outward-rounded interval helpers.
// ---------------------------------------------------------------------------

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

fn iv_union(a: Interval, b: Interval) -> Interval {
    [a[0].min(b[0]), a[1].max(b[1])]
}

fn iv_cross(a: [Interval; 3], b: [Interval; 3]) -> [Interval; 3] {
    [
        iv_sub(iv_mul(a[1], b[2]), iv_mul(a[2], b[1])),
        iv_sub(iv_mul(a[2], b[0]), iv_mul(a[0], b[2])),
        iv_sub(iv_mul(a[0], b[1]), iv_mul(a[1], b[0])),
    ]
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

// ---------------------------------------------------------------------------
// TOPO-A12-ROLLE -- the Rolle ladder fold certificate (addendum A12).
//
// The leaf's arc count is certified not by Krawczyk on a deflated system but by
// the polynomial ladder `g_m = L_tau^m g`, `g = d . tau`, `L_tau = tau . grad`
// (A12.1). The composition is symbolic from the pair's coefficient polynomials
// (A12.3); the certificate is one interval enclosure (A12.5). Exhausting the
// operational cap is a typed ROUTING fall-through, never a degeneracy
// certificate (A12.4); the exact multiplicity cap `M` is not operationally
// reachable.
// ---------------------------------------------------------------------------

/// TOPO-A12-ROLLE: the operational rung cap `A12_M_MAX`. A COST cap bounded by
/// the A12.4 overestimation crossover; it is not the soundness dichotomy.
pub const A12_M_MAX: u32 = 4;

/// TOPO-A12-ROLLE: the coefficient-count budget above which a composition rung
/// is refused (a typed fall-through) rather than evaluated, so a pair with an
/// unbounded polynomial representation can never hang the ladder.
pub const A12_COEFFICIENT_BUDGET: usize = 4_000_000;

/// TOPO-A12-ROLLE: a dense four-variate polynomial on the monomial basis, the
/// carrier of the A12.3 composition `g_m`. `dims` are the per-axis coefficient
/// counts, so the per-axis degree of variable `j` is `dims[j] - 1`; the total
/// coefficient count is the addendum's `N_m`.
#[derive(Debug, Clone, PartialEq)]
pub struct Poly4 {
    dims: [usize; 4],
    coeffs: Vec<f64>,
}

impl Poly4 {
    /// The zero polynomial with the given per-axis coefficient counts.
    pub fn zero(dims: [usize; 4]) -> Poly4 {
        let count = dims.iter().product::<usize>().max(1);
        Poly4 {
            dims,
            coeffs: vec![0.0; count],
        }
    }

    /// The constant polynomial `value`.
    pub fn constant(value: f64) -> Poly4 {
        let mut poly = Poly4::zero([1, 1, 1, 1]);
        poly.coeffs[0] = value;
        poly
    }

    /// The single monomial `value * prod_j x_j^exp_j`.
    pub fn monomial(exp: [usize; 4], value: f64) -> Poly4 {
        let dims = [exp[0] + 1, exp[1] + 1, exp[2] + 1, exp[3] + 1];
        let mut poly = Poly4::zero(dims);
        let index = poly.index(exp);
        poly.coeffs[index] = value;
        poly
    }

    /// The per-axis coefficient counts (`degree_j = dims[j] - 1`).
    pub fn dims(&self) -> [usize; 4] {
        self.dims
    }

    /// The total number of coefficients (the A12.3 `N_m` grid sizing).
    pub fn coefficient_count(&self) -> usize {
        self.coeffs.len()
    }

    /// The coefficient of one monomial exponent (0 outside the grid).
    pub fn coefficient(&self, exp: [usize; 4]) -> f64 {
        if (0..4).any(|axis| exp[axis] >= self.dims[axis]) {
            return 0.0;
        }
        self.coeffs[self.index(exp)]
    }

    /// Whether every coefficient is exactly zero.
    pub fn is_zero(&self) -> bool {
        self.coeffs.iter().all(|value| *value == 0.0)
    }

    fn index(&self, exp: [usize; 4]) -> usize {
        ((exp[0] * self.dims[1] + exp[1]) * self.dims[2] + exp[2]) * self.dims[3] + exp[3]
    }

    fn exponent(&self, mut index: usize) -> [usize; 4] {
        let e3 = index % self.dims[3];
        index /= self.dims[3];
        let e2 = index % self.dims[2];
        index /= self.dims[2];
        let e1 = index % self.dims[1];
        let e0 = index / self.dims[1];
        [e0, e1, e2, e3]
    }

    fn promote(&self, dims: [usize; 4]) -> Poly4 {
        let mut out = Poly4::zero(dims);
        for index in 0..self.coeffs.len() {
            let exp = self.exponent(index);
            let slot = out.index(exp);
            out.coeffs[slot] = self.coeffs[index];
        }
        out
    }

    fn union_dims(a: [usize; 4], b: [usize; 4]) -> [usize; 4] {
        [
            a[0].max(b[0]),
            a[1].max(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ]
    }

    /// The polynomial sum (the grid is the componentwise union).
    pub fn add(&self, other: &Poly4) -> Poly4 {
        let dims = Poly4::union_dims(self.dims, other.dims);
        let left = self.promote(dims);
        let right = other.promote(dims);
        let coeffs = left
            .coeffs
            .iter()
            .zip(right.coeffs.iter())
            .map(|(a, b)| a + b)
            .collect();
        Poly4 { dims, coeffs }
    }

    /// The polynomial difference.
    pub fn sub(&self, other: &Poly4) -> Poly4 {
        let dims = Poly4::union_dims(self.dims, other.dims);
        let left = self.promote(dims);
        let right = other.promote(dims);
        let coeffs = left
            .coeffs
            .iter()
            .zip(right.coeffs.iter())
            .map(|(a, b)| a - b)
            .collect();
        Poly4 { dims, coeffs }
    }

    /// The scalar multiple.
    pub fn scale(&self, factor: f64) -> Poly4 {
        Poly4 {
            dims: self.dims,
            coeffs: self.coeffs.iter().map(|value| value * factor).collect(),
        }
    }

    /// The polynomial product (dense convolution over the nonzero coefficients).
    pub fn mul(&self, other: &Poly4) -> Poly4 {
        let dims = [
            self.dims[0] + other.dims[0] - 1,
            self.dims[1] + other.dims[1] - 1,
            self.dims[2] + other.dims[2] - 1,
            self.dims[3] + other.dims[3] - 1,
        ];
        let mut out = Poly4::zero(dims);
        for i in 0..self.coeffs.len() {
            let a = self.coeffs[i];
            if a == 0.0 {
                continue;
            }
            let ea = self.exponent(i);
            for j in 0..other.coeffs.len() {
                let b = other.coeffs[j];
                if b == 0.0 {
                    continue;
                }
                let eb = other.exponent(j);
                let exp = [ea[0] + eb[0], ea[1] + eb[1], ea[2] + eb[2], ea[3] + eb[3]];
                let slot = out.index(exp);
                out.coeffs[slot] += a * b;
            }
        }
        out
    }

    /// The formal partial derivative `d / d x_axis`.
    pub fn partial(&self, axis: usize) -> Poly4 {
        if self.dims[axis] <= 1 {
            return Poly4::constant(0.0);
        }
        let mut dims = self.dims;
        dims[axis] -= 1;
        let mut out = Poly4::zero(dims);
        for index in 0..self.coeffs.len() {
            let value = self.coeffs[index];
            if value == 0.0 {
                continue;
            }
            let mut exp = self.exponent(index);
            if exp[axis] == 0 {
                continue;
            }
            let factor = exp[axis] as f64;
            exp[axis] -= 1;
            let slot = out.index(exp);
            out.coeffs[slot] += factor * value;
        }
        out
    }

    /// The point evaluation (float; the proposal-grade route).
    pub fn eval_point(&self, point: &Point4) -> f64 {
        let mut acc = 0.0_f64;
        for index in 0..self.coeffs.len() {
            let value = self.coeffs[index];
            if value == 0.0 {
                continue;
            }
            let exp = self.exponent(index);
            let mut term = value;
            for axis in 0..4 {
                for _ in 0..exp[axis] {
                    term *= point[axis];
                }
            }
            acc += term;
        }
        acc
    }

    /// The outward-rounded interval enclosure over `box_` (the A12.5 device).
    pub fn eval_interval(&self, box_: &Box4) -> Interval {
        let mut acc = degenerate(0.0);
        for index in 0..self.coeffs.len() {
            let value = self.coeffs[index];
            if value == 0.0 {
                continue;
            }
            let exp = self.exponent(index);
            let mut term = degenerate(value);
            for axis in 0..4 {
                for _ in 0..exp[axis] {
                    term = iv_mul(term, box_[axis]);
                }
            }
            acc = iv_add(acc, term);
        }
        acc
    }
}

/// TOPO-A12-ROLLE: the polynomial `3 x 3` determinant.
fn poly_det3(matrix: &[[Poly4; 3]; 3]) -> Poly4 {
    let m0 = matrix[1][1]
        .mul(&matrix[2][2])
        .sub(&matrix[1][2].mul(&matrix[2][1]));
    let m1 = matrix[1][0]
        .mul(&matrix[2][2])
        .sub(&matrix[1][2].mul(&matrix[2][0]));
    let m2 = matrix[1][0]
        .mul(&matrix[2][1])
        .sub(&matrix[1][1].mul(&matrix[2][0]));
    matrix[0][0]
        .mul(&m0)
        .sub(&matrix[0][1].mul(&m1))
        .add(&matrix[0][2].mul(&m2))
}

/// TOPO-A12-ROLLE (A12.3): the cofactor-tangent polynomials `tau_k` of the
/// residual map `F`: the signed `3 x 3` minors of the polynomial Jacobian.
pub fn a12_cofactor_polynomials(f: &[Poly4; 3]) -> [Poly4; 4] {
    let jacobian: [[Poly4; 4]; 3] =
        std::array::from_fn(|row| std::array::from_fn(|axis| f[row].partial(axis)));
    let mut tau: [Poly4; 4] = std::array::from_fn(|_| Poly4::constant(0.0));
    for axis in 0..4 {
        let retained: Vec<usize> = (0..4).filter(|&candidate| candidate != axis).collect();
        let minor: [[Poly4; 3]; 3] = std::array::from_fn(|row| {
            std::array::from_fn(|col| jacobian[row][retained[col]].clone())
        });
        let determinant = poly_det3(&minor);
        tau[axis] = if axis % 2 == 0 {
            determinant
        } else {
            determinant.scale(-1.0)
        };
    }
    tau
}

/// TOPO-A12-ROLLE (A12.1): the pair `(g_0, tau)`, `g_0 = d . tau`. `None` when
/// the adapter owns no polynomial residual representation.
pub fn a12_rolle_polynomials<P: CharacteristicPair>(
    pair: &P,
    direction: [f64; 4],
) -> Option<(Poly4, [Poly4; 4])> {
    let residual = pair.polynomial_residual()?;
    let tau = a12_cofactor_polynomials(&residual);
    let mut g = Poly4::constant(0.0);
    for axis in 0..4 {
        if direction[axis] != 0.0 {
            g = g.add(&tau[axis].scale(direction[axis]));
        }
    }
    Some((g, tau))
}

/// TOPO-A12-ROLLE (A12.1): one application of the Lie operator
/// `L_tau = tau . grad` to a polynomial.
fn a12_lie(poly: &Poly4, tau: &[Poly4; 4]) -> Poly4 {
    let mut out = Poly4::constant(0.0);
    for axis in 0..4 {
        let partial = poly.partial(axis);
        if partial.is_zero() {
            continue;
        }
        out = out.add(&tau[axis].mul(&partial));
    }
    out
}

/// TOPO-A12-ROLLE (A12.3): the composed polynomial `g_m = L_tau^m g`,
/// `g = d . tau`. `None` when the pair owns no polynomial residual or the
/// composition exceeds [`A12_COEFFICIENT_BUDGET`] (typed, never a hang).
pub fn a12_g_m<P: CharacteristicPair>(pair: &P, direction: [f64; 4], m: u32) -> Option<Poly4> {
    let (mut g, tau) = a12_rolle_polynomials(pair, direction)?;
    for _ in 0..m {
        g = a12_lie(&g, &tau);
        if g.coefficient_count() > A12_COEFFICIENT_BUDGET {
            return None;
        }
    }
    Some(g)
}

/// TOPO-A12-ROLLE: the cofactor tangent `tau(p)` at a point (the float point
/// minors route), the field whose flow is the contact curve. Exposed for the
/// A12 composition oracle.
pub fn cofactor_tangent_point<P: CharacteristicPair>(pair: &P, point: Point4) -> [f64; 4] {
    let jacobian = point_jacobian(pair, point);
    tau_star_point(&jacobian)
}

// ---------------------------------------------------------------------------
// TOPO-ATLAS-COMPOSE-1 -- the per-pair certified-arc arming gate (Corollary
// 18.1 through Theorem 8, conservative by Theorem 19).
//
// The landed A3 arc machinery certifies a regular graph through a contact box.
// This gate composes it with the A4W transverse-split schedule: it certifies a
// regular arc box over each supplied contact domain, stitches the certified
// segments with `continue_arcs`, and exposes the source-plane tangent direction
// of the certified chain. The caller arms that direction through
// `arm_certified_arc_direction` (`bd_bridge::membership::set_gate_arc_direction`);
// when no arc certifies the gate returns `None` and the landed isotropic
// schedule is untouched. The gate decides refinement geometry only, never a
// bracket, a verdict or an acceptance (Theorem 19).
// ---------------------------------------------------------------------------

/// TOPO-ATLAS-COMPOSE-1: the source-plane tangent direction `(du, dv)` of a
/// certified regular arc (the `(u, v)` components of the cofactor tangent at
/// the arc's certified seed, normalized). `None` when the parameter-plane
/// component degenerates (the arc runs entirely in `s`/`t`), so a caller never
/// arms a zero direction.
pub fn arc_plane_direction<P: CharacteristicPair>(pair: &P, arc: &RegularArc) -> Option<[f64; 2]> {
    let tau = cofactor_tangent_point(pair, arc.seed);
    let norm = (tau[0] * tau[0] + tau[1] * tau[1]).sqrt();
    if norm > 0.0 && norm.is_finite() {
        Some([tau[0] / norm, tau[1] / norm])
    } else {
        None
    }
}

/// TOPO-ATLAS-COMPOSE-1: the per-pair certified-arc arming gate. Over the
/// supplied contact domains (absolute pair boxes in `(u, v, s, t)` order),
/// certifies a regular arc box per domain (Theorem 8), stitches the certified
/// segments into one chain (`continue_arcs`, Theorem 17), and returns the
/// parameter-plane direction of the first certified segment. A domain whose
/// graph form does not close contributes no arc and no assertion; when no
/// domain certifies -- or the certified segments do not continue -- the gate
/// returns `None` (the landed isotropic schedule then stands, Cor 18.1 /
/// Theorem 19).
pub fn certified_arc_direction_from_domains<P: CharacteristicPair>(
    pair: &P,
    domains: &[Box4],
) -> Option<[f64; 2]> {
    let mut arcs = Vec::new();
    for domain in domains {
        if let Ok(arc) = certify_regular_arc(pair, domain) {
            arcs.push(arc);
        }
    }
    if arcs.is_empty() {
        return None;
    }
    let chain = continue_arcs(&arcs).ok()?;
    chain
        .arcs
        .first()
        .and_then(|arc| arc_plane_direction(pair, arc))
}

/// TOPO-A12-ROLLE: a certified Rolle ladder verdict at one leaf.
#[derive(Debug, Clone, PartialEq)]
pub struct RolleCertificate {
    /// The first rung whose enclosure excluded zero.
    pub rung: u32,
    /// The certified arc count `k` (`2k` boundary crossings).
    pub arcs: usize,
    /// The direction `d` of the certificate.
    pub direction: [f64; 4],
    /// The excluding enclosure of `g_rung`.
    pub value: Interval,
}

/// TOPO-A12-ROLLE: the typed fall-through record of an exhausted ladder. It is
/// routing evidence, never a degeneracy certificate.
#[derive(Debug, Clone, PartialEq)]
pub struct RolleRecord {
    /// The rungs attempted.
    pub attempts: u32,
    /// The operational cap that was exhausted.
    pub cap: u32,
    /// The direction `d` of the attempts.
    pub direction: [f64; 4],
}

/// TOPO-A12-ROLLE (A12.1/A12.4): the typed outcome of the ladder at one leaf.
#[derive(Debug, Clone, PartialEq)]
pub enum RolleOutcome {
    /// `[g_m] not-ni 0` at rung `m`: `k` arcs certified (A12.1).
    Certified(RolleCertificate),
    /// Every rung up to the cap failed: the typed routing fall-through.
    Exhausted(RolleRecord),
    /// No certified crossing pairing / no polynomial residual representation.
    NotApplicable,
}

/// TOPO-A12-ROLLE (A12.1): the ladder core. `crossings` is the number of
/// certified transversal crossings at the leaf boundary (the G1 store), so the
/// arc count is `crossings / 2`. Each rung costs one polynomial composition and
/// one interval enclosure; the first excluding rung certifies, and an exhausted
/// ladder is the typed [`RolleOutcome::Exhausted`].
pub fn a12_rolle_ladder<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    crossings: usize,
    direction: [f64; 4],
    cap: u32,
) -> RolleOutcome {
    if crossings % 2 != 0 {
        return RolleOutcome::NotApplicable;
    }
    let arcs = crossings / 2;
    let Some((mut g, tau)) = a12_rolle_polynomials(pair, direction) else {
        return RolleOutcome::NotApplicable;
    };
    for rung in 1..=cap {
        g = a12_lie(&g, &tau);
        if g.coefficient_count() > A12_COEFFICIENT_BUDGET {
            return RolleOutcome::Exhausted(RolleRecord {
                attempts: rung,
                cap,
                direction,
            });
        }
        let value = g.eval_interval(cell);
        if !iv_contains_zero(value) {
            return RolleOutcome::Certified(RolleCertificate {
                rung,
                arcs,
                direction,
                value,
            });
        }
    }
    RolleOutcome::Exhausted(RolleRecord {
        attempts: cap,
        cap,
        direction,
    })
}

/// TOPO-A12-ROLLE: the ladder census (`rolle_ladder` counters). Append-only
/// field order; it is folded into the gate record by the caller, never edited
/// in place.
#[derive(Debug, Clone, PartialEq)]
pub struct RolleLadderCensus {
    /// The operational cap in force.
    pub cap: u32,
    /// The leaves the ladder was attempted on.
    pub leaves_attempted: usize,
    /// The leaves certified at rung 1.
    pub rung_1_certified: usize,
    /// The leaves certified at rung 2.
    pub rung_2_certified: usize,
    /// The leaves certified at rung 3.
    pub rung_3_certified: usize,
    /// The leaves certified at rung 4.
    pub rung_4_certified: usize,
    /// The total certified arcs.
    pub certified_arcs: usize,
    /// The certified-empty records (`k = 0`).
    pub certified_empty: usize,
    /// The typed fall-throughs (every rung to the cap failed).
    pub fallthroughs: usize,
    /// The not-applicable records (no crossing pairing / no polynomial).
    pub not_applicable: usize,
    /// The deepest certifying rung observed.
    pub max_rung: u32,
}

impl Default for RolleLadderCensus {
    fn default() -> Self {
        RolleLadderCensus {
            cap: A12_M_MAX,
            leaves_attempted: 0,
            rung_1_certified: 0,
            rung_2_certified: 0,
            rung_3_certified: 0,
            rung_4_certified: 0,
            certified_arcs: 0,
            certified_empty: 0,
            fallthroughs: 0,
            not_applicable: 0,
            max_rung: 0,
        }
    }
}

impl RolleLadderCensus {
    /// Fold one ladder outcome into the census.
    pub fn observe(&mut self, outcome: &RolleOutcome) {
        self.leaves_attempted += 1;
        match outcome {
            RolleOutcome::Certified(certificate) => {
                self.certified_arcs += certificate.arcs;
                if certificate.arcs == 0 {
                    self.certified_empty += 1;
                }
                match certificate.rung {
                    1 => self.rung_1_certified += 1,
                    2 => self.rung_2_certified += 1,
                    3 => self.rung_3_certified += 1,
                    _ => self.rung_4_certified += 1,
                }
                self.max_rung = self.max_rung.max(certificate.rung);
            }
            RolleOutcome::Exhausted(_) => self.fallthroughs += 1,
            RolleOutcome::NotApplicable => self.not_applicable += 1,
        }
    }

    /// Fold another census in (counter-additive).
    pub fn merge(&mut self, other: &RolleLadderCensus) {
        self.leaves_attempted += other.leaves_attempted;
        self.rung_1_certified += other.rung_1_certified;
        self.rung_2_certified += other.rung_2_certified;
        self.rung_3_certified += other.rung_3_certified;
        self.rung_4_certified += other.rung_4_certified;
        self.certified_arcs += other.certified_arcs;
        self.certified_empty += other.certified_empty;
        self.fallthroughs += other.fallthroughs;
        self.not_applicable += other.not_applicable;
        self.max_rung = self.max_rung.max(other.max_rung);
    }
}

/// TOPO-A12-ROLLE (A12.6): the Lipschitz bound `L_m = sum_k sup_X |d_k g_m|`.
pub fn a12_lipschitz_bound(poly: &Poly4, cell: &Box4) -> f64 {
    let mut bound = 0.0_f64;
    for axis in 0..4 {
        let enclosure = poly.partial(axis).eval_interval(cell);
        bound += enclosure[0].abs().max(enclosure[1].abs());
    }
    bound
}

/// TOPO-A12-ROLLE (A12.6): the least `|g_m|` over the box (`0` when the
/// enclosure straddles zero).
pub fn a12_min_abs(poly: &Poly4, cell: &Box4) -> f64 {
    let enclosure = poly.eval_interval(cell);
    if iv_contains_zero(enclosure) {
        0.0
    } else {
        enclosure[0].abs().min(enclosure[1].abs())
    }
}

/// TOPO-A12-ROLLE (A12.6): the predicted certification depth at a KNOWN root
/// `p*`, `ceil(log2(w0 * L_m / |g_m(p*)|))`. `None` when `g_m(p*) = 0` (the
/// prediction is undefined on that rung).
pub fn a12_predicted_depth_at<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    direction: [f64; 4],
    m: u32,
    root: Point4,
) -> Option<u32> {
    let poly = a12_g_m(pair, direction, m)?;
    let value = poly.eval_point(&root).abs();
    if value <= 0.0 {
        return None;
    }
    let width = (0..4)
        .map(|axis| cell[axis][1] - cell[axis][0])
        .fold(0.0_f64, f64::max);
    let lipschitz = a12_lipschitz_bound(&poly, cell);
    let ratio = width * lipschitz / value;
    if ratio <= 0.0 {
        return Some(0);
    }
    Some(ratio.log2().ceil().max(0.0) as u32)
}

/// TOPO-A12-ROLLE (A12.6): the actual dyadic certification depth of rung `m`
/// from `cell`, descending into the child that contains `root`, until
/// `0 not-in [g_m]`; `None` after `max_depth`.
pub fn a12_certification_depth<P: CharacteristicPair>(
    pair: &P,
    cell: &Box4,
    direction: [f64; 4],
    m: u32,
    root: Point4,
    max_depth: u32,
) -> Option<u32> {
    let poly = a12_g_m(pair, direction, m)?;
    a12_certify_depth_of(&poly, cell, &root, max_depth)
}

/// A12.6: the child of `cell` containing `root` after one level that halves
/// EVERY axis (the addendum's dyadic level, so the level count is `k_m`).
fn a12_child_containing(cell: &Box4, root: &Point4) -> Box4 {
    let mut child = *cell;
    for axis in 0..4 {
        let midpoint = iv_mid(cell[axis]);
        child[axis] = if root[axis] <= midpoint {
            [cell[axis][0], midpoint]
        } else {
            [midpoint, cell[axis][1]]
        };
    }
    child
}

fn a12_certify_depth_of(poly: &Poly4, cell: &Box4, root: &Point4, remaining: u32) -> Option<u32> {
    if !iv_contains_zero(poly.eval_interval(cell)) {
        return Some(0);
    }
    if remaining == 0 {
        return None;
    }
    let child = a12_child_containing(cell, root);
    Some(1 + a12_certify_depth_of(poly, &child, root, remaining - 1)?)
}

// ---------------------------------------------------------------------------
// TOPO-ATLAS-A3 -- certified regular arc boxes (contact-atlas Parts IV-VI,
// Theorems 7-9, Cor 8.1 and 9.1).
//
// The pair contact system is `F(u,v,s,t) = P_p(u,v) - P_q(s,t) : R^4 -> R^3`.
// Choose the marching coordinate `tau = t` and split the four parameters as
// `x = (u, v, s)`, `tau = t`; write the contact equations as `F(x, tau) = 0`,
// three equations in the three unknowns `x`, parameterized by `tau`. Over a
// parameter box `X = Y x T` the parametric Krawczyk operator is
//
// ```text
// K(Y,T) = y0 - C F(y0,T) + (I - C D_xF(Y,T))(Y - y0)     (Theorem 8, 8.2)
// ```
//
// with `y0` the graph-box midpoint and `C` a nonsingular preconditioner. When
// `K(Y,T) subset int Y`, Theorem 8 certifies that for EVERY `tau in T` there is
// exactly one `x = phi(tau) in Y` with `F(x,tau) = 0`, and `phi` is a continuous
// graph `T -> Y`. A box carrying the verified inclusion is a certified regular
// arc box (Definition 3).
//
// Corollary 8.1 (no branching): a certified regular arc box contains exactly one
// intersection strand -- no branch point, no second strand, no isolated point.
// The assertion is the inclusion itself, exposed as [`RegularArc::no_branching`].
//
// This section is additive and inert (Theorem 19 composition): it produces a
// certificate or a typed refusal, and never changes a landed verdict. Leaves
// whose graph form does not close keep the landed characteristic-seed verdicts
// unchanged. The run-level census reports `arc_boxes`,
// `arc_continuation_steps` and `arrangement_faces_certified` (the packet's
// falsifier counters).
// ---------------------------------------------------------------------------

/// TOPO-ATLAS-A3: the canonical marching coordinate `tau = t` (the packet's
/// pre-decided split `x = (u, v, s)`, `tau = t`).
pub const ARC_TAU_T: usize = 3;

/// TOPO-ATLAS-A3: a certified regular arc box (Definition 3): a parameter box
/// `domain = Y x T` whose parametric Krawczyk image `image` is strictly interior
/// to its graph box `graph`.
///
/// The certificate is `(domain, tau, C, image)` together with the verified
/// inclusion; `zero-strict-interior` is [`RegularArc::no_branching`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RegularArc {
    /// The full parameter box `X = Y x T`.
    pub domain: Box4,
    /// The marching coordinate (`0..3` names `u, v, s, t`).
    pub tau: usize,
    /// The three graph coordinates, in ascending axis order.
    pub graph_axes: [usize; 3],
    /// The graph box `Y`: the graph-coordinate axes of `domain`.
    pub graph: [Interval; 3],
    /// The parametric Krawczyk image `K(Y,T)`.
    pub image: [Interval; 3],
    /// The certified determinant margin of the graph Jacobian (the distance of
    /// the interval `D_xF` minor determinant from zero; `0.0` when it straddles).
    pub minor_margin: f64,
    /// The graph-box midpoint `y0` (the Krawczyk base point).
    pub seed: Point4,
}

impl RegularArc {
    /// The marching interval `T`.
    pub fn tau_interval(&self) -> Interval {
        self.domain[self.tau]
    }

    /// Corollary 8.1: whether the certificate proves exactly one strand (the
    /// Krawczyk image strictly interior to the graph box). By construction true
    /// of every `RegularArc`; false only for a hand-built malformed record.
    pub fn no_branching(&self) -> bool {
        krawczyk_certifies(&self.image, &self.graph)
    }

    /// The certified interval of coordinate `axis` over the arc: the exact
    /// marching interval on `tau`, the certified Krawczyk graph interval
    /// otherwise.
    pub fn graph_interval(&self, axis: usize) -> Interval {
        for (slot, &candidate) in self.graph_axes.iter().enumerate() {
            if candidate == axis {
                return self.graph[slot];
            }
        }
        self.domain[axis]
    }
}

/// TOPO-ATLAS-A3: why a regular arc box could not be certified.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArcRefusal {
    /// No Krawczyk inclusion certificate exists for this parameter box: the
    /// midpoint graph Jacobian is singular, or the containment `K(Y,T) subset
    /// int Y` failed.
    NoGraphCertificate,
    /// The arc record is malformed (a non-finite or inverted box, or an out-of-
    /// range marching axis).
    MalformedArc,
}

impl ArcRefusal {
    /// The stable machine slug of this refusal.
    pub fn code(self) -> &'static str {
        match self {
            ArcRefusal::NoGraphCertificate => "no_graph_certificate",
            ArcRefusal::MalformedArc => "malformed_arc",
        }
    }
}

/// Whether a 4-box is finite and ordered on every axis.
fn arc_valid_box(domain: &Box4) -> bool {
    domain
        .iter()
        .all(|axis| axis[0].is_finite() && axis[1].is_finite() && axis[0] <= axis[1])
}

/// The three non-marching axes, in ascending order.
fn arc_graph_axes(tau: usize) -> [usize; 3] {
    let mut axes = [0usize; 3];
    let mut slot = 0usize;
    for axis in 0..4 {
        if axis != tau {
            axes[slot] = axis;
            slot += 1;
        }
    }
    axes
}

/// The distance of the interval graph-Jacobian determinant from zero (`0.0`
/// when the enclosure straddles zero).
fn arc_minor_margin(jacobian: &[[Interval; 3]; 3]) -> f64 {
    let determinant = det3(jacobian);
    if iv_contains_zero(determinant) {
        0.0
    } else {
        determinant[0].abs().min(determinant[1].abs())
    }
}

/// TOPO-ATLAS-A3: certifies a regular arc box over `domain` (Theorem 8) at the
/// canonical marching coordinate `tau = t`.
pub fn certify_regular_arc<P: CharacteristicPair>(
    pair: &P,
    domain: &Box4,
) -> Result<RegularArc, ArcRefusal> {
    certify_regular_arc_with_tau(pair, domain, ARC_TAU_T)
}

/// TOPO-ATLAS-A3: certifies a regular arc box over `domain` at an explicit
/// marching coordinate `tau` (Theorem 8).
///
/// The preconditioner is the landed midpoint-C pattern: the inverse of the graph
/// Jacobian at the box midpoint, with the center term `F(y0, T)` enclosed over
/// the FULL marching interval (the AUD-004-sound center). The interval graph
/// Jacobian supplies the interval remainder `I - C D_xF`. The result is the
/// certified graph, or [`ArcRefusal::NoGraphCertificate`] when no containment
/// closes. No subdivision or retry happens here.
pub fn certify_regular_arc_with_tau<P: CharacteristicPair>(
    pair: &P,
    domain: &Box4,
    tau: usize,
) -> Result<RegularArc, ArcRefusal> {
    if tau >= 4 || !arc_valid_box(domain) {
        return Err(ArcRefusal::MalformedArc);
    }
    let axes = arc_graph_axes(tau);
    let midpoint = box_midpoint(domain);

    // The center term `F(y0, T)`: the graph coordinates fixed at their box
    // midpoint, the marching coordinate left as its full interval.
    let mut center_box = point_box(&midpoint);
    center_box[tau] = domain[tau];
    let center = pair.residual_interval(&center_box);

    // The interval 3x3 graph Jacobian `D_xF` over the whole chart box.
    let jacobian = pair.jacobian(domain);
    let mut graph_jacobian = [[degenerate(0.0); 3]; 3];
    for row in 0..3 {
        for (col, &axis) in axes.iter().enumerate() {
            graph_jacobian[row][col] = jacobian[row][axis];
        }
    }
    let graph = [domain[axes[0]], domain[axes[1]], domain[axes[2]]];

    let image =
        krawczyk3(&center, &graph_jacobian, &graph).ok_or(ArcRefusal::NoGraphCertificate)?;
    if !krawczyk_certifies(&image, &graph) {
        return Err(ArcRefusal::NoGraphCertificate);
    }
    let minor_margin = arc_minor_margin(&graph_jacobian);
    arc_census_mut(|census| {
        census.arc_boxes = census.arc_boxes.saturating_add(1);
    });
    Ok(RegularArc {
        domain: *domain,
        tau,
        graph_axes: axes,
        graph,
        image,
        minor_margin,
        seed: midpoint,
    })
}

/// TOPO-ATLAS-A3: whether two certified regular arc boxes are face-adjacent on
/// the marching axis and agree on the shared face (their certified graph
/// intervals overlap on every graph axis). This is the Theorem 17 continuation
/// precondition: the two graph charts agree on the shared marching value, so the
/// segments stitch into one continuous contact curve.
pub fn arcs_match_face(a: &RegularArc, b: &RegularArc) -> bool {
    if a.tau != b.tau || a.graph_axes != b.graph_axes {
        return false;
    }
    let axis = a.tau;
    let adjacent = a.domain[axis][1] == b.domain[axis][0] || b.domain[axis][1] == a.domain[axis][0];
    if !adjacent {
        return false;
    }
    (0..3).all(|slot| {
        let left = a.graph[slot];
        let right = b.graph[slot];
        left[0] <= right[1] && right[0] <= left[1]
    })
}

/// TOPO-ATLAS-A3: a stitched chain of certified regular arc boxes: the segments
/// in canonical marching order and the number of certified continuation steps.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ArcChain {
    /// The segments, ordered by ascending marching interval lower bound.
    pub arcs: Vec<RegularArc>,
    /// The certified continuation steps (joins between adjacent segments).
    pub continuation_steps: usize,
}

/// TOPO-ATLAS-A3: stitches certified regular arc boxes into one chain (Theorem
/// 17's continuation). The segments are ordered canonically by marching
/// interval; every consecutive pair must be face-adjacent with matching
/// certified graph intervals ([`arcs_match_face`]), otherwise the continuation
/// refuses. Each admitted join is charged to `arc_continuation_steps`.
pub fn continue_arcs(arcs: &[RegularArc]) -> Result<ArcChain, ArcRefusal> {
    if arcs.is_empty() {
        return Err(ArcRefusal::MalformedArc);
    }
    let mut order: Vec<usize> = (0..arcs.len()).collect();
    order.sort_by(|&left, &right| {
        let a = arcs[left].domain[arcs[left].tau][0];
        let b = arcs[right].domain[arcs[right].tau][0];
        a.total_cmp(&b).then_with(|| left.cmp(&right))
    });
    let mut steps = 0usize;
    for window in order.windows(2) {
        if !arcs_match_face(&arcs[window[0]], &arcs[window[1]]) {
            return Err(ArcRefusal::NoGraphCertificate);
        }
        steps += 1;
    }
    let ordered: Vec<RegularArc> = order.into_iter().map(|index| arcs[index].clone()).collect();
    arc_census_mut(|census| {
        census.arc_continuation_steps = census.arc_continuation_steps.saturating_add(steps as u64);
    });
    Ok(ArcChain {
        arcs: ordered,
        continuation_steps: steps,
    })
}

/// TOPO-ATLAS-A3: the run-level certified-arc census. Every key is an exact
/// counter, emitted on its own `arc_atlas_diag` line (LOOK_TRACE only) so the
/// landed census key spaces are untouched.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct ArcAtlasCensus {
    /// Certified regular arc boxes produced (Theorem 8 inclusions).
    pub arc_boxes: u64,
    /// Certified continuation steps (admitted joins between adjacent arc boxes).
    pub arc_continuation_steps: u64,
    /// Bounded arrangement faces certified by the projected-arc arrangement.
    pub arrangement_faces_certified: u64,
}

thread_local! {
    /// TOPO-ATLAS-A3: the run-level certified-arc accumulators.
    static ARC_ATLAS: RefCell<ArcAtlasCensus> = const { RefCell::new(ArcAtlasCensus {
        arc_boxes: 0,
        arc_continuation_steps: 0,
        arrangement_faces_certified: 0,
    }) };
}

/// TOPO-ATLAS-A3: resets the run-level certified-arc census.
pub fn reset_arc_atlas_census() {
    ARC_ATLAS.with(|cell| *cell.borrow_mut() = ArcAtlasCensus::default());
}

/// TOPO-ATLAS-A3: the current run's certified-arc census.
pub fn arc_atlas_census() -> ArcAtlasCensus {
    ARC_ATLAS.with(|cell| cell.borrow().clone())
}

/// TOPO-ATLAS-A3: read-modify-write one certified-arc accumulator.
fn arc_census_mut<F: FnOnce(&mut ArcAtlasCensus)>(f: F) {
    ARC_ATLAS.with(|cell| f(&mut cell.borrow_mut()));
}

/// TOPO-ATLAS-A3: charges a certified projected-arrangement face count. The
/// projected arrangement (`arrangement::certify_arc_arrangement`) produces the
/// count; the census lives here so the `arc_atlas_diag` line is single-sourced.
pub fn record_arrangement_faces_certified(faces: u64) {
    arc_census_mut(|census| {
        census.arrangement_faces_certified =
            census.arrangement_faces_certified.saturating_add(faces);
    });
}

/// TOPO-ATLAS-A3: renders the certified-arc census as the `arc_atlas_diag ...`
/// trace body.
pub fn format_arc_atlas_diag(census: &ArcAtlasCensus) -> String {
    format!(
        "arc_atlas_diag arc_boxes={} arc_continuation_steps={} arrangement_faces_certified={}",
        census.arc_boxes, census.arc_continuation_steps, census.arrangement_faces_certified,
    )
}
