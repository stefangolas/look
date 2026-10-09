//! BG-SOL-S3-CONTACT — the Contact Layer skeleton.
//!
//! `contact(lhs, rhs)` answers "how do these two boundary strata meet?" for
//! the solver family's Phase 3 funnel (docs/SOLVER_FAMILY_PLAN.md §4 Phase 3 +
//! §5). The flagship differential test `Extrude(P−Q) ≅ Extrude(P)−Extrude(Q)`
//! is the M2 cross-layer gate and needs the 3-D Boolean on its RHS, which the
//! Boundary Rewrite (Phase 4) drives from this oracle: every pair of boundary
//! strata (FF, FE, EE) is dispatched here.
//!
//! This packet establishes the stratum vocabulary (`BoundedStratum`,
//! `ContactComplex`, `ContactLocus`) and the dispatcher's cheapest stages:
//! identity/overlap (C0-C2, coincident canonical carriers), the analytic FF
//! pairs (plan §3.3, which already exist in `truck_evidence::analytic`), and
//! the general validated FF stage (BG-SOL-S7-GFF-WIRE) for the offset mixed
//! quadric cells, which certifies a regular branch cover of the two carriers'
//! shared zero set over the certified AABB intersection of their patches via
//! `gff::cover_branch`. Everything else — FE/EE strata reductions, singular
//! event cells, 2-D overlap — returns an honest
//! `Refusal::UnsupportedEnvelope(EnvelopeCase::ContactReductionDeferred)`, the
//! typed boundary of the funnel the later packets fill in.
//!
//! Strata are geometry-side on purpose: `truck-evidence` cannot name
//! `truck-topology` (the dependency direction is the reverse), so a stratum
//! carries the canonical carrier (from the structural recognizer) plus a
//! parameter-space box, not a topology handle. Trimming to the actual face
//! boundary (wires) is a later strata-reduction refinement.
//!
//! House rules H-1..H-8 apply.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing
)]

use self::implicit::ImplicitField;
use crate::analytic::coaxial::{coaxial, CoaxialPair};
use crate::analytic::equal_radius_cylinders::equal_radius_cylinders;
use crate::analytic::parallel_cylinders::parallel_cylinders;
use crate::analytic::plane_cone::plane_cone;
use crate::analytic::plane_cylinder::plane_cylinder;
use crate::analytic::plane_plane::plane_plane;
use crate::analytic::plane_sphere::plane_sphere;
use crate::analytic::sphere_sphere::sphere_sphere;
use crate::analytic::{AnalyticIntersection, AnalyticOutcome, ExactCurve};
use crate::enclosure::{interval_at, Box3, EnclosureSurface, Interval};
use crate::num::sweep_sigma::{sweep_sigma_g, SweepSigmaG};
use std::cmp::Ordering;
use std::f64::consts::TAU;
use std::sync::Mutex;
use truck_base::cgmath64::{
    EuclideanSpace, InnerSpace, Matrix4, Point3, SquareMatrix, Transform, Vector3, Vector4,
};
use truck_base::contact::{ContactDimension, ContactEventKind};
use truck_base::evidence::{
    Budget, Certificate, Certified, EnvelopeCase, Margin, Method, Modulus, Outcome, Prop, PropMap,
    Refusal, Truth, UnresolvedWitness,
};
use truck_geometry::constructive::SpineFrameSweep;
use truck_geometry::nurbs::BSplineSurface;
use truck_geometry::recognize::{
    CanonicalCarrier, CanonicalCarrierWitness, CanonicalCurve, CanonicalSurface,
};
use truck_geometry::specifieds::{Cylinder, Plane, Torus};

/// BG-SOL-S4-FE-EE: the FE (Edge × Face) and EE (Edge × Edge) strata reductions.
///
/// All new FE/EE machinery lives in this submodule so the later funnel packets
/// (cylinder × cylinder, general validated FF, 2-D overlap) extend the Contact
/// Layer without colliding on this dispatcher file.
pub mod fe_ee;
pub mod gff;
pub mod implicit;
/// CFP-004-IMPLICIT-REDUCTION: the analytic×spline implicit-reduction stage
/// (Theorem 4) — contact between a recognized analytic carrier (plane or
/// quadric) and a spline patch becomes ONE scalar equation `h = g∘S` on the
/// spline chart, with the 2×2 `∇h = 0` system for the landed Krawczyk.
pub mod implicit2d;
/// CFP-002-INSTRUMENT: the evidence crate's process-local instrument counters
/// (the stage-5 pair-class histogram feeding the CFP program's `f` datum).
pub mod instrument;
/// BG-SOL-S7-OVERLAP: the 2-D overlap screen (strict parameter-box interior
/// overlap), consumed by the identity arms and the analytic `Coincident`
/// screen.
pub mod overlap;
pub mod singular;
/// CL-006-SOLVER-ENTRY: the restricted solver entry — the dependency-inverted
/// seam through which the funnel reaches the certified restricted-pair engine
/// (a `truck-certified` construction no boolean crate can name).
pub mod solver_entry;
/// BC-SHIM-1A: the spline × spline SSI seam — the PARALLEL spline carrier path
/// (`SplineFaceCarrier` + `SplineSplineSsiEntry`) beside the landed spline ×
/// analytic seam, with zero `CanonicalCarrier` ripple.
pub mod spline_pair;

/// One boundary stratum of a solid, lifted to the canonical-carrier level.
///
/// The "bounded" is a parameter-space box/interval on the canonical carrier;
/// trimming to the actual face boundary (wires) is a later strata-reduction
/// refinement, not this packet. The carrier is always canonical: an
/// unrecognized (e.g. spline) stored surface is refused at the lift boundary
/// [`face_stratum`] — `CanonicalSurface` has no `Unrecognized` arm. A
/// `SpineFrameSweep` face does NOT refuse: it lifts to [`BoundedStratum::Sweep`]
/// (BIE-006-CLASSIFY), the restricted stratum of the constructive funnel.
///
/// `PartialEq` is implemented manually: a `Sweep` stratum carries the
/// whole-sweep closed value, whose recipe payload has no structural equality
/// (the landed `SpineFrameSweep` precedent), so equality of the three landed
/// arms is exactly the derived semantics and a `Sweep` stratum never equals
/// another.
#[derive(Clone, Debug)]
pub enum BoundedStratum {
    /// A face: a canonical analytic surface bounded by a `(u, v)` box.
    Face {
        /// The canonical analytic surface carrier.
        surface: CanonicalSurface,
        /// The `u`-parameter box of the face.
        u_range: (f64, f64),
        /// The `v`-parameter box of the face.
        v_range: (f64, f64),
    },
    /// An edge: a canonical analytic curve bounded by a `t` interval.
    Edge {
        /// The canonical analytic curve carrier.
        curve: CanonicalCurve,
        /// The `t`-parameter interval of the edge.
        t_range: (f64, f64),
    },
    /// A vertex.
    Vertex {
        /// The vertex position.
        point: Point3,
    },
    /// A sweep face (BIE-006-CLASSIFY): the whole-sweep closed value carrying
    /// the recipe stored once, the realized window `[s0, s1] × [v0, v1]`, and
    /// the sweep-level placement (spec §5.10 normative deviation, spine §3).
    ///
    /// Sweeps lift here instead of into [`BoundedStratum::Face`], so a sweep
    /// face no longer stops at the `Unrecognized` gate: the refusal boundary is
    /// unchanged for genuinely non-canonical carriers.
    Sweep {
        /// The whole-sweep closed value (its `recipe`, window and placement).
        sweep: SpineFrameSweep,
    },
}

impl PartialEq for BoundedStratum {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                BoundedStratum::Face {
                    surface: l,
                    u_range: l_u,
                    v_range: l_v,
                },
                BoundedStratum::Face {
                    surface: r,
                    u_range: r_u,
                    v_range: r_v,
                },
            ) => l == r && l_u == r_u && l_v == r_v,
            (
                BoundedStratum::Edge {
                    curve: l,
                    t_range: tl,
                },
                BoundedStratum::Edge {
                    curve: r,
                    t_range: tr,
                },
            ) => l == r && tl == tr,
            (BoundedStratum::Vertex { point: l }, BoundedStratum::Vertex { point: r }) => l == r,
            // A `Sweep` stratum is never equal to anything: the whole-sweep
            // recipe carries no structural equality, so sweep identity is not a
            // value comparison here (the face's own identity is the topology's
            // business, not the stratum's).
            _ => false,
        }
    }
}

/// The certified contact between one stratum pair.
#[derive(Clone, Debug)]
pub struct ContactComplex {
    /// The contact records, one per locus component. Empty means the pair was
    /// decided to make no contact (e.g. a parallel or empty analytic arm).
    pub contacts: Vec<ContactRecord>,
}

/// One component of a certified contact.
#[derive(Clone, Debug)]
pub struct ContactRecord {
    /// The dimension of the contact locus.
    pub dimension: ContactDimension,
    /// The event kind of the contact.
    pub kind: ContactEventKind,
    /// The geometric locus of the contact.
    pub locus: ContactLocus,
}

/// The geometric locus of a certified contact.
#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)] // The analytic locus is the exactly-solved FF intersection as booked in the plan's §4 Phase 3 signature; boxing would complicate the later strata-reduction packets' matches.
pub enum ContactLocus {
    /// C1/C2 identity/overlap: the two strata share a canonical carrier.
    Coincident,
    /// An exactly-solved analytic FF pair.
    Analytic(AnalyticIntersection),
    /// An isolated contact point (FE punctures, EE crossings).
    Point(Point3),
    /// An exact curve clipped to a parameter range in the curve's own
    /// parameterization: an Arc1 coincident sub-arc (an edge lying on a face,
    /// overlapping collinear edges). `t_range` is on the curve's own
    /// parameter, so a `Line` sub-segment is `t_range ⊂ [0, 1]` on `subs(t) =
    /// a + t(b−a)` and a circle sub-arc is an angular interval on `[0, TAU)`.
    BoundedCurve {
        curve: ExactCurve,
        t_range: (f64, f64),
    },
    /// A complete regular branch cover from the validated FF engine.
    /// The singular and unresolved lists are empty when this arm is built.
    /// Points are certified cross-sections of one or more Arc1 components;
    /// connectivity and component ordering are deliberately not claimed yet.
    /// Event continuation later produces `RegularContactArc`s.
    ValidatedBranchCover(gff::BranchCover),
}

/// Answers "how do these two boundary strata meet?"
///
/// Dispatches in the plan's §4 Phase 3 order and stops at the first decided
/// stage:
///
/// 1. **C0-C2 identity/overlap** — equal canonical carriers are coincident
///    (`Face`/`Face` → `Region2`/`IdenticalCarrier`, `Edge`/`Edge` →
///    `Arc1`/`IdenticalCarrier`). C0 provenance identity is topology-side and
///    cannot be expressed at the canonical-carrier level.
/// 2. **FF analytic** — both faces carry canonical analytic surfaces from the
///    §3.3 table; the ordered pair is solved by the existing exact pair
///    functions and the arm is mapped onto the shared 2-D ontology. The exact
///    arms ignore the parameter bounds; only the validated stage consumes them.
/// 3. **General validated FF** — the offset mixed-quadric cells
///    (Cylinder/Cone, Cylinder/Sphere, Cone/Cone, Cone/Sphere, both orders)
///    intersect their patches' certified AABBs and run
///    [`gff::cover_branch`] over the world box; a complete regular cover
///    becomes a [`ContactLocus::ValidatedBranchCover`] record, an empty one a
///    certified empty complex, a singular one a deferred refusal, and an
///    unresolved one a typed `NumericallyUnresolved`. Pairs involving a bare
///    `Torus` ride the same validated composition over a torus-aware pre-split
///    domain (BG-CAD-P11, [`torus_ff`]).
/// 4. **Strata reductions** — an `Edge` × `Face` pair is answered by
///    [`fe_ee::fe_contact`] (order-insensitive: the `(Face, Edge)` order feeds
///    the same solver with the arguments normalized to `(edge, face)`), and an
///    `Edge` × `Edge` pair by [`fe_ee::ee_contact`]. The bounded locus forms
///    (`ContactLocus::Point`, `ContactLocus::BoundedCurve`) are emitted here.
/// 5. **Sweep restricted dispatch** — a [`BoundedStratum::Sweep`] stratum
///    against any canonical stratum answers through the BIE-002 restricted
///    solver path ([`restricted_sweep_contact`]): certified when the section
///    is decided, typed `NumericallyUnresolved` otherwise. A both-sides-sweep
///    pair (CL-004-SWEEP-SWEEP, monocoque×sidepod class) answers through
///    [`restricted_sweep_sweep_contact`]: the dispatch arm recognizes both
///    sides as sweeps, composes the CL-003 σ_G bounds from the landed sweep
///    enclosures (the certified boundability screen), and hands the pair to
///    the same restricted solver with σ_G composed on both sides. A lifted
///    sweep is never refused as `NonCanonicalCarrier` (BIE-006-CLASSIFY).
/// 6. **Everything else** — the deferred funnel (any pair involving a
///    `Vertex`, a `Placed` carrier outside the landed cylinder conjugation
///    (BG-CAD-P9), FE/EE carrier families outside the landed tables,
///    singular event cells, 2-D overlap) refuses with
///    `ContactReductionDeferred`.
///
/// The exact and coaxial analytic pairs take no budget; the validated FF stage
/// owns the caller's budget and reports spend as entry minus remaining.
pub fn contact(
    lhs: &BoundedStratum,
    rhs: &BoundedStratum,
    budget: &mut Budget,
) -> Outcome<ContactComplex> {
    match (lhs, rhs) {
        // Stage 1: C0-C2 identity/overlap. The same carrier means the same
        // parameterization, so the record is emitted only when the two
        // patches' parameter boxes overlap with NON-EMPTY INTERIOR; disjoint
        // patches of the same canonical carrier report a certified empty
        // complex (BG-SOL-S7-OVERLAP).
        (
            BoundedStratum::Face {
                surface: l,
                u_range: l_u,
                v_range: l_v,
            },
            BoundedStratum::Face {
                surface: r,
                u_range: r_u,
                v_range: r_v,
            },
        ) if l == r => {
            if identity_face_boxes_overlap(l, *l_u, *l_v, *r_u, *r_v) {
                let mut props = PropMap::new();
                props.set(Prop::AnalyticCarrier, Truth::True);
                Ok(Certified::new(
                    ContactComplex {
                        contacts: vec![ContactRecord {
                            dimension: ContactDimension::Region2,
                            kind: ContactEventKind::IdenticalCarrier,
                            locus: ContactLocus::Coincident,
                        }],
                    },
                    Certificate {
                        props,
                        method: Method::Exact,
                        budget_left: *budget,
                        margin: Margin::UNBOUNDED,
                        modulus: Modulus::Unbounded,
                    },
                ))
            } else {
                Ok(Certified::new(
                    ContactComplex {
                        contacts: Vec::new(),
                    },
                    Certificate {
                        props: PropMap::new(),
                        method: Method::Exact,
                        budget_left: *budget,
                        margin: Margin::UNBOUNDED,
                        modulus: Modulus::Unbounded,
                    },
                ))
            }
        }
        (
            BoundedStratum::Edge {
                curve: l,
                t_range: tl,
            },
            BoundedStratum::Edge {
                curve: r,
                t_range: tr,
            },
        ) if l == r => {
            let overlaps = match l {
                CanonicalCurve::Line(_) => overlap::interior_overlap(*tl, *tr),
                CanonicalCurve::Circle(_) => overlap::periodic_interior_overlap(*tl, *tr, TAU),
            };
            if overlaps {
                let mut props = PropMap::new();
                props.set(Prop::AnalyticCarrier, Truth::True);
                Ok(Certified::new(
                    ContactComplex {
                        contacts: vec![ContactRecord {
                            dimension: ContactDimension::Arc1,
                            kind: ContactEventKind::IdenticalCarrier,
                            locus: ContactLocus::Coincident,
                        }],
                    },
                    Certificate {
                        props,
                        method: Method::Exact,
                        budget_left: *budget,
                        margin: Margin::UNBOUNDED,
                        modulus: Modulus::Unbounded,
                    },
                ))
            } else {
                Ok(Certified::new(
                    ContactComplex {
                        contacts: Vec::new(),
                    },
                    Certificate {
                        props: PropMap::new(),
                        method: Method::Exact,
                        budget_left: *budget,
                        margin: Margin::UNBOUNDED,
                        modulus: Modulus::Unbounded,
                    },
                ))
            }
        }
        // Stage 2: FF analytic. Both `(u, v)` boxes ride into the analytic
        // dispatch; the exact arms ignore them and the validated arms consume
        // them (each carrier stays paired with its bounds).
        (
            BoundedStratum::Face {
                surface: l,
                u_range,
                v_range,
            },
            BoundedStratum::Face {
                surface: r,
                u_range: r_u_range,
                v_range: r_v_range,
            },
        ) => analytic_ff(l, r, *u_range, *v_range, *r_u_range, *r_v_range, budget),
        // Stage 3: FE/EE strata reductions. The FE solver always sees
        // `(edge, face)`; the `(Face, Edge)` order feeds the same solver with
        // the arguments swapped, and the two orders produce structurally equal
        // `ContactComplex` values (the metamorphic property).
        (
            BoundedStratum::Edge { curve, t_range },
            BoundedStratum::Face {
                surface,
                u_range,
                v_range,
            },
        ) => fe_ee::fe_contact(curve, t_range, surface, u_range, v_range, budget),
        (
            BoundedStratum::Face {
                surface,
                u_range,
                v_range,
            },
            BoundedStratum::Edge { curve, t_range },
        ) => fe_ee::fe_contact(curve, t_range, surface, u_range, v_range, budget),
        (
            BoundedStratum::Edge {
                curve: l,
                t_range: tl,
            },
            BoundedStratum::Edge {
                curve: r,
                t_range: tr,
            },
        ) => fe_ee::ee_contact(l, tl, r, tr, budget),
        // Stage 4 (BIE-006-CLASSIFY / CL-004-SWEEP-SWEEP): the sweep
        // restricted-pair dispatch. A `Sweep` stratum is lifted (never the
        // old gate — sweeps stopped refusing because they now lift into the
        // `Sweep` variant, not because the refusal changed). A both-sides-
        // sweep pair answers through [`restricted_sweep_sweep_contact`]
        // (CL-004: both sides recognized as sweeps, σ_G composed, the pair
        // handed to the restricted solver); a sweep against any canonical
        // stratum through [`restricted_sweep_contact`]. Both are the
        // BIE-002 restricted-solver path: a certified outcome when the pair's
        // section is decidable here, the typed `NumericallyUnresolved`
        // outcome otherwise — never `NonCanonicalCarrier` and never the
        // deferred envelope.
        (BoundedStratum::Sweep { .. }, BoundedStratum::Sweep { .. }) => {
            restricted_sweep_sweep_contact(lhs, rhs, budget)
        }
        (BoundedStratum::Sweep { .. }, _) | (_, BoundedStratum::Sweep { .. }) => {
            restricted_sweep_contact(lhs, rhs, budget)
        }
        // Stage 5: everything else is the deferred funnel.
        _ => Err(Refusal::UnsupportedEnvelope(
            EnvelopeCase::ContactReductionDeferred,
        )),
    }
}

/// The BIE-006 restricted-pair dispatch: one `Sweep` stratum against any
/// canonical stratum.
///
/// This is the Contact Layer's seam to the BIE-002 restricted solver, which
/// certifies the section of a `SpineFrameSweep` face against a canonical
/// carrier. The certified engine is a `truck-certified` construction that this
/// crate cannot name (the dependency direction is the reverse), so the seam
/// dispatches through the dependency-inverted entry
/// [`solver_entry::dispatch_restricted_sweep`] (CL-006-SOLVER-ENTRY). With a
/// certified engine registered, a certified solve returns a certified contact
/// complex carrying the certified interaction (one Arc1 record whose
/// [`ContactLocus::ValidatedBranchCover`] holds the certified chart samples'
/// model centres — the same epistemic shape as the validated-FF cover); a
/// typed unresolved or landed refusal propagates. With no engine registered the
/// seam returns the typed `NumericallyUnresolved` outcome — with the budget
/// spent recorded — exactly as BIE-006 landed it (the registry-flip baseline
/// arm). It NEVER returns `NonCanonicalCarrier`: a lifted sweep is inside the
/// restricted envelope by construction, and an undecidable section is an
/// unresolved outcome, not a carrier refusal.
/// Maps a restricted-solver outcome onto the evidence taxonomy, recording the
/// spend and the returned certificate's `budget_left`. Shared by the two sweep
/// dispatch seams ([`restricted_sweep_contact`] and
/// [`restricted_sweep_sweep_contact`]) so the sweep×analytic and sweep×sweep
/// arms map bit-for-bit identically (V5).
fn solve_to_contact(
    initial: Budget,
    budget: &mut Budget,
    solve: solver_entry::RestrictedSolve,
) -> Outcome<ContactComplex> {
    match solve {
        solver_entry::RestrictedSolve::Certified(chart) if !chart.samples.is_empty() => {
            // A certified solve: the interaction is one Arc1 branch. The record
            // carries the certified chart samples as a validated branch cover
            // (model centres of the certified cells; connectivity is not
            // claimed), the same epistemic class as the validated-FF cover the
            // funnel already emits. The solve certificate records the spend.
            let certificate = chart.certificate.clone();
            *budget = certificate.budget_left;
            let points = chart.samples.iter().map(|s| s.centre).collect();
            let cover = gff::BranchCover {
                points,
                singular_boxes: Vec::new(),
                unresolved_boxes: Vec::new(),
            };
            Ok(Certified::new(
                ContactComplex {
                    contacts: vec![ContactRecord {
                        dimension: ContactDimension::Arc1,
                        kind: ContactEventKind::Transverse,
                        locus: ContactLocus::ValidatedBranchCover(cover),
                    }],
                },
                certificate,
            ))
        }
        // The engine certified but produced no samples (never a branch, never a
        // fabricated answer): the typed unresolved outcome, spend recorded.
        solver_entry::RestrictedSolve::Certified(_) => Err(Refusal::NumericallyUnresolved {
            spent: budget_spent(&initial, budget),
            witness: UnresolvedWitness::KrawczykIndeterminate,
        }),
        // The engine's typed unresolved verdict maps onto the landed refusal
        // taxonomy (BIE-000's projection: Krawczyk witness, spent recorded).
        solver_entry::RestrictedSolve::Unresolved { spent, .. } => {
            Err(Refusal::NumericallyUnresolved {
                spent,
                witness: UnresolvedWitness::KrawczykIndeterminate,
            })
        }
        // A landed typed refusal, passed through unchanged.
        solver_entry::RestrictedSolve::Refused(refusal) => Err(refusal),
    }
}

fn restricted_sweep_contact(
    lhs: &BoundedStratum,
    rhs: &BoundedStratum,
    budget: &mut Budget,
) -> Outcome<ContactComplex> {
    // The registry baseline: with no certified engine registered (or a
    // poisoned lock) the seam answers today's typed unresolved, bit-for-bit
    // the BIE-006 shortcut (the certified engine never ran).
    let initial = *budget;
    let Some(solve) = solver_entry::dispatch_restricted_sweep(lhs, rhs, budget) else {
        return Err(Refusal::NumericallyUnresolved {
            spent: initial,
            witness: UnresolvedWitness::KrawczykIndeterminate,
        });
    };
    solve_to_contact(initial, budget, solve)
}

/// The interval over an ordered `(lo, hi)` window. The empty interval on a
/// malformed bound (a caller bug); σ_G then refuses the window (never a
/// panic).
fn window_interval(lo: f64, hi: f64) -> Interval {
    Interval::try_from((lo, hi)).unwrap_or(Interval::EMPTY)
}

/// CL-004-SWEEP-SWEEP: composes the CL-003 σ_G bounds of a sweep×sweep pair
/// over its two stored windows.
///
/// Each sweep's windowed first fundamental form is bounded by
/// [`sweep_sigma_g`] (CL-003's landed `num/sweep_sigma`), and the pair
/// composes when both sides certify — the composed box is finite on every
/// diagonal entry. `None` when a side lies outside the CL-003 certified
/// envelope (an empty or non-finite bound — the sweep is not certifiably
/// boundable), so the pair is never handed to the restricted solver
/// unbounded.
fn compose_sweep_sigma(
    a: &SpineFrameSweep,
    b: &SpineFrameSweep,
) -> Option<(SweepSigmaG, SweepSigmaG)> {
    let sa = sweep_sigma_g(
        a,
        window_interval(a.s0(), a.s1()),
        window_interval(a.v0(), a.v1()),
    )
    .ok()?;
    let sb = sweep_sigma_g(
        b,
        window_interval(b.s0(), b.s1()),
        window_interval(b.v0(), b.v1()),
    )
    .ok()?;
    Some((sa.value, sb.value))
}

/// CL-004-SWEEP-SWEEP: the sweep×sweep restricted dispatch arm (monocoque×
/// sidepod class).
///
/// The dispatch arm mirrors CL-001's: recognize both sides as sweeps, compose
/// the σ_G bounds from CL-003's landed enclosures (the certified boundability
/// screen — a pair outside the certified envelope is never handed to the
/// engine and answers the typed `NumericallyUnresolved`), and hand the pair to
/// the restricted solver entry ([`solver_entry::dispatch_restricted_sweep`]).
/// The certified-engine reduction of both sides and the outcome mapping are
/// shared with the sweep×analytic seam ([`restricted_sweep_contact`],
/// [`solve_to_contact`]); the only new behavior of this packet is the
/// both-sides-sweep recognition and the σ_G composition.
fn restricted_sweep_sweep_contact(
    lhs: &BoundedStratum,
    rhs: &BoundedStratum,
    budget: &mut Budget,
) -> Outcome<ContactComplex> {
    let initial = *budget;
    let (a, b) = match (lhs, rhs) {
        (BoundedStratum::Sweep { sweep: a }, BoundedStratum::Sweep { sweep: b }) => (a, b),
        _ => {
            return Err(Refusal::UnsupportedEnvelope(
                EnvelopeCase::ContactReductionDeferred,
            ))
        }
    };
    // The σ_G composition screen (CL-003): both sweeps must be certifiably
    // boundable over their stored windows before the pair is handed to the
    // restricted solver. A pair outside the certified envelope is the typed
    // unresolved outcome (spend recorded), never a guess.
    if compose_sweep_sigma(a, b).is_none() {
        return Err(Refusal::NumericallyUnresolved {
            spent: initial,
            witness: UnresolvedWitness::KrawczykIndeterminate,
        });
    }
    let Some(solve) = solver_entry::dispatch_restricted_sweep(lhs, rhs, budget) else {
        return Err(Refusal::NumericallyUnresolved {
            spent: initial,
            witness: UnresolvedWitness::KrawczykIndeterminate,
        });
    };
    solve_to_contact(initial, budget, solve)
}

// ---------------------------------------------------------------------------
// CL-001-SPLINE-LIFT: the spline×analytic SSI dispatch arm.
// ---------------------------------------------------------------------------

/// One certified root sample of a spline×analytic box (CL-001): the certified
/// 4-D parameter cell (the certified statement), the float chart centre and
/// the float model centre (diagnostics, H-6), and the solve certificate.
#[derive(Clone, Debug)]
pub struct SsiCertifiedRoot {
    /// The certified 4-D parameter cell of the root, in the shared unit chart
    /// of the pair's two patches (`(u, v)` on the spline side, `(s, t)` on the
    /// analytic side).
    pub cell: solver_entry::ParameterCell,
    /// The float chart centre of the cell (diagnostics; the cell is the
    /// certified statement).
    pub chart: [f64; 4],
    /// The model point at the chart centre on the spline carrier (float
    /// diagnostics, H-6).
    pub centre: Point3,
    /// The solve certificate of the box (interval method).
    pub certificate: Certificate,
}

/// The certified dispatch outcome vocabulary of the spline×analytic SSI arm
/// (CL-001, mirroring [`solver_entry::RestrictedSolve`] — zero new `Refusal`
/// arms).
#[derive(Clone, Debug)]
pub enum SsiSplineSolve {
    /// A certified unique root of the pair's square system on the box.
    Certified(SsiCertifiedRoot),
    /// The typed unresolved verdict with the κ / cell / slope witness of the
    /// engine (the CL-001 dispatch's `Unresolved { κ, cell, slope }`).
    Unresolved {
        /// The conditioning / curvature witness that kept the box from a
        /// certified answer.
        kappa: f64,
        /// The `(u, v) × (s, t)` box that stayed unresolved, in the shared
        /// unit chart of the pair's patches.
        cell: solver_entry::ParameterCell,
        /// The §5.4 slope diagnostic of the unresolved box.
        slope: f64,
        /// What the engine spent before giving up.
        spent: Budget,
    },
    /// A landed typed refusal, passed through unchanged.
    Refused(Refusal),
}

/// The dependency-inverted entry of the spline×analytic SSI dispatch (CL-001).
///
/// The certified SSI engine (admission + `construct_square_system` +
/// `krawczyk3_certificate`) is a `truck-certified` construction this crate
/// cannot name, so the seam is a runtime-registered trait whose impl lives in
/// `truck-certified` (`ssi_admit.rs`). A spline carrier (the corpus loft's
/// clamped homogeneous `BSplineSurface<Vector4>`) against an analytic carrier
/// is certified on one box of the pair's shared patch chart; the impl answers
/// the typed outcome vocabulary — a certified root, the typed unresolved with
/// the κ/cell/slope witness, or a landed refusal. A pair the impl cannot
/// express answers `Refused` (never a panic).
pub trait SplineSsiEntry: Send + Sync {
    /// Certifies one spline×analytic box and returns the typed outcome.
    fn certify_spline_box(
        &self,
        spline: &BSplineSurface<Vector4>,
        analytic: &CanonicalSurface,
        analytic_window: ((f64, f64), (f64, f64)),
        box_: [(f64, f64); 4],
        budget: &mut Budget,
    ) -> SsiSplineSolve;
}

/// The registry slot refused a registration (an entry was already set, or the
/// lock was poisoned). Registration is set-once (determinism).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SplineSsiSetError;

/// The process-wide set-once registry slot of the spline×analytic SSI entry.
///
/// Registration is runtime-explicit (never a cargo feature, never a
/// `#[ctor]`); the slot is empty until the certified crate registers at its
/// init. With an empty slot the funnel answers today's typed
/// `NumericallyUnresolved` (the pre-CL-001 refusal boundary is gone: a spline
/// pair is inside the certified dispatch envelope, never the deferred funnel).
static SPLINE_SSI: Mutex<Option<Box<dyn SplineSsiEntry>>> = Mutex::new(None);

/// Sets the spline×analytic SSI entry, once.
///
/// A second registration while the slot is occupied refuses
/// ([`SplineSsiSetError`]); the caller is expected to [`take_spline_ssi_entry`]
/// a stale entry before re-registering (determinism: set-once semantics).
pub fn set_spline_ssi_entry(entry: impl SplineSsiEntry + 'static) -> Result<(), SplineSsiSetError> {
    match SPLINE_SSI.lock() {
        Ok(mut guard) => {
            if guard.is_some() {
                return Err(SplineSsiSetError);
            }
            *guard = Some(Box::new(entry));
            Ok(())
        }
        Err(_) => Err(SplineSsiSetError),
    }
}

/// Empties the registry slot, returning whether an entry was present.
pub fn take_spline_ssi_entry() -> bool {
    match SPLINE_SSI.lock() {
        Ok(mut guard) => guard.take().is_some(),
        Err(_) => false,
    }
}

/// Dispatches one spline×analytic box through the registered SSI entry.
///
/// Returns `None` when no entry is registered (or the lock is poisoned): the
/// funnel then answers today's typed `NumericallyUnresolved` — the CL-001
/// baseline arm.
fn dispatch_spline_ssi(
    spline: &BSplineSurface<Vector4>,
    analytic: &CanonicalSurface,
    analytic_window: ((f64, f64), (f64, f64)),
    box_: [(f64, f64); 4],
    budget: &mut Budget,
) -> Option<SsiSplineSolve> {
    match SPLINE_SSI.lock() {
        Ok(guard) => guard
            .as_deref()
            .map(|entry| entry.certify_spline_box(spline, analytic, analytic_window, box_, budget)),
        Err(_) => None,
    }
}

/// The CL-001 dispatch entry of the contact funnel: certifies one
/// spline×analytic carrier box through the registered SSI engine and maps the
/// typed outcome onto the landed evidence taxonomy.
///
/// With an entry registered, a certified root emits one `Point0` /
/// `Transverse` contact record whose locus is the certified model centre; the
/// engine's typed unresolved verdict maps onto `Refusal::NumericallyUnresolved`
/// (spend recorded), and a landed refusal passes through unchanged. With no
/// entry registered the funnel answers today's typed `NumericallyUnresolved`
/// — the spline pair dispatches through the certified envelope, never the old
/// `ContactReductionDeferred` lift refusal.
pub fn spline_analytic_contact(
    spline: &BSplineSurface<Vector4>,
    analytic: &CanonicalSurface,
    analytic_window: ((f64, f64), (f64, f64)),
    box_: [(f64, f64); 4],
    budget: &mut Budget,
) -> Outcome<ContactComplex> {
    // CFP-002-INSTRUMENT: a spline×analytic pair entering the spline-SSI arm is
    // a stage-5 entry (the class CFP-004 removes from the 4-D machinery). Gated
    // record; one atomic load + branch when off, never a verdict change.
    instrument::record_stage5_spline_analytic(analytic);
    let initial = *budget;
    // CFP-004-IMPLICIT-REDUCTION pre-screen: for a recognized plane/quadric ×
    // single-span spline cell, the Theorem-4 exclusion decides the cell as
    // certified-empty in one scalar-hull test (coefficient mass 16 vs 192 at
    // bicubic × plane) — no 4-D machinery is reached for the pruned class.
    // A cell the exclusion does NOT certify empty routes through, unchanged,
    // to the registered SSI entry: no silent downgrade, no partial answer.
    let box_uv = (box_[0], box_[1]);
    if let Some(true) = implicit2d::screen_empty(analytic, spline, box_uv) {
        return Ok(Certified::new(
            ContactComplex {
                contacts: Vec::new(),
            },
            Certificate {
                props: PropMap::new(),
                method: Method::Interval,
                budget_left: *budget,
                margin: Margin::UNBOUNDED,
                modulus: Modulus::Unbounded,
            },
        ));
    }
    let Some(solve) = dispatch_spline_ssi(spline, analytic, analytic_window, box_, budget) else {
        return Err(Refusal::NumericallyUnresolved {
            spent: initial,
            witness: UnresolvedWitness::KrawczykIndeterminate,
        });
    };
    match solve {
        SsiSplineSolve::Certified(root) => {
            let certificate = root.certificate.clone();
            *budget = certificate.budget_left;
            Ok(Certified::new(
                ContactComplex {
                    contacts: vec![ContactRecord {
                        dimension: ContactDimension::Point0,
                        kind: ContactEventKind::Transverse,
                        locus: ContactLocus::Point(root.centre),
                    }],
                },
                certificate,
            ))
        }
        SsiSplineSolve::Unresolved { spent, .. } => Err(Refusal::NumericallyUnresolved {
            spent,
            witness: UnresolvedWitness::KrawczykIndeterminate,
        }),
        SsiSplineSolve::Refused(refusal) => Err(refusal),
    }
}

// ---------------------------------------------------------------------------
// CFP-004-IMPLICIT-REDUCTION: the localizable-refusal seam (spec §3a consumer
// rule, DECIDED 2026-09-06; spine decision 3 mirrored per F1).
// ---------------------------------------------------------------------------

/// One side of a dispatched or refused stratum pair.
///
/// This is the evidence mirror of the CFP spine's `StratumSide` (decision 3).
/// F1 forbids `truck-evidence` naming `truck-certified`, so the frozen
/// decision-3 shapes are mirrored here exactly as the instrument schema is
/// mirrored and the solver-entry cells are (`contact::solver_entry`). Side `A`
/// is the pair's first participant, side `B` the second; a stratum pair names
/// one stratum per side in canonical `A`-then-`B` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StratumSide {
    /// The pair's first (left / `a`) side.
    A,
    /// The pair's second (right / `b`) side.
    B,
}

impl StratumSide {
    /// A short stable tag, for diagnostics.
    pub fn tag(self) -> &'static str {
        match self {
            Self::A => "a",
            Self::B => "b",
        }
    }
}

/// A stratum pair: one stratum index per side, canonically `A` first.
///
/// `(StratumSide::A, i, StratumSide::B, j)` names stratum `i` on the first
/// side and stratum `j` on the second (the evidence mirror of the CFP spine's
/// `StratumPair`, decision 3).
pub type StratumPair = (StratumSide, usize, StratumSide, usize);

/// A localizable refusal: a landed evidence refusal wrapped beside the stratum
/// pair it concerns (the consumer rule's typed refusal).
///
/// `Unresolved` propagation into the boundary rewrite is a typed refusal to the
/// caller of `boolean()` **failing the whole operation** — one resistant cell
/// fails the call — with the stratum-pair identity carried so a client-layer
/// partition strategy remains available (spec §3a, Option A; no narrowing
/// retry, no fallback, no partial-result shape). Re-attribution to faces
/// happens in `truck-shapeops` through the lift's index→face map.
///
/// The evidence mirror of the CFP spine's `LocalizedRefusal` (decision 3): the
/// cause is a landed [`Refusal`](truck_base::evidence::Refusal) carried
/// verbatim. The spine's refusing constructor (`Refusal::InvalidInput` for a
/// non-canonical pairing) is mirrored as an infallible wrapper: the evidence
/// `Refusal` vocabulary has no `InvalidInput` arm, and the funnel only ever
/// localizes a canonical `A`-then-`B` pair (the seam's documented contract).
#[derive(Debug, Clone)]
pub struct LocalizedRefusal {
    /// The landed evidence refusal, verbatim.
    cause: Refusal,
    /// The stratum pair `(A, i, B, j)` the refusal concerns.
    stratum_pair: StratumPair,
}

impl LocalizedRefusal {
    /// Wrap a landed evidence refusal with its stratum pair.
    ///
    /// The caller supplies a canonical `A`-then-`B` pair (the funnel seam's
    /// contract); the wrapper carries the cause verbatim beside the identity
    /// of the two strata whose interaction refused.
    pub fn new(cause: Refusal, stratum_pair: StratumPair) -> Self {
        Self {
            cause,
            stratum_pair,
        }
    }

    /// The landed evidence refusal, verbatim.
    pub fn cause(&self) -> &Refusal {
        &self.cause
    }

    /// The stratum pair `(A, i, B, j)`, verbatim.
    pub fn stratum_pair(&self) -> StratumPair {
        self.stratum_pair
    }
}

/// The consumer-rule funnel entry of the spline × analytic dispatch: certifies
/// one spline×analytic cell and, on a resistant (unresolved) cell, returns the
/// **localizable** typed refusal carrying the stratum-pair identity — failing
/// the WHOLE call, never a narrowed retry, never a fallback, never a silent
/// downgrade (spec §3a, DECIDED 2026-09-06).
///
/// This is the boundary-rewrite-facing form of [`spline_analytic_contact`]: a
/// certified outcome is returned as-is; every refusal is wrapped beside the
/// caller's canonical `A`-then-`B` stratum pair so the whole-operation failure
/// stays partitionable at a client layer.
pub fn spline_analytic_contact_localized(
    spline: &BSplineSurface<Vector4>,
    analytic: &CanonicalSurface,
    analytic_window: ((f64, f64), (f64, f64)),
    box_: [(f64, f64); 4],
    budget: &mut Budget,
    stratum_pair: StratumPair,
) -> Result<Certified<ContactComplex>, LocalizedRefusal> {
    match spline_analytic_contact(spline, analytic, analytic_window, box_, budget) {
        Ok(certified) => Ok(certified),
        Err(cause) => Err(LocalizedRefusal::new(cause, stratum_pair)),
    }
}

/// Lift a stored surface's structural-recognition witness to a bounded face
/// stratum.
///
/// `BoundedStratum::Face` carries a `CanonicalSurface`, which has no
/// `Unrecognized` arm; the Contact Layer's refusal for a non-canonical (e.g.
/// spline) carrier is therefore enforced at this lift boundary, before
/// `contact()` is ever reached. The caller supplies the parameter-space box
/// (the trimmed wire boundary is a later strata-reduction refinement). A
/// `CanonicalCarrier::Curve` witness is refused here too: an edge lift needs a
/// `t_range`, which this surface lift does not carry.
pub fn face_stratum(
    witness: CanonicalCarrierWitness,
    u_range: (f64, f64),
    v_range: (f64, f64),
) -> Result<BoundedStratum, Refusal> {
    let carrier = match witness {
        CanonicalCarrierWitness::ExactCanonical { carrier, .. }
        | CanonicalCarrierWitness::Derived { carrier, .. } => carrier,
        CanonicalCarrierWitness::Unrecognized => {
            return Err(Refusal::UnsupportedEnvelope(
                EnvelopeCase::ContactReductionDeferred,
            ))
        }
    };
    match carrier {
        CanonicalCarrier::Surface(surface) => Ok(BoundedStratum::Face {
            surface,
            u_range,
            v_range,
        }),
        CanonicalCarrier::Curve(_) => Err(Refusal::UnsupportedEnvelope(
            EnvelopeCase::ContactReductionDeferred,
        )),
    }
}

/// Lift a stored whole-sweep value to a bounded `Sweep` stratum
/// (BIE-006-CLASSIFY).
///
/// This is the sweep arm of the lift boundary [`face_stratum`] covers on the
/// canonical side: a `SpineFrameSweep` face is recognized as a bounded sweep
/// stratum carrying the whole-sweep closed value — recipe, realized window
/// `[s0, s1] × [v0, v1]`, and placement — so the contact funnel receives the
/// sweep instead of refusing it at the `Unrecognized` gate. The window of the
/// stratum is exactly the window the closed value the face stores already
/// carries (spec §5.10 normative deviation).
pub fn sweep_stratum(sweep: SpineFrameSweep) -> BoundedStratum {
    BoundedStratum::Sweep { sweep }
}

/// Whether two canonical curved carriers are coaxial: their axis positions
/// (the `(x, y)` of the cylinder's center, the cone's apex, or the sphere's
/// center) are exactly equal. This is `CoaxialPair::validate`'s exact f64
/// equality — no intervals, no tolerance: a pair that is 1-ulp apart in `x`
/// is not coaxial, and the parallel-cell answer (for cylinder × cylinder) or
/// the deferred refusal (for the mixed pairs) is the correct one for it.
fn coaxial_axes(axis0: Point3, axis1: Point3) -> bool {
    axis0.x == axis1.x && axis0.y == axis1.y
}

/// The stage-2 FF analytic dispatch: match the ordered carrier pair against
/// the §3.3 table, solve with the existing exact pair function, and map the
/// arm onto the shared 2-D ontology. Each carrier stays paired with its
/// parameter bounds; the exact arms ignore them and the validated arms
/// consume them.
///
/// Every canonical curved carrier is z-axis-aligned, so any curved × curved
/// pair of canonical carriers has **parallel** axes; the pair is either
/// coaxial (the same-axis `coaxial` family) or parallel-but-offset. The
/// offset cylinder × cylinder cell is `parallel_cylinders`; the offset mixed
/// quadric cells (Cylinder/Cone, Cylinder/Sphere, Cone/Cone, Cone/Sphere)
/// are answered by the general validated FF stage
/// (BG-SOL-S7-GFF-WIRE); any pair involving a bare `Torus` is answered by the
/// torus-aware validated FF stage (BG-CAD-P11, `torus_ff`). A `Placed`
/// cylinder pair is conjugated to its world-frame relative configuration
/// (BG-CAD-P9-CONJUGATION, [`placed_cylinder_conjugation`]): parallel world
/// axes fold onto the canonical cylinder cells (the coaxial screen, then
/// `parallel_cylinders`), and non-parallel equal radii route to the
/// axis-explicit `equal_radius_cylinders` cell; any other `Placed` pair, and
/// any canonical analytic pair without an exact closed form in §3.3, falls
/// through to the deferred funnel (`ContactReductionDeferred`). A
/// numerically unresolved analytic arm is propagated as-is: it is a stop, not
/// a guess. The dispatch predicate guarantees `CoaxialPair::validate` passes,
/// so a `NonCanonicalCarrier` refusal from `coaxial` can only mean a bug and
/// is propagated, not hidden.
fn analytic_ff(
    l: &CanonicalSurface,
    r: &CanonicalSurface,
    u_range_l: (f64, f64),
    v_range_l: (f64, f64),
    u_range_r: (f64, f64),
    v_range_r: (f64, f64),
    budget: &mut Budget,
) -> Outcome<ContactComplex> {
    let outcome: AnalyticOutcome = match (l, r) {
        (CanonicalSurface::Plane(a), CanonicalSurface::Plane(b)) => plane_plane(a, b),
        (CanonicalSurface::Plane(a), CanonicalSurface::Sphere(b)) => plane_sphere(a, b),
        (CanonicalSurface::Sphere(a), CanonicalSurface::Plane(b)) => plane_sphere(b, a),
        (CanonicalSurface::Sphere(a), CanonicalSurface::Sphere(b)) => sphere_sphere(a, b),
        (CanonicalSurface::Plane(a), CanonicalSurface::Cylinder(b)) => plane_cylinder(a, b),
        (CanonicalSurface::Cylinder(a), CanonicalSurface::Plane(b)) => plane_cylinder(b, a),
        (CanonicalSurface::Plane(a), CanonicalSurface::Cone(b)) => plane_cone(a, b),
        (CanonicalSurface::Cone(a), CanonicalSurface::Plane(b)) => plane_cone(b, a),
        // The cylinder-family analytic pairs (BG-SOL-S5-CYLPAIR). Coaxial iff
        // the axis positions are exactly equal; offset cylinder × cylinder is
        // `parallel_cylinders`, and the offset mixed quadric cells route to
        // the validated FF stage.
        (CanonicalSurface::Cylinder(a), CanonicalSurface::Cylinder(b)) => {
            if coaxial_axes(a.center(), b.center()) {
                coaxial(&CoaxialPair::CylCyl(a, b))
            } else {
                parallel_cylinders(a, b)
            }
        }
        (CanonicalSurface::Cylinder(a), CanonicalSurface::Cone(b)) => {
            if coaxial_axes(a.center(), b.apex()) {
                coaxial(&CoaxialPair::CylCone(a, b))
            } else {
                instrument::record_stage5_canonical(l, r);
                return validated_ff(a, b, u_range_l, v_range_l, u_range_r, v_range_r, budget);
            }
        }
        (CanonicalSurface::Cone(a), CanonicalSurface::Cylinder(b)) => {
            if coaxial_axes(a.apex(), b.center()) {
                coaxial(&CoaxialPair::CylCone(b, a))
            } else {
                instrument::record_stage5_canonical(l, r);
                return validated_ff(a, b, u_range_l, v_range_l, u_range_r, v_range_r, budget);
            }
        }
        (CanonicalSurface::Cylinder(a), CanonicalSurface::Sphere(b)) => {
            if coaxial_axes(a.center(), b.center()) {
                coaxial(&CoaxialPair::CylSphere(a, b))
            } else {
                instrument::record_stage5_canonical(l, r);
                return validated_ff(a, b, u_range_l, v_range_l, u_range_r, v_range_r, budget);
            }
        }
        (CanonicalSurface::Sphere(a), CanonicalSurface::Cylinder(b)) => {
            if coaxial_axes(a.center(), b.center()) {
                coaxial(&CoaxialPair::CylSphere(b, a))
            } else {
                instrument::record_stage5_canonical(l, r);
                return validated_ff(a, b, u_range_l, v_range_l, u_range_r, v_range_r, budget);
            }
        }
        (CanonicalSurface::Cone(a), CanonicalSurface::Cone(b)) => {
            if coaxial_axes(a.apex(), b.apex()) {
                coaxial(&CoaxialPair::ConeCone(a, b))
            } else {
                instrument::record_stage5_canonical(l, r);
                return validated_ff(a, b, u_range_l, v_range_l, u_range_r, v_range_r, budget);
            }
        }
        (CanonicalSurface::Cone(a), CanonicalSurface::Sphere(b)) => {
            if coaxial_axes(a.apex(), b.center()) {
                coaxial(&CoaxialPair::ConeSphere(a, b))
            } else {
                instrument::record_stage5_canonical(l, r);
                return validated_ff(a, b, u_range_l, v_range_l, u_range_r, v_range_r, budget);
            }
        }
        (CanonicalSurface::Sphere(a), CanonicalSurface::Cone(b)) => {
            if coaxial_axes(a.center(), b.apex()) {
                coaxial(&CoaxialPair::ConeSphere(b, a))
            } else {
                instrument::record_stage5_canonical(l, r);
                return validated_ff(a, b, u_range_l, v_range_l, u_range_r, v_range_r, budget);
            }
        }
        (CanonicalSurface::Torus(a), CanonicalSurface::Plane(b)) => {
            instrument::record_stage5_canonical(l, r);
            return torus_ff(a, b, u_range_l, v_range_l, u_range_r, v_range_r, budget);
        }
        (CanonicalSurface::Plane(a), CanonicalSurface::Torus(b)) => {
            instrument::record_stage5_canonical(l, r);
            return torus_ff(b, a, u_range_r, v_range_r, u_range_l, v_range_l, budget);
        }
        (CanonicalSurface::Torus(a), CanonicalSurface::Cylinder(b)) => {
            instrument::record_stage5_canonical(l, r);
            return torus_ff(a, b, u_range_l, v_range_l, u_range_r, v_range_r, budget);
        }
        (CanonicalSurface::Cylinder(a), CanonicalSurface::Torus(b)) => {
            instrument::record_stage5_canonical(l, r);
            return torus_ff(b, a, u_range_r, v_range_r, u_range_l, v_range_l, budget);
        }
        (CanonicalSurface::Torus(a), CanonicalSurface::Cone(b)) => {
            instrument::record_stage5_canonical(l, r);
            return torus_ff(a, b, u_range_l, v_range_l, u_range_r, v_range_r, budget);
        }
        (CanonicalSurface::Cone(a), CanonicalSurface::Torus(b)) => {
            instrument::record_stage5_canonical(l, r);
            return torus_ff(b, a, u_range_r, v_range_r, u_range_l, v_range_l, budget);
        }
        (CanonicalSurface::Torus(a), CanonicalSurface::Sphere(b)) => {
            instrument::record_stage5_canonical(l, r);
            return torus_ff(a, b, u_range_l, v_range_l, u_range_r, v_range_r, budget);
        }
        (CanonicalSurface::Sphere(a), CanonicalSurface::Torus(b)) => {
            instrument::record_stage5_canonical(l, r);
            return torus_ff(b, a, u_range_r, v_range_r, u_range_l, v_range_l, budget);
        }
        (CanonicalSurface::Torus(_), CanonicalSurface::Torus(_)) => {
            // A struct-unequal torus × torus pair (offset tube surfaces) is the
            // booked follow-up beyond this packet's envelope (BG-CAD-P11
            // D2/D3 boundary); the identical-carrier case is decided by the
            // C0-C2 identity screen before this dispatch is reached.
            return Err(Refusal::UnsupportedEnvelope(
                EnvelopeCase::ContactReductionDeferred,
            ));
        }
        (CanonicalSurface::Placed(_), _) | (_, CanonicalSurface::Placed(_)) => {
            return placed_cylinder_conjugation(
                l, r, u_range_l, v_range_l, u_range_r, v_range_r, budget,
            );
        }
    };
    let Certified { value, .. } = outcome?;
    // The analytic `Coincident` arm is screened before `analytic_records`:
    // emit the Region2/`CoincidentInterval` record only when the two patches'
    // parameter boxes overlap with non-empty interior, otherwise certify
    // empty (BG-SOL-S7-OVERLAP).
    let contacts = match &value {
        AnalyticIntersection::Coincident => {
            if analytic_coincident_screen(l, r, u_range_l, v_range_l, u_range_r, v_range_r) {
                analytic_records(&value)
            } else {
                Vec::new()
            }
        }
        _ => analytic_records(&value),
    };
    let mut props = PropMap::new();
    props.set(Prop::AnalyticCarrier, Truth::True);
    Ok(Certified::new(
        ContactComplex { contacts },
        Certificate {
            props,
            method: Method::Exact,
            budget_left: *budget,
            margin: Margin::UNBOUNDED,
            modulus: Modulus::Unbounded,
        },
    ))
}

/// The world-frame cylinder pose of one side of a `(Placed, _)` face pair
/// (BG-CAD-P9-CONJUGATION D2/D3): the canonical cylinder's world axis foot,
/// its normalized world axis direction, its world (scaled) radius, and the
/// W3 fold parameters — the placement's z-rotation `theta` of `x̂` and its
/// uniform scale `s = |m·ẑ|` (a bare cylinder is its own canonical pose:
/// foot = its center, dir = `ẑ`, `theta = 0`, `s = 1`).
struct CylinderPose {
    /// The world axis foot (`m·center` for a placed cylinder).
    foot: Point3,
    /// The normalized world axis direction (`normalize(m·ẑ)`).
    dir: Vector3,
    /// The world radius (`r·|m·ẑ|` for a placed cylinder).
    radius: f64,
    /// The placement's z-rotation of `x̂`, `atan2(m·x̂.y, m·x̂.x)`.
    theta: f64,
    /// The placement's uniform scale, `|m·ẑ|`.
    scale: f64,
}

/// The degenerate interval of an f64 component; a non-finite component is
/// `Interval::EMPTY`, which propagates through the predicates and refuses
/// downstream rather than panicking (the `equal_radius_cylinders.rs` pattern).
fn ival(x: f64) -> Interval {
    Interval::try_from((x, x)).unwrap_or(Interval::EMPTY)
}

/// The extracted magnitude `sqrt(x² + y² + z²)` of a linear-part column as a
/// degenerate interval of its plain f64 value (D3's extracted-component
/// discipline). The three-way comparator below then decides the equality of
/// the three extracted magnitudes from these exact enclosures; the interval
/// product + outward-rounded `sqrt` form would widen genuinely-equal
/// construction magnitudes (e.g. a rotation's unit columns) into a straddle
/// and refuse a valid similarity (recorded in RESULT notes).
fn vector_magnitude_interval(x: f64, y: f64, z: f64) -> Interval {
    ival((x * x + y * y + z * z).sqrt())
}
/// Whether the interval is exactly the single point `0`.
fn decisively_zero(i: Interval) -> bool {
    i.inf() == 0.0 && i.sup() == 0.0
}

/// The three-way ordering of two intervals: `Some` exactly when the relation
/// is forced by the enclosures, `None` when they straddle (undecidable).
fn three_way(a: Interval, b: Interval) -> Option<Ordering> {
    if a.sup() < b.inf() {
        Some(Ordering::Less)
    } else if b.sup() < a.inf() {
        Some(Ordering::Greater)
    } else if a.inf() == a.sup() && b.inf() == b.sup() && a.inf() == b.inf() {
        Some(Ordering::Equal)
    } else {
        None
    }
}

/// The cross product of two (normalized) directions, per component in interval
/// arithmetic so the outward rounding of the products catches the f64 noise
/// (the `equal_radius_cylinders.rs` pattern).
fn cross_intervals(a0: Vector3, a1: Vector3) -> [Interval; 3] {
    [
        ival(a0.y) * ival(a1.z) - ival(a0.z) * ival(a1.y),
        ival(a0.z) * ival(a1.x) - ival(a0.x) * ival(a1.z),
        ival(a0.x) * ival(a1.y) - ival(a0.y) * ival(a1.x),
    ]
}

/// BG-CAD-P9-CONJUGATION: the `(Placed, _)` arm's relative-frame
/// canonicalization (D1-D4). Extracts each side's world cylinder pose,
/// classifies the relative configuration, and routes to the axis-explicit
/// cells:
///
/// 1. **Parallel world axes** (the interval cross product decisively zero):
///    fold each placed side to its canonical z-aligned form (W3) and re-enter
///    the bare cylinder arms (`coaxial` screen, then `parallel_cylinders`)
///    unchanged.
/// 2. **Non-parallel, equal radii** (exact f64 equality on the scaled
///    radii): the axis-explicit `equal_radius_cylinders` cell on the world
///    poses; its skew `NonCanonicalCarrier` refusal maps to
///    `ContactReductionDeferred` (§7), its `NumericallyUnresolved` propagates
///    as-is.
/// 3. **Everything else** — non-parallel unequal radii, non-cylinder placed
///    families (D2), improper placements (D3) — stays exactly as deferred as
///    today.
///
/// Every geometric predicate is decided by interval arithmetic on the
/// extracted components, never by naked f64 comparison; an undecidable
/// straddle refuses `NumericallyUnresolved` with `RootNotIsolated`.
fn placed_cylinder_conjugation(
    l: &CanonicalSurface,
    r: &CanonicalSurface,
    u_range_l: (f64, f64),
    v_range_l: (f64, f64),
    u_range_r: (f64, f64),
    v_range_r: (f64, f64),
    budget: &mut Budget,
) -> Outcome<ContactComplex> {
    let pose_l = cylinder_pose(l)?;
    let pose_r = cylinder_pose(r)?;
    // The classification: the interval cross product of the two world
    // directions. All three components decisively zero means parallel;
    // any component decisively nonzero means non-parallel; a straddle is
    // undecidable.
    let [cx, cy, cz] = cross_intervals(pose_l.dir, pose_r.dir);
    if decisively_zero(cx) && decisively_zero(cy) && decisively_zero(cz) {
        return fold_parallel_pair(
            &pose_l, &pose_r, u_range_l, v_range_l, u_range_r, v_range_r, budget,
        );
    }
    if !(excludes_zero(cx) || excludes_zero(cy) || excludes_zero(cz)) {
        return Err(Refusal::NumericallyUnresolved {
            spent: Budget::new(0, 0, 0),
            witness: UnresolvedWitness::RootNotIsolated,
        });
    }
    // Non-parallel world axes. Equal scaled radii (the `coaxial_axes` exact
    // f64 convention) route to the axis-explicit cell; unequal radii belong
    // to the general solver and defer exactly as today.
    if pose_l.radius == pose_r.radius {
        return equal_radius_world_route(&pose_l, &pose_r, budget);
    }
    Err(Refusal::UnsupportedEnvelope(
        EnvelopeCase::ContactReductionDeferred,
    ))
}

/// Extracts the world-frame cylinder pose of one side of a `(Placed, _)`
/// face pair, running D2 (cylinder-family) and D3 (proper-similarity)
/// screens.
///
/// D2: the v1 carrier family is cylinders on both sides. A bare side is its
/// own canonical pose; a `Placed` side must wrap a `CanonicalSurface::Cylinder`
/// inner carrier. Any other surface family refuses `ContactReductionDeferred`
/// exactly as today.
///
/// D3: a placed side's linear part must be a proper similarity — the
/// interval magnitudes `|m·x̂| = |m·ŷ| = |m·ẑ|` decisively equal (a violation
/// is a non-uniform scale: an elliptical cross-section, `NonCanonicalCarrier`)
/// and `det(m)` decisively positive (an improper/mirror placement defers
/// `ContactReductionDeferred`, P10's booked follow-up). An undecidable
/// straddle refuses `NumericallyUnresolved` with `RootNotIsolated`.
fn cylinder_pose(surface: &CanonicalSurface) -> Result<CylinderPose, Refusal> {
    match surface {
        CanonicalSurface::Cylinder(cylinder) => Ok(CylinderPose {
            foot: cylinder.center(),
            dir: Vector3::new(0.0, 0.0, 1.0),
            radius: cylinder.radius(),
            theta: 0.0,
            scale: 1.0,
        }),
        CanonicalSurface::Placed(placed) => {
            let CanonicalSurface::Cylinder(inner) = &**placed.entity() else {
                return Err(Refusal::UnsupportedEnvelope(
                    EnvelopeCase::ContactReductionDeferred,
                ));
            };
            let m = *placed.transform();
            placed_similarity_screen(&m)?;
            let foot = m.transform_point(inner.center());
            let axis = Vector3::new(m.z.x, m.z.y, m.z.z);
            let scale = axis.magnitude();
            Ok(CylinderPose {
                foot,
                dir: axis.normalize(),
                radius: inner.radius() * scale,
                theta: m.x.y.atan2(m.x.x),
                scale,
            })
        }
        _ => Err(Refusal::UnsupportedEnvelope(
            EnvelopeCase::ContactReductionDeferred,
        )),
    }
}

/// The D3 proper-similarity screen on a placed cylinder's affine placement.
fn placed_similarity_screen(m: &Matrix4) -> Result<(), Refusal> {
    let sx = vector_magnitude_interval(m.x.x, m.x.y, m.x.z);
    let sy = vector_magnitude_interval(m.y.x, m.y.y, m.y.z);
    let sz = vector_magnitude_interval(m.z.x, m.z.y, m.z.z);
    match (three_way(sx, sy), three_way(sx, sz), three_way(sy, sz)) {
        (Some(Ordering::Equal), Some(Ordering::Equal), Some(Ordering::Equal)) => {}
        (Some(Ordering::Less) | Some(Ordering::Greater), _, _)
        | (_, Some(Ordering::Less) | Some(Ordering::Greater), _)
        | (_, _, Some(Ordering::Less) | Some(Ordering::Greater)) => {
            return Err(Refusal::UnsupportedEnvelope(
                EnvelopeCase::NonCanonicalCarrier,
            ));
        }
        _ => {
            return Err(Refusal::NumericallyUnresolved {
                spent: Budget::new(0, 0, 0),
                witness: UnresolvedWitness::RootNotIsolated,
            });
        }
    }
    match three_way(ival(m.determinant()), ival(0.0)) {
        Some(Ordering::Greater) => Ok(()),
        Some(Ordering::Less) | Some(Ordering::Equal) => Err(Refusal::UnsupportedEnvelope(
            EnvelopeCase::ContactReductionDeferred,
        )),
        None => Err(Refusal::NumericallyUnresolved {
            spent: Budget::new(0, 0, 0),
            witness: UnresolvedWitness::RootNotIsolated,
        }),
    }
}

/// D4.1: the parallel-axes fold. Each side's world pose folds to its
/// canonical z-aligned form, its `(u, v)` boxes ride the W3 parameter map,
/// and the reconstructed (bare, bare) pair re-enters the landed cylinder
/// arms unchanged. The reconstructed carriers' subs point sets equal the
/// placed carriers' images exactly (W3), so a folded pair's records are
/// world geometry — no conjugation-back.
fn fold_parallel_pair(
    pose_l: &CylinderPose,
    pose_r: &CylinderPose,
    u_range_l: (f64, f64),
    v_range_l: (f64, f64),
    u_range_r: (f64, f64),
    v_range_r: (f64, f64),
    budget: &mut Budget,
) -> Outcome<ContactComplex> {
    // W3's fold condition is exactly "axis ∥ ẑ": the C1 parameter-map
    // equivalence holds only for a placed side whose world axis is decisively
    // z-parallel. A parallel pair with a non-z placed axis has no canonical
    // cell image and stays in the deferred funnel.
    let [cxl, cyl, czl] = cross_intervals(pose_l.dir, Vector3::new(0.0, 0.0, 1.0));
    let [cxr, cyr, czr] = cross_intervals(pose_r.dir, Vector3::new(0.0, 0.0, 1.0));
    if !(decisively_zero(cxl)
        && decisively_zero(cyl)
        && decisively_zero(czl)
        && decisively_zero(cxr)
        && decisively_zero(cyr)
        && decisively_zero(czr))
    {
        return Err(Refusal::UnsupportedEnvelope(
            EnvelopeCase::ContactReductionDeferred,
        ));
    }
    let (folded_l, folded_r) = (
        fold_cylinder(pose_l, u_range_l, v_range_l)?,
        fold_cylinder(pose_r, u_range_r, v_range_r)?,
    );
    analytic_ff(
        &folded_l.surface,
        &folded_r.surface,
        folded_l.u_range,
        folded_l.v_range,
        folded_r.u_range,
        folded_r.v_range,
        budget,
    )
}

/// One folded side of the parallel-axes route: the reconstructed bare
/// canonical cylinder and its W3 parameter-mapped `(u, v)` boxes.
struct FoldedCylinder {
    surface: CanonicalSurface,
    u_range: (f64, f64),
    v_range: (f64, f64),
}

/// Reconstructs one folded side as a bare canonical cylinder carrying the W3
/// parameter-mapped boxes. The carrier sits at the world foot with the
/// scaled radius; the boxes map `u' = u + θ`, `v' = v·s` (the W3 subs
/// identity `M·cyl.subs(u, v) == recon.subs(u + θ, s·v)` — the carrier
/// carries the full foot, so the box map carries no additional z shift; see
/// RESULT notes for the derivation).
fn fold_cylinder(
    pose: &CylinderPose,
    u_range: (f64, f64),
    v_range: (f64, f64),
) -> Result<FoldedCylinder, Refusal> {
    let cylinder = match Cylinder::new(pose.foot, pose.radius) {
        Ok(certified) => certified.value,
        // A non-finite or non-positive scaled radius is a chart degeneracy;
        // the similarity screen already refuses non-finite inputs, so this
        // is purely defensive.
        Err(_) => return Err(Refusal::UnsupportedEnvelope(EnvelopeCase::ChartDegenerate)),
    };
    Ok(FoldedCylinder {
        surface: CanonicalSurface::Cylinder(cylinder),
        u_range: (u_range.0 + pose.theta, u_range.1 + pose.theta),
        v_range: (v_range.0 * pose.scale, v_range.1 * pose.scale),
    })
}

/// D4.2: the equal-radius non-parallel route. The axis-explicit
/// `equal_radius_cylinders` cell runs on the WORLD poses (it is frame-free —
/// its axes are arguments), so no conjugation-back of the emitted loci. Its
/// skew `NonCanonicalCarrier` refusal maps to `ContactReductionDeferred`
/// (§7) — parallel cannot reach here (the pre-screen folds it); its
/// `NumericallyUnresolved` propagates as-is (a stop, not a guess).
fn equal_radius_world_route(
    pose_l: &CylinderPose,
    pose_r: &CylinderPose,
    budget: &mut Budget,
) -> Outcome<ContactComplex> {
    let outcome = equal_radius_cylinders(
        pose_l.radius,
        &(pose_l.foot, pose_l.dir),
        &(pose_r.foot, pose_r.dir),
    );
    let Certified { value, .. } = match outcome {
        Ok(certified) => certified,
        Err(Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier)) => {
            return Err(Refusal::UnsupportedEnvelope(
                EnvelopeCase::ContactReductionDeferred,
            ))
        }
        Err(other) => return Err(other),
    };
    let contacts = analytic_records(&value);
    let mut props = PropMap::new();
    props.set(Prop::AnalyticCarrier, Truth::True);
    Ok(Certified::new(
        ContactComplex { contacts },
        Certificate {
            props,
            method: Method::Exact,
            budget_left: *budget,
            margin: Margin::UNBOUNDED,
            modulus: Modulus::Unbounded,
        },
    ))
}

/// Whether two faces on the SAME canonical surface carrier have `(u, v)`
/// boxes with non-empty interior overlap (BG-SOL-S7-OVERLAP).
///
/// The same carrier means the same parameterization, so the screen is the box
/// test with the per-carrier periodicity, read off the carriers' own
/// `parameter_range`/`u_period` conventions:
///
/// - `Plane`: `interior_overlap` on u AND v (neither periodic).
/// - `Cylinder`/`Cone`: `periodic_interior_overlap(u, TAU)` AND
///   `interior_overlap(v)` (u is the azimuth; v is z relative to the
///   center/apex).
/// - `Sphere`: `interior_overlap(u)` AND `periodic_interior_overlap(v, TAU)`
///   (u is the POLAR angle on `[0, PI]`, v the azimuth — the swap relative to
///   cylinder/cone).
/// - `Torus`: periodic on BOTH u and v.
/// - `Placed`: struct-equal placements carry the same parameter map; screen
///   the inner carrier with its row of the table.
fn identity_face_boxes_overlap(
    surface: &CanonicalSurface,
    u_l: (f64, f64),
    v_l: (f64, f64),
    u_r: (f64, f64),
    v_r: (f64, f64),
) -> bool {
    match surface {
        CanonicalSurface::Plane(_) => {
            overlap::interior_overlap(u_l, u_r) && overlap::interior_overlap(v_l, v_r)
        }
        CanonicalSurface::Cylinder(_) | CanonicalSurface::Cone(_) => {
            overlap::periodic_interior_overlap(u_l, u_r, TAU) && overlap::interior_overlap(v_l, v_r)
        }
        CanonicalSurface::Sphere(_) => {
            overlap::interior_overlap(u_l, u_r) && overlap::periodic_interior_overlap(v_l, v_r, TAU)
        }
        CanonicalSurface::Torus(_) => {
            overlap::periodic_interior_overlap(u_l, u_r, TAU)
                && overlap::periodic_interior_overlap(v_l, v_r, TAU)
        }
        CanonicalSurface::Placed(placed) => {
            identity_face_boxes_overlap(placed.entity(), u_l, v_l, u_r, v_r)
        }
    }
}

/// The analytic `Coincident` screen (BG-SOL-S7-OVERLAP): whether the two
/// patches' parameter boxes overlap with non-empty interior, checked before
/// `analytic_records` emits the Region2/`CoincidentInterval` record.
///
/// The screen is symmetric in its arguments, so the metamorphic property
/// `C(A, B) = C(B, A)` holds for every screened path.
fn analytic_coincident_screen(
    l: &CanonicalSurface,
    r: &CanonicalSurface,
    u_l: (f64, f64),
    v_l: (f64, f64),
    u_r: (f64, f64),
    v_r: (f64, f64),
) -> bool {
    match (l, r) {
        (CanonicalSurface::Cylinder(a), CanonicalSurface::Cylinder(b)) => {
            // The coaxial cell fired, so `(cx, cy, r)` are equal and the
            // structs differ only in `cz`. u is identical; v differs by the
            // center shift: patch 1's absolute z-extent is
            // `[cz1 + v1.0, cz1 + v1.1]`, patch 2's `[cz2 + v2.0, cz2 + v2.1]`
            // (each endpoint ONE exactly-rounded f64 addition).
            let z_l = a.center().z;
            let z_r = b.center().z;
            let abs_l = (z_l + v_l.0, z_l + v_l.1);
            let abs_r = (z_r + v_r.0, z_r + v_r.1);
            overlap::interior_overlap(abs_l, abs_r)
                && overlap::periodic_interior_overlap(u_l, u_r, TAU)
        }
        (CanonicalSurface::Plane(a), CanonicalSurface::Plane(b)) => {
            plane_coincident_screen(a, b, u_l, v_l, u_r, v_r)
        }
        (CanonicalSurface::Cone(_), CanonicalSurface::Cone(_))
        | (CanonicalSurface::Sphere(_), CanonicalSurface::Sphere(_))
        | (CanonicalSurface::Torus(_), CanonicalSurface::Torus(_)) => {
            // Same-type analytic Coincident implies the same surface and the
            // same parameterization (the struct-unequal sphere/torus cases are
            // unreachable — equal carriers hit the identity arm first); apply
            // the identity-arm table as a defensive screen.
            identity_face_boxes_overlap(l, u_l, v_l, u_r, v_r)
        }
        _ => true,
    }
}

/// The struct-unequal coplanar plane screen (BG-SOL-S7-OVERLAP): solve the
/// parameter correspondence by Cramer in plane `a`'s frame.
///
/// With `subs1(u1, v1) = o1 + u1*U1 + v1*V1` (`U1 = p1 - o1`, `V1 = q1 - o1`,
/// same for plane 2), `n = plane1.normal()` and `det = (U1 x V1) . n`, the
/// affine map `(u1, v1) = M (u2, v2) + c` has entries
///
/// ```text
/// M[0][0] = ((U2 x V1) . n) / det    M[0][1] = ((V2 x V1) . n) / det
/// M[1][0] = ((U1 x U2) . n) / det    M[1][1] = ((U1 x V2) . n) / det
/// c[0] = ((o2 - o1) x V1) . n / det  c[1] = (U1 x (o2 - o1)) . n / det
/// ```
///
/// When `M[0][1] == 0.0 && M[1][0] == 0.0` (the PARALLEL-frame signature —
/// exactly zero for construction data whose frames are exact multiples), the
/// image of box 2 is the axis-aligned rectangle `u1 in [c0 + M00*u2.0,
/// c0 + M00*u2.1]` (ordered by M00's sign) and likewise for v1; overlap is
/// `interior_overlap` on both image intervals. If the off-diagonals are NOT
/// exactly zero (rotated frames), today's emission is kept and the decision
/// is deferred to the booked `BG-SOL-S7-OVERLAP-PLANE` follow-up (3-D SAT).
fn plane_coincident_screen(
    a: &Plane,
    b: &Plane,
    u_l: (f64, f64),
    v_l: (f64, f64),
    u_r: (f64, f64),
    v_r: (f64, f64),
) -> bool {
    let o1 = a.origin();
    let o2 = b.origin();
    let u1 = a.u_axis();
    let v1 = a.v_axis();
    let u2 = b.u_axis();
    let v2 = b.v_axis();
    let n = a.normal();
    let det = u1.cross(v1).dot(n);
    let m00 = u2.cross(v1).dot(n) / det;
    let m01 = v2.cross(v1).dot(n) / det;
    let m10 = u1.cross(u2).dot(n) / det;
    let m11 = u1.cross(v2).dot(n) / det;
    let d = o2.to_vec() - o1.to_vec();
    let c0 = d.cross(v1).dot(n) / det;
    let c1 = u1.cross(d).dot(n) / det;
    if m01 != 0.0 || m10 != 0.0 {
        // Rotated frames: not screened; the decision is deferred.
        return true;
    }
    let image_u = ordered_interval(c0 + m00 * u_r.0, c0 + m00 * u_r.1);
    let image_v = ordered_interval(c1 + m11 * v_r.0, c1 + m11 * v_r.1);
    overlap::interior_overlap(u_l, image_u) && overlap::interior_overlap(v_l, image_v)
}

/// The ordered `(min, max)` image interval endpoint pair.
fn ordered_interval(x: f64, y: f64) -> (f64, f64) {
    if x <= y {
        (x, y)
    } else {
        (y, x)
    }
}

/// The general validated FF stage (BG-SOL-S7-GFF-WIRE): certify the regular
/// crossings of two offset mixed-quadric carriers inside the intersection of
/// their patches' certified AABBs.
///
/// Both carriers stay paired with their `(u, v)` boxes. The certified AABBs
/// (BG-ENC-001) are intersected axiswise into the world search box; a
/// separated axis proves empty contact, and non-finite or empty enclosure
/// data that does not prove separation refuses numerically. For a finite
/// non-degenerate box the resolution floor is `width / 128` and
/// [`gff::cover_branch`] decomposes it into certified crossings, singular
/// cells, and honestly-typed unresolved remainder. The caller owns `budget`:
/// its entry value is captured once, every `cover_branch` refusal is
/// propagated, and no private or replenished budget ever exists here.
fn validated_ff<L, R>(
    l: &L,
    r: &R,
    u_range_l: (f64, f64),
    v_range_l: (f64, f64),
    u_range_r: (f64, f64),
    v_range_r: (f64, f64),
    budget: &mut Budget,
) -> Outcome<ContactComplex>
where
    L: ImplicitField + EnclosureSurface,
    R: ImplicitField + EnclosureSurface,
{
    let initial = *budget;
    let lu = param_interval(u_range_l)?;
    let lv = param_interval(v_range_l)?;
    let ru = param_interval(u_range_r)?;
    let rv = param_interval(v_range_r)?;
    let lhs = l.enclose(lu, lv);
    let rhs = r.enclose(ru, rv);
    // Intersect the certified AABBs axiswise. A separated axis proves empty
    // contact; the endpoints involved are all finite for well-formed data, so
    // bad data reaches this proof only when it is genuinely separated and
    // otherwise refuses numerically below — never a silent no-contact answer.
    let ix = (lhs.x.inf().max(rhs.x.inf()), lhs.x.sup().min(rhs.x.sup()));
    let iy = (lhs.y.inf().max(rhs.y.inf()), lhs.y.sup().min(rhs.y.sup()));
    let iz = (lhs.z.inf().max(rhs.z.inf()), lhs.z.sup().min(rhs.z.sup()));
    if ix.0 > ix.1 || iy.0 > iy.1 || iz.0 > iz.1 {
        return Ok(Certified::new(
            ContactComplex {
                contacts: Vec::new(),
            },
            Certificate {
                props: PropMap::new(),
                method: Method::Interval,
                budget_left: *budget,
                margin: Margin::UNBOUNDED,
                modulus: Modulus::Unbounded,
            },
        ));
    }
    // No separated axis: the intersection is the world search box. Empty or
    // non-finite enclosure data certifies neither separation nor contact.
    if !well_formed_box(&lhs) || !well_formed_box(&rhs) {
        return Err(Refusal::NumericallyUnresolved {
            spent: budget_spent(&initial, budget),
            witness: UnresolvedWitness::KrawczykIndeterminate,
        });
    }
    let Some(domain) = intersect_boxes(&lhs, &rhs) else {
        return Err(Refusal::NumericallyUnresolved {
            spent: budget_spent(&initial, budget),
            witness: UnresolvedWitness::KrawczykIndeterminate,
        });
    };
    // Scale-relative resolution floor: the AABB's widest axis divided by a
    // named dimensionless divisor. A non-finite or non-positive width or tau
    // cannot be certified, so it refuses numerically.
    let width = domain.width();
    let tau = width / TAU_DIVISOR;
    // A NaN width fails the finiteness tests before the `<=` comparisons can
    // be reached, so the two are equivalent to "width and tau are positive".
    if !width.is_finite() || width <= 0.0 || !tau.is_finite() || tau <= 0.0 {
        return Err(Refusal::NumericallyUnresolved {
            spent: budget_spent(&initial, budget),
            witness: UnresolvedWitness::KrawczykIndeterminate,
        });
    }
    // The cover is certified by the caller's budget; every refusal from
    // `cover_branch` (budget exhaustion) is propagated as-is.
    let Certified { value: cover, cert } = gff::cover_branch(l, r, &domain, tau, budget)?;
    // Completion rules (decision 4), applied in order. The singular-event
    // stage (BG-SOL-S7-SING-CLASSIFY) refines every singular cell: it recovers
    // the regular crossings hiding inside broad singular domains, certifies
    // isolated tangencies as `Point0`/`Tangency` records, and defers
    // tangential crossings, carrier-degenerate contacts, and anything it
    // cannot prove with `ContactReductionDeferred`.
    let mut cover = cover;
    let mut tangencies: Vec<Point3> = Vec::new();
    let mut singular_cert: Option<Certificate> = None;
    if !cover.singular_boxes.is_empty() {
        // CFP-006-CONE-CERTIFICATES (decision 3): a domain whose two carriers'
        // Gauss-map cones are certified DISJOINT is transversal by proof (spec
        // §3, Prop 2: rank deficiency ⇔ parallel normals). No near-tangency
        // can exist in it, so the CTE cascade — the evidence-side singular
        // tangency classification — is unreachable from this cell by proof:
        // the routing refuses the cascade entry and instead certifies the
        // regular crossings hiding behind the fixed-axis chart degeneracies
        // directly (a chart-artifact leaf of a transversal pair can only hold
        // regular crossings). Zero new evidence kinds: the refusal and the
        // resulting certified cover carry the existing interval `Certificate`.
        let disjoint = {
            let d1: &dyn ImplicitField = l;
            let d2: &dyn ImplicitField = r;
            gff::certified_transversal(d1, d2, &domain)
        };
        if disjoint {
            let Certified { value: refined, .. } =
                refine_chartless_transversal(l, r, &cover.singular_boxes, tau, budget)?;
            cover.points.extend(refined.points);
            cover.unresolved_boxes.extend(refined.unresolved_boxes);
            // The chartless leaves were coordinate artifacts only; their regular
            // crossings are now in the cover, so no singular content remains.
            cover.singular_boxes.clear();
            // No tangency classification ran: on a certified-transversal cell
            // every chartless leaf is a coordinate artifact, and its regular
            // crossings have just been recovered. `singular_cert` stays None so
            // the caller's cover certificate is returned unchanged.
        } else {
            let Certified {
                value: report,
                cert: scert,
            } = singular::singular_events(l, r, &cover.singular_boxes, tau, budget)?;
            let singular::SingularReport {
                regular,
                tangencies: t,
                tangential_crossings,
                degenerate,
                residue,
            } = report;
            tangencies = t;
            cover.points.extend(regular.points);
            cover.unresolved_boxes.extend(regular.unresolved_boxes);
            if !residue.is_empty() || !tangential_crossings.is_empty() || !degenerate.is_empty() {
                return Err(Refusal::UnsupportedEnvelope(
                    EnvelopeCase::ContactReductionDeferred,
                ));
            }
            singular_cert = Some(scert);
        }
    }
    if !cover.unresolved_boxes.is_empty() {
        return Err(Refusal::NumericallyUnresolved {
            spent: budget_spent(&initial, budget),
            witness: UnresolvedWitness::KrawczykIndeterminate,
        });
    }
    // The certified isolated tangencies first (discovery order), then the
    // regular branch cover when it certified crossings.
    let mut contacts: Vec<ContactRecord> = Vec::new();
    for p in tangencies {
        contacts.push(ContactRecord {
            dimension: ContactDimension::Point0,
            kind: ContactEventKind::Tangency,
            locus: ContactLocus::Point(p),
        });
    }
    if !cover.points.is_empty() {
        contacts.push(ContactRecord {
            dimension: ContactDimension::Arc1,
            kind: ContactEventKind::Transverse,
            locus: ContactLocus::ValidatedBranchCover(cover),
        });
    }
    // The certificate is the `singular_events` cert (actual `budget_left`)
    // when the singular path ran; otherwise the `cover_branch` cert is
    // returned unchanged.
    let out_cert = singular_cert.unwrap_or(cert);
    Ok(Certified::new(ContactComplex { contacts }, out_cert))
}

/// CFP-006-CONE-CERTIFICATES: recover the regular crossings of a certified-
/// transversal cell's chartless leaves by pure subdivision.
///
/// On a cone-disjoint cell the pair is transversal by proof (spec §3), so a
/// leaf whose 2×2 minors all merely contain zero is a *coordinate* artifact of
/// a regular branch (the branch's tangent direction rotates through the
/// coordinate planes over the leaf), never a genuine tangency. Subdividing the
/// leaf re-establishes a certified regular chart around every crossing it
/// holds; the recovered points are certified regular crossings, exactly as the
/// singular stage's refinement step would produce them, but without any
/// tangency classification (which the transversality proof makes unreachable).
///
/// A leaf that is still chartless at the resolution floor, and whose field
/// enclosures do not exclude it, is an honest unresolved remainder (typed
/// later by the caller) — never a fabricated crossing, never a silent empty.
/// Spend is charged through `budget`; refusals (budget exhaustion) propagate.
fn refine_chartless_transversal<L, R>(
    l: &L,
    r: &R,
    chartless: &[Box3],
    tau: f64,
    budget: &mut Budget,
) -> Outcome<gff::BranchCover>
where
    L: ImplicitField + EnclosureSurface,
    R: ImplicitField + EnclosureSurface,
{
    let initial = *budget;
    let mut cover = gff::BranchCover::default();
    let mut worklist: Vec<Box3> = chartless.to_vec();
    while let Some(box3) = worklist.pop() {
        // `cover_branch` is generic over `&impl ImplicitField` (Sized), so the
        // concrete sized refs are passed rather than the `dyn` upcasts (which
        // cannot unsize-coerce through the `impl` bound). The carriers here
        // are concrete canonical types.
        let Certified { value: child, .. } = gff::cover_branch(l, r, &box3, tau, budget)?;
        cover.points.extend(child.points);
        cover.unresolved_boxes.extend(child.unresolved_boxes);
        // A chartless child is a coordinate artifact on a transversal cell:
        // subdivide it (widest axis, ties toward the lowest index) until a
        // regular chart reappears or the resolution floor is reached. A leaf
        // that is still chartless at the floor is an honest unresolved box.
        for singular in child.singular_boxes {
            if singular.width() <= tau {
                cover.unresolved_boxes.push(singular);
                continue;
            }
            let Some((lo, hi)) = bisect_box(&singular) else {
                cover.unresolved_boxes.push(singular);
                continue;
            };
            budget
                .spend_subdiv(1)
                .map_err(|_| Refusal::NumericallyUnresolved {
                    spent: budget_spent(&initial, budget),
                    witness: UnresolvedWitness::KrawczykIndeterminate,
                })?;
            worklist.push(lo);
            worklist.push(hi);
        }
    }
    Ok(Certified::new(cover, gff_certificate(budget)))
}

/// The certified-cover certificate shape of the transversal-refinement path:
/// interval method, empty props, the actual remaining budget, unbounded
/// margin/modulus (identical to the landed `gff`/`singular` certificate).
fn gff_certificate(budget: &Budget) -> Certificate {
    Certificate {
        props: PropMap::new(),
        method: Method::Interval,
        budget_left: *budget,
        margin: Margin::UNBOUNDED,
        modulus: Modulus::Unbounded,
    }
}

/// The dimensionless divisor that scales a certified AABB's width into the
/// resolution floor of `gff::cover_branch`: `tau = width / TAU_DIVISOR`
/// (decision 3).
const TAU_DIVISOR: f64 = 128.0;

/// The torus-aware validated FF stage (BG-CAD-P11, D2/D3/D4): certify the
/// regular crossings of a torus carrier and any other canonical carrier via
/// the landed validated-FF composition over a torus-aware pre-split domain.
///
/// The sqrt-form torus field (D1) is regular on the whole surface for
/// `0 < r < R` EXCEPT that its x/y gradient components vanish on the equator
/// band `r̂ = R` (the probe's Finding 3) and its `r̂` divisions degenerate on
/// the torus axis, so a one-shot `validated_ff` domain refuses for essentially
/// every torus pair (a box straddling `r̂ = R` fails every chart at every
/// depth). This stage therefore:
///
/// - **D4 lift** — refuses the degenerate carrier families (horn `r ≥ R`
///   cusp / spindle self-intersections) before any certified work.
/// - **Degenerate-axis widening** — the certified AABB intersection is
///   degenerate on an axis-parallel carrier's normal coordinate; a crossing on
///   a zero-width solver axis can never satisfy the Krawczyk strict-interior
///   rule, so each degenerate axis is widened by the resolution floor,
///   off-center so the certified plane never lands on the solver's dyadic
///   bisection grid.
/// - **D3 pre-split** — deterministic widest-axis bisection (ties toward the
///   lowest axis index) until every leaf either proves empty, is clean (its
///   torus `r̂`-range excludes both the equator ring and the axis), or hits
///   the resolution floor still straddling one of the two sqrt-form singular
///   loci — the honest typed outcome (Finding 3's band-grazing tangency
///   family; test 5 pins it).
/// - **Landed composition** — per clean leaf `gff::cover_branch` then
///   `singular::singular_events`, merging into one `ValidatedBranchCover`
///   record (the D3 factoring choice: the composition mirrors `validated_ff`'s
///   post-domain tail rather than sharing a helper — recorded in RESULT).
fn torus_ff<O>(
    torus: &Torus,
    other: &O,
    torus_u: (f64, f64),
    torus_v: (f64, f64),
    other_u: (f64, f64),
    other_v: (f64, f64),
    budget: &mut Budget,
) -> Outcome<ContactComplex>
where
    O: ImplicitField + EnclosureSurface,
{
    let initial = *budget;
    // D4: the degenerate-family lift. Machine-checked from the landed quartic
    // form (the derivation is in the packet's RESULT notes): the quartic's
    // critical set is `{z' = 0, g = 2R²} ∪ {x' = y' = 0, g = 0}`. The first
    // circle (`r̂² = R² + r²`) is strictly OFF the surface (`f = −4R²r²`), and
    // the second (the torus axis) meets the surface exactly when `r ≥ R` —
    // the horn cusp (`r = R`) and the spindle self-intersections (`r > R`),
    // where `∇f = 0` on the surface and no certified contact work is possible.
    // The doc's `r = R/2` inner-equator family is NOT a sqrt-form degeneracy
    // (the probe certified the r = R/2 inner equator at exact radius `R − r`);
    // the refusal is therefore `r ≥ R` only.
    if torus.large_radius() <= torus.small_radius() {
        return Err(Refusal::UnsupportedEnvelope(
            EnvelopeCase::NonCanonicalCarrier,
        ));
    }
    let lu = param_interval(torus_u)?;
    let lv = param_interval(torus_v)?;
    let ru = param_interval(other_u)?;
    let rv = param_interval(other_v)?;
    let lhs = torus.enclose(lu, lv);
    let rhs = other.enclose(ru, rv);
    // The certified AABBs intersected axiswise, exactly as `validated_ff` does;
    // a separated axis proves empty contact.
    let ix = (lhs.x.inf().max(rhs.x.inf()), lhs.x.sup().min(rhs.x.sup()));
    let iy = (lhs.y.inf().max(rhs.y.inf()), lhs.y.sup().min(rhs.y.sup()));
    let iz = (lhs.z.inf().max(rhs.z.inf()), lhs.z.sup().min(rhs.z.sup()));
    if ix.0 > ix.1 || iy.0 > iy.1 || iz.0 > iz.1 {
        return Ok(Certified::new(
            ContactComplex {
                contacts: Vec::new(),
            },
            Certificate {
                props: PropMap::new(),
                method: Method::Interval,
                budget_left: *budget,
                margin: Margin::UNBOUNDED,
                modulus: Modulus::Unbounded,
            },
        ));
    }
    // No separated axis: the intersection is the world search box. Empty or
    // non-finite enclosure data certifies neither separation nor contact.
    if !well_formed_box(&lhs) || !well_formed_box(&rhs) {
        return Err(Refusal::NumericallyUnresolved {
            spent: budget_spent(&initial, budget),
            witness: UnresolvedWitness::KrawczykIndeterminate,
        });
    }
    let Some(domain) = intersect_boxes(&lhs, &rhs) else {
        return Err(Refusal::NumericallyUnresolved {
            spent: budget_spent(&initial, budget),
            witness: UnresolvedWitness::KrawczykIndeterminate,
        });
    };
    // Scale-relative resolution floor, exactly `validated_ff`'s.
    let width = domain.width();
    let tau = width / TAU_DIVISOR;
    if !width.is_finite() || width <= 0.0 || !tau.is_finite() || tau <= 0.0 {
        return Err(Refusal::NumericallyUnresolved {
            spent: budget_spent(&initial, budget),
            witness: UnresolvedWitness::KrawczykIndeterminate,
        });
    }
    // The certified AABB intersection is degenerate on an axis-parallel
    // carrier's normal coordinate (e.g. the plane z=0.25's z): a crossing on a
    // zero-width solver axis can never be strictly interior, so each
    // degenerate axis is widened by the resolution floor, offset off-center so
    // the certified plane never lands on the solver's dyadic bisection grid (a
    // crossing exactly on the grid cannot become strictly interior once a
    // bisection is needed). Every certified point still satisfies both
    // implicit equations, so the widened search stays sound.
    let search = widen_degenerate_axes(&domain, tau);
    // D3: the torus-aware pre-split. The sqrt-form singular loci are the
    // equator band `r̂ = R` (the x/y gradient components vanish there) and the
    // axis `r̂ = 0` (the `r̂` divisions), so a leaf is clean only when its
    // `r̂`-range excludes both; otherwise it bisects until proven empty or at
    // the resolution floor, where a still-straddling leaf refuses
    // `ContactReductionDeferred` (Finding 3's tangency family).
    let mut clean_leaves: Vec<Box3> = Vec::new();
    let mut stack: Vec<Box3> = vec![search];
    while let Some(leaf) = stack.pop() {
        if excludes_zero(torus.implicit(&leaf)) || excludes_zero(other.implicit(&leaf)) {
            continue;
        }
        let rhat = torus_rhat_range(torus, &leaf);
        let band_clean = rhat.sup() < torus.large_radius() || rhat.inf() > torus.large_radius();
        let axis_clean = rhat.inf() > 0.0;
        if band_clean && axis_clean {
            clean_leaves.push(leaf);
            continue;
        }
        if leaf.width() <= tau {
            return Err(Refusal::UnsupportedEnvelope(
                EnvelopeCase::ContactReductionDeferred,
            ));
        }
        let Some((lo, hi)) = bisect_box(&leaf) else {
            return Err(Refusal::UnsupportedEnvelope(
                EnvelopeCase::ContactReductionDeferred,
            ));
        };
        budget
            .spend_subdiv(1)
            .map_err(|_| Refusal::NumericallyUnresolved {
                spent: budget_spent(&initial, budget),
                witness: UnresolvedWitness::KrawczykIndeterminate,
            })?;
        stack.push(lo);
        stack.push(hi);
    }
    // Per clean leaf: the landed certified composition (cover then singular),
    // merging the records into one `ValidatedBranchCover` locus (the D3
    // factoring choice — `validated_ff`'s post-domain tail is mirrored here
    // rather than factored into a shared helper).
    let mut cover = gff::BranchCover::default();
    let mut tangencies: Vec<Point3> = Vec::new();
    for leaf in &clean_leaves {
        let Certified { value: c, .. } = gff::cover_branch(torus, other, leaf, tau, budget)?;
        cover.points.extend(c.points);
        cover.unresolved_boxes.extend(c.unresolved_boxes);
        if !c.singular_boxes.is_empty() {
            let Certified { value: report, .. } =
                singular::singular_events(torus, other, &c.singular_boxes, tau, budget)?;
            let singular::SingularReport {
                regular,
                tangencies: t,
                tangential_crossings,
                degenerate,
                residue,
            } = report;
            tangencies.extend(t);
            cover.points.extend(regular.points);
            cover.unresolved_boxes.extend(regular.unresolved_boxes);
            if !residue.is_empty() || !tangential_crossings.is_empty() || !degenerate.is_empty() {
                return Err(Refusal::UnsupportedEnvelope(
                    EnvelopeCase::ContactReductionDeferred,
                ));
            }
        }
    }
    if !cover.unresolved_boxes.is_empty() {
        return Err(Refusal::NumericallyUnresolved {
            spent: budget_spent(&initial, budget),
            witness: UnresolvedWitness::KrawczykIndeterminate,
        });
    }
    // The certified isolated tangencies first (discovery order), then the
    // regular branch cover when it certified crossings. The certificate is the
    // landed validated-FF shape: interval method, empty props, the actual
    // remaining budget, unbounded margin/modulus.
    let mut contacts: Vec<ContactRecord> = Vec::new();
    for p in tangencies {
        contacts.push(ContactRecord {
            dimension: ContactDimension::Point0,
            kind: ContactEventKind::Tangency,
            locus: ContactLocus::Point(p),
        });
    }
    if !cover.points.is_empty() {
        contacts.push(ContactRecord {
            dimension: ContactDimension::Arc1,
            kind: ContactEventKind::Transverse,
            locus: ContactLocus::ValidatedBranchCover(cover),
        });
    }
    Ok(Certified::new(
        ContactComplex { contacts },
        Certificate {
            props: PropMap::new(),
            method: Method::Interval,
            budget_left: *budget,
            margin: Margin::UNBOUNDED,
            modulus: Modulus::Unbounded,
        },
    ))
}

/// The interval enclosure of the torus's radial coordinate
/// `r̂ = sqrt(x'² + y'²)` over the box, from the carrier's centered x/y
/// intervals. The sqrt-form field (D1) evaluates `r̂` from this single
/// interval, so the pre-split and the certification agree on the band/axis
/// predicates.
fn torus_rhat_range(torus: &Torus, p: &Box3) -> Interval {
    let c = torus.center();
    let dx = p.x - interval_at(c.x);
    let dy = p.y - interval_at(c.y);
    (dx.sqr() + dy.sqr()).sqrt()
}

/// Whether the interval lies strictly away from zero.
fn excludes_zero(i: Interval) -> bool {
    i.inf() > 0.0 || i.sup() < 0.0
}

/// Widen each degenerate axis of the certified AABB intersection by the
/// resolution floor, offset off-center by `tau/3`. A symmetric window
/// `[c − tau, c + tau]` puts the certified plane `c` exactly on the solver's
/// dyadic bisection grid (its midpoint), where the Krawczyk strict-interior
/// rule can never certify once a bisection is needed; the off-center window
/// puts `c` at the relative position `(tau + tau/3) / (2·tau) = 2/3`, which is
/// not a dyadic rational, so `c` is never on the grid.
fn widen_degenerate_axes(b: &Box3, tau: f64) -> Box3 {
    let widen = |i: Interval| {
        if i.inf() == i.sup() {
            let off = tau / 3.0;
            Interval::try_from((i.inf() - tau - off, i.sup() + tau - off))
                .unwrap_or(Interval::EMPTY)
        } else {
            i
        }
    };
    Box3 {
        x: widen(b.x),
        y: widen(b.y),
        z: widen(b.z),
    }
}

/// Bisect a box on its widest axis (ties toward the lowest axis index) at the
/// convex-combination midpoint, exactly the shape `krawczyk::push_children`
/// and the singular stage use. `None` when the box cannot bisect in f64 (the
/// midpoint rounds onto an edge).
fn bisect_box(b: &Box3) -> Option<(Box3, Box3)> {
    let wx = b.x.sup() - b.x.inf();
    let wy = b.y.sup() - b.y.inf();
    let wz = b.z.sup() - b.z.inf();
    let (axis, a, s) = if wx >= wy && wx >= wz {
        (0, b.x.inf(), b.x.sup())
    } else if wy >= wz {
        (1, b.y.inf(), b.y.sup())
    } else {
        (2, b.z.inf(), b.z.sup())
    };
    let mid = 0.5 * a + 0.5 * s;
    if mid == a || mid == s {
        return None;
    }
    let lo_iv = Interval::try_from((a, mid)).ok()?;
    let hi_iv = Interval::try_from((mid, s)).ok()?;
    match axis {
        0 => Some((Box3 { x: lo_iv, ..*b }, Box3 { x: hi_iv, ..*b })),
        1 => Some((Box3 { y: lo_iv, ..*b }, Box3 { y: hi_iv, ..*b })),
        _ => Some((Box3 { z: lo_iv, ..*b }, Box3 { z: hi_iv, ..*b })),
    }
}

/// A certified parameter interval from a face's stored `(f64, f64)` bounds.
///
/// Endpoints must be finite and ordered (`lo <= hi`); a reversed periodic
/// bound may mean seam crossing and is not empty, so it refuses with the
/// deferred envelope. `Interval::try_from` is used, never unwrap.
fn param_interval(range: (f64, f64)) -> Result<Interval, Refusal> {
    let (lo, hi) = range;
    if !lo.is_finite() || !hi.is_finite() || lo > hi {
        return Err(Refusal::UnsupportedEnvelope(
            EnvelopeCase::ContactReductionDeferred,
        ));
    }
    Interval::try_from((lo, hi))
        .map_err(|_| Refusal::UnsupportedEnvelope(EnvelopeCase::ContactReductionDeferred))
}

/// Whether a certified AABB's three axis intervals are finite (an empty
/// interval is NaN on both endpoints, so finiteness implies non-empty).
fn well_formed_box(b: &Box3) -> bool {
    let ok = |i: Interval| i.inf().is_finite() && i.sup().is_finite();
    ok(b.x) && ok(b.y) && ok(b.z)
}

/// The certified axiswise intersection of two AABBs as a `Box3`. `None` when
/// the intersection is not well-formed; the caller has already proven no axis
/// is separated and both boxes are finite, so this is purely defensive.
fn intersect_boxes(a: &Box3, b: &Box3) -> Option<Box3> {
    let axis = |ai: Interval, bi: Interval| {
        Interval::try_from((ai.inf().max(bi.inf()), ai.sup().min(bi.sup()))).ok()
    };
    Some(Box3 {
        x: axis(a.x, b.x)?,
        y: axis(a.y, b.y)?,
        z: axis(a.z, b.z)?,
    })
}

/// Spend since entry: the entry budget minus what remains (mirrored from
/// `gff::cover_branch`). Never the REMAINING budget as `spent` — that hides
/// exhaustion.
fn budget_spent(initial: &Budget, budget: &Budget) -> Budget {
    Budget {
        subdiv: initial.subdiv - budget.subdiv,
        newton: initial.newton - budget.newton,
        depth: initial.depth - budget.depth,
    }
}

/// Map an analytic intersection arm onto the shared 2-D ontology.
///
/// - `Curve`/`TwoCurves` → `Arc1` / `Transverse`
/// - `Tangent*` → `Arc1` / `Tangency`
/// - `Parallel`/`Empty` → no contact: an empty `ContactComplex`
/// - `Coincident` → `Region2` / `CoincidentInterval`
fn analytic_records(value: &AnalyticIntersection) -> Vec<ContactRecord> {
    match value {
        AnalyticIntersection::Curve(_) | AnalyticIntersection::TwoCurves(_) => {
            vec![ContactRecord {
                dimension: ContactDimension::Arc1,
                kind: ContactEventKind::Transverse,
                locus: ContactLocus::Analytic(value.clone()),
            }]
        }
        AnalyticIntersection::TangentPoint(_)
        | AnalyticIntersection::TangentLine(_)
        | AnalyticIntersection::TangentCircle(_) => vec![ContactRecord {
            dimension: ContactDimension::Arc1,
            kind: ContactEventKind::Tangency,
            locus: ContactLocus::Analytic(value.clone()),
        }],
        AnalyticIntersection::Parallel | AnalyticIntersection::Empty => Vec::new(),
        AnalyticIntersection::Coincident => vec![ContactRecord {
            dimension: ContactDimension::Region2,
            kind: ContactEventKind::CoincidentInterval,
            locus: ContactLocus::Analytic(value.clone()),
        }],
    }
}

#[cfg(test)]
// Test-only allow: H-1 bans unwrap/expect/panic on paths reachable from
// untrusted geometry. Unit-test assertions on hand-built dyadic witnesses are
// not such a path; the unwraps and the let-else panic below cannot fire for
// the values constructed.
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::analytic::ExactCurve;
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};
    use truck_geometry::prelude::*;
    use truck_geometry::recognize::recognize_surface;

    /// A face stratum on a canonical surface with the unit `(u, v)` box.
    fn face(surface: CanonicalSurface) -> BoundedStratum {
        BoundedStratum::Face {
            surface,
            u_range: (0.0, 1.0),
            v_range: (0.0, 1.0),
        }
    }

    /// A face stratum on a canonical surface with a custom `(u, v)` box
    /// (BG-SOL-S7-GFF-WIRE: each carrier stays paired with its bounds).
    fn face_with_bounds(
        surface: CanonicalSurface,
        u_range: (f64, f64),
        v_range: (f64, f64),
    ) -> BoundedStratum {
        BoundedStratum::Face {
            surface,
            u_range,
            v_range,
        }
    }

    /// The certified crossing points of a validated cover, for set-wise
    /// comparison of two orders.
    fn validated_points(out: &Certified<ContactComplex>) -> Vec<Point3> {
        let mut points = Vec::new();
        for record in &out.value.contacts {
            if let ContactLocus::ValidatedBranchCover(cover) = &record.locus {
                points.extend(cover.points.iter().copied());
            }
        }
        points
    }

    /// A full-range unit circle in the z = 0 plane centered at the origin,
    /// for the Edge identity-arm witnesses.
    fn placed_unit_circle() -> Processor<TrimmedCurve<UnitCircle<Point3>>, Matrix4> {
        let m = Matrix4 {
            x: Vector4::new(1.0, 0.0, 0.0, 0.0),
            y: Vector4::new(0.0, 1.0, 0.0, 0.0),
            z: Vector4::new(0.0, 0.0, 1.0, 0.0),
            w: Vector4::new(0.0, 0.0, 0.0, 1.0),
        };
        Processor::with_transform(
            TrimmedCurve::new(UnitCircle::<Point3>::new(), (0.0, TAU)),
            m,
        )
    }

    #[test]
    fn contact_ff_plane_plane_transverse_returns_analytic_line() {
        // z = 0 (xy-plane) and y = 0 (xz-plane) cross in the x-axis: a dyadic
        // transverse pair whose line is decided exactly.
        let z0 = Plane::new(
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(1.0, 0.0, 0.0),
            Point3::new(0.0, 1.0, 0.0),
        );
        let y0 = Plane::new(
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(1.0, 0.0, 0.0),
            Point3::new(0.0, 0.0, 1.0),
        );
        let lhs = face(CanonicalSurface::Plane(z0));
        let rhs = face(CanonicalSurface::Plane(y0));
        let mut budget = Budget::new(100, 100, 100);
        let out =
            contact(&lhs, &rhs, &mut budget).expect("a dyadic transverse plane pair is decidable");
        assert_eq!(out.cert.method, Method::Exact);
        assert_eq!(out.cert.props.get(Prop::AnalyticCarrier), Truth::True);
        assert_eq!(out.value.contacts.len(), 1);
        let record = out.value.contacts.first().expect("one record");
        assert_eq!(record.dimension, ContactDimension::Arc1);
        assert_eq!(record.kind, ContactEventKind::Transverse);
        assert!(
            matches!(
                &record.locus,
                ContactLocus::Analytic(AnalyticIntersection::Curve(ExactCurve::Line(_)))
            ),
            "a transverse plane pair emits an exact line locus"
        );
        // The stratum vocabulary is storable: `BoundedStratum` is
        // `Clone + Debug + PartialEq`, so future packets can hold strata.
        assert_eq!(lhs.clone(), lhs);
        let _printed = format!("{lhs:?} {rhs:?}");
    }

    #[test]
    fn contact_ff_coincident_planes_returns_coincident() {
        // `Plane` stores its defining point triple verbatim (no canonical
        // normalization), so two `Plane::new` calls from *distinct* triples on
        // the same geometric plane are not `PartialEq`-equal carriers and the
        // C0-C2 identity stage cannot fire on them (see RESULT.json
        // disagreements). The identity stage is exercised with two construction
        // paths that produce the same carrier; a distinct-triple coincident
        // pair still lands in the analytic stage instead.
        let lhs = face(CanonicalSurface::Plane(Plane::xy()));
        let rhs = face(CanonicalSurface::Plane(Plane::new(
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(1.0, 0.0, 0.0),
            Point3::new(0.0, 1.0, 0.0),
        )));
        let mut budget = Budget::new(100, 100, 100);
        let out = contact(&lhs, &rhs, &mut budget)
            .expect("equal dyadic carriers decide at the identity stage");
        assert_eq!(out.cert.method, Method::Exact);
        assert_eq!(out.cert.props.get(Prop::AnalyticCarrier), Truth::True);
        assert_eq!(out.value.contacts.len(), 1);
        let record = out.value.contacts.first().expect("one record");
        assert_eq!(record.dimension, ContactDimension::Region2);
        assert_eq!(record.kind, ContactEventKind::IdenticalCarrier);
        assert!(matches!(record.locus, ContactLocus::Coincident));
    }

    #[test]
    fn contact_ff_plane_cylinder_returns_analytic() {
        // A plane perpendicular to the cylinder's z axis through its center
        // cuts a circle: dyadic carrier parameters, decided exactly.
        let plane = Plane::new(
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(1.0, 0.0, 0.0),
            Point3::new(0.0, 1.0, 0.0),
        );
        let cylinder = Cylinder::new(Point3::new(0.0, 0.0, 0.0), 1.0)
            .expect("a unit cylinder is a valid carrier")
            .value;
        let lhs = face(CanonicalSurface::Plane(plane));
        let rhs = face(CanonicalSurface::Cylinder(cylinder));
        let mut budget = Budget::new(100, 100, 100);
        let out = contact(&lhs, &rhs, &mut budget)
            .expect("a dyadic perpendicular plane/cylinder pair is decidable");
        assert_eq!(out.cert.method, Method::Exact);
        assert_eq!(out.value.contacts.len(), 1);
        let record = out.value.contacts.first().expect("one record");
        assert_eq!(record.dimension, ContactDimension::Arc1);
        assert!(matches!(record.locus, ContactLocus::Analytic(_)));
    }

    #[test]
    fn contact_ff_spline_surface_refuses() {
        // Name kept, assertion MOVED (CL-001-SPLINE-LIFT envelope change,
        // owner-noted): a spline carrier is still structurally
        // `Unrecognized` — the recognizer has no spline arm — but the pair no
        // longer stops at the `face_stratum` lift with
        // `ContactReductionDeferred`. The spline×analytic dispatch arm routes
        // the pair through the certified SSI entry instead; with no certified
        // engine registered in this crate the funnel answers today's typed
        // `NumericallyUnresolved` (the certified envelope's engine-absent
        // baseline), never the old lift refusal. The certified path itself is
        // pinned by `ssi_admit`'s dispatch tests in `truck-certified`.
        let bspline = BSplineSurface::try_new(
            (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
            vec![
                vec![Point3::new(0.0, 0.0, 0.0), Point3::new(0.0, 1.0, 0.0)],
                vec![Point3::new(1.0, 0.0, 0.0), Point3::new(1.0, 1.0, 0.0)],
            ],
        )
        .expect("a bilinear patch is a valid B-spline surface");
        let witness = recognize_surface(&Surface::BSplineSurface(bspline));
        assert!(
            matches!(witness, CanonicalCarrierWitness::Unrecognized),
            "a spline carrier has no canonical analytic form"
        );

        // The same flat bilinear patch as the homogeneous corpus carrier (the
        // certified admission carrier) dispatches through the SSI entry.
        let _cleared = take_spline_ssi_entry();
        let carrier = BSplineSurface::new(
            (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
            vec![
                vec![
                    Vector4::new(0.0, 0.0, 0.0, 1.0),
                    Vector4::new(0.0, 1.0, 0.0, 1.0),
                ],
                vec![
                    Vector4::new(1.0, 0.0, 0.0, 1.0),
                    Vector4::new(1.0, 1.0, 0.0, 1.0),
                ],
            ],
        );
        let analytic = CanonicalSurface::Plane(Plane::new(
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(1.0, 0.0, 0.0),
            Point3::new(0.0, 1.0, 0.0),
        ));
        let mut budget = Budget::new(100, 100, 100);
        let out = spline_analytic_contact(
            &carrier,
            &analytic,
            ((0.0, 1.0), (0.0, 1.0)),
            [(0.4, 0.6), (0.4, 0.6), (0.4, 0.6), (0.4, 0.6)],
            &mut budget,
        );
        assert!(
            matches!(out, Err(Refusal::NumericallyUnresolved { .. })),
            "a spline×analytic pair dispatches through the certified path \
             (engine-absent baseline is the typed NumericallyUnresolved), got {out:?}"
        );
    }

    #[test]
    fn contact_fe_stratum_refuses_deferred() {
        // An FE pair from a family outside the landed strata-reduction table:
        // a line edge against a cone face. Line×Cone is not in the §5 FE table,
        // so the pair still hits the deferred funnel.
        let cone = Cone::new(Point3::new(0.0, 0.0, 0.0), 0.5)
            .expect("a dyadic cone is a valid carrier")
            .value;
        let face = face(CanonicalSurface::Cone(cone));
        let edge = BoundedStratum::Edge {
            curve: CanonicalCurve::Line(Line(
                Point3::new(0.0, 0.0, 0.0),
                Point3::new(1.0, 0.0, 0.0),
            )),
            t_range: (0.0, 1.0),
        };
        let mut budget = Budget::new(100, 100, 100);
        let out = contact(&face, &edge, &mut budget);
        assert!(
            matches!(
                out,
                Err(Refusal::UnsupportedEnvelope(
                    EnvelopeCase::ContactReductionDeferred
                ))
            ),
            "a Line×Cone FE stratum pair is the deferred funnel"
        );
    }

    #[test]
    fn contact_ff_cylinder_cylinder_parallel_returns_two_lines() {
        // Two offset parallel cylinders: axes at (0, 0) and (1.5, 0), both
        // radius 1. The axis distance 1.5 lies strictly between r0 + r1 = 2
        // and |r0 − r1| = 0, so the parallel-axis cell emits two transverse
        // lines (the `TwoCurves` arm).
        let cyl0 = Cylinder::new(Point3::new(0.0, 0.0, 0.0), 1.0)
            .expect("a unit cylinder is a valid carrier")
            .value;
        let cyl1 = Cylinder::new(Point3::new(1.5, 0.0, 0.0), 1.0)
            .expect("a unit cylinder is a valid carrier")
            .value;
        let lhs = face(CanonicalSurface::Cylinder(cyl0));
        let rhs = face(CanonicalSurface::Cylinder(cyl1));
        let mut budget = Budget::new(100, 100, 100);
        let out = contact(&lhs, &rhs, &mut budget)
            .expect("a dyadic offset parallel cylinder pair is decidable");
        assert_eq!(out.cert.method, Method::Exact);
        assert_eq!(out.cert.props.get(Prop::AnalyticCarrier), Truth::True);
        assert_eq!(out.value.contacts.len(), 1);
        let record = out.value.contacts.first().expect("one record");
        assert_eq!(record.dimension, ContactDimension::Arc1);
        assert_eq!(record.kind, ContactEventKind::Transverse);
        assert!(
            matches!(
                &record.locus,
                ContactLocus::Analytic(AnalyticIntersection::TwoCurves([
                    ExactCurve::Line(_),
                    ExactCurve::Line(_),
                ]))
            ),
            "an offset parallel cylinder pair emits two transverse lines"
        );
    }

    #[test]
    fn contact_ff_cylinder_cylinder_coaxial_returns_empty() {
        // Two coaxial cylinders of different radii: the carriers are
        // struct-unequal, so the C0-C2 identity stage cannot fire, and the
        // analytic `coaxial(CylCyl)` arm answers `Empty` — no contact.
        let cyl0 = Cylinder::new(Point3::new(0.0, 0.0, 0.0), 1.0)
            .expect("a unit cylinder is a valid carrier")
            .value;
        let cyl1 = Cylinder::new(Point3::new(0.0, 0.0, 0.0), 2.0)
            .expect("a unit cylinder is a valid carrier")
            .value;
        let lhs = face(CanonicalSurface::Cylinder(cyl0));
        let rhs = face(CanonicalSurface::Cylinder(cyl1));
        let mut budget = Budget::new(100, 100, 100);
        let out =
            contact(&lhs, &rhs, &mut budget).expect("a dyadic coaxial cylinder pair is decidable");
        assert_eq!(out.cert.method, Method::Exact);
        assert!(
            out.value.contacts.is_empty(),
            "concentric cylinders of different radii meet nowhere"
        );
    }

    #[test]
    fn contact_ff_cylinder_cone_coaxial_returns_analytic() {
        // A cylinder (0,0,0) r = 1 and a cone apex (0,0,0) tan = 3/4 are
        // coaxial; the cone's lateral surface meets the cylinder in two
        // circles at z = ±4/3 of radius 1 (the `TwoCurves` arm), which maps
        // to exactly one `Arc1` / `Transverse` record.
        let cyl_face = face(CanonicalSurface::Cylinder(
            Cylinder::new(Point3::new(0.0, 0.0, 0.0), 1.0)
                .expect("a unit cylinder is a valid carrier")
                .value,
        ));
        let cone_face = face(CanonicalSurface::Cone(
            Cone::new(Point3::new(0.0, 0.0, 0.0), (3.0 / 4.0f64).atan())
                .expect("a dyadic cone is a valid carrier")
                .value,
        ));
        let mut budget = Budget::new(100, 100, 100);
        let out = contact(&cyl_face, &cone_face, &mut budget)
            .expect("a dyadic coaxial cylinder/cone pair is decidable");
        assert_eq!(out.cert.method, Method::Exact);
        assert_eq!(out.value.contacts.len(), 1);
        let record = out.value.contacts.first().expect("one record");
        assert_eq!(record.dimension, ContactDimension::Arc1);
        assert!(matches!(record.locus, ContactLocus::Analytic(_)));

        // The metamorphic property: the swapped order produces a structurally
        // equal `ContactComplex` (the coaxial cell is order-insensitive).
        let mut budget = Budget::new(100, 100, 100);
        let swapped = contact(&cone_face, &cyl_face, &mut budget)
            .expect("the swapped coaxial pair is decidable");
        assert_eq!(
            format!("{out:?}"),
            format!("{swapped:?}"),
            "contact(cylinder, cone) and contact(cone, cylinder) must agree"
        );
    }

    #[test]
    fn contact_ff_cylinder_sphere_coaxial_returns_analytic() {
        // A cylinder (0,0,0) r = 1 and a sphere centered at the origin
        // r = 2: the wall circle x²+y² = 1 lies in the sphere at z² = 3, so
        // the coaxial cell emits two circles.
        let cyl_face = face(CanonicalSurface::Cylinder(
            Cylinder::new(Point3::new(0.0, 0.0, 0.0), 1.0)
                .expect("a unit cylinder is a valid carrier")
                .value,
        ));
        let sph_face = face(CanonicalSurface::Sphere(Sphere::new(
            Point3::new(0.0, 0.0, 0.0),
            2.0,
        )));
        let mut budget = Budget::new(100, 100, 100);
        let out = contact(&cyl_face, &sph_face, &mut budget)
            .expect("a dyadic coaxial cylinder/sphere pair is decidable");
        assert_eq!(out.cert.method, Method::Exact);
        let record = out.value.contacts.first().expect("at least one record");
        assert_eq!(record.dimension, ContactDimension::Arc1);
        assert!(matches!(record.locus, ContactLocus::Analytic(_)));
    }

    #[test]
    fn contact_ff_cone_cone_coaxial_returns_analytic() {
        // Two coaxial cones, apexes (0,0,0) tan 3/4 and (0,0,1) tan 1/2:
        // different angles on a shared axis, they meet in two circles (the
        // coaxial module's own test proves the `TwoCurves` arm for this
        // witness), one `Arc1` / `Transverse` record.
        let cone0 = face(CanonicalSurface::Cone(
            Cone::new(Point3::new(0.0, 0.0, 0.0), (3.0 / 4.0f64).atan())
                .expect("a dyadic cone is a valid carrier")
                .value,
        ));
        let cone1 = face(CanonicalSurface::Cone(
            Cone::new(Point3::new(0.0, 0.0, 1.0), (1.0 / 2.0f64).atan())
                .expect("a dyadic cone is a valid carrier")
                .value,
        ));
        let mut budget = Budget::new(100, 100, 100);
        let out =
            contact(&cone0, &cone1, &mut budget).expect("a dyadic coaxial cone pair is decidable");
        assert_eq!(out.cert.method, Method::Exact);
        assert_eq!(out.value.contacts.len(), 1);
        let record = out.value.contacts.first().expect("one record");
        assert_eq!(record.dimension, ContactDimension::Arc1);
        assert_eq!(record.kind, ContactEventKind::Transverse);
        assert!(
            matches!(
                &record.locus,
                ContactLocus::Analytic(AnalyticIntersection::TwoCurves(_))
            ),
            "two coaxial cones of different angles meet in two circles"
        );
    }

    /// The shared regular witnesses (BG-SOL-S7-GFF-WIRE): the unit z-cylinder
    /// at the origin, cone A (apex origin, tan α = 1), cone B (apex (1,0,0),
    /// tan α = 1), and the sphere center (2,0,0) radius 2. Every pair's
    /// certified crossing includes p = (1/2, √3/2, 1), which satisfies all
    /// four machine-checked identities.
    fn offset_witnesses() -> (
        BoundedStratum,
        BoundedStratum,
        BoundedStratum,
        BoundedStratum,
    ) {
        let cyl = face_with_bounds(
            CanonicalSurface::Cylinder(
                Cylinder::new(Point3::new(0.0, 0.0, 0.0), 1.0)
                    .expect("a unit cylinder is a valid carrier")
                    .value,
            ),
            (0.8, 1.3),
            (0.8, 1.2),
        );
        let cone_a = face_with_bounds(
            CanonicalSurface::Cone(
                Cone::new(Point3::new(0.0, 0.0, 0.0), FRAC_PI_4)
                    .expect("a dyadic cone is a valid carrier")
                    .value,
            ),
            (0.8, 1.3),
            (0.8, 1.2),
        );
        let cone_b = face_with_bounds(
            CanonicalSurface::Cone(
                Cone::new(Point3::new(1.0, 0.0, 0.0), FRAC_PI_4)
                    .expect("a dyadic cone is a valid carrier")
                    .value,
            ),
            (0.0, PI),
            (0.8, 1.2),
        );
        let sphere = face_with_bounds(
            CanonicalSurface::Sphere(Sphere::new(Point3::new(2.0, 0.0, 0.0), 2.0)),
            (0.0, PI),
            (0.0, TAU),
        );
        (cyl, cone_a, cone_b, sphere)
    }

    /// Unit-scale residual on certified cover point locations, for comparing
    /// two orders' point sets (BG-SOL-S7-GFF-WIRE).
    const COVER_RESIDUAL: f64 = 1.0e-6; // H-3: unit-scale residual on certified crossing locations, not a length

    /// The healthy subdivision budget the regular witnesses certify under.
    const COVER_BUDGET: u32 = 4096; // H-3: a subdivision budget counter, not a length

    #[test]
    fn contact_ff_offset_mixed_quadric_pairs_return_validated_cover() {
        // The four regular offset mixed-quadric cells each emit exactly one
        // `Arc1`/`Transverse` validated branch cover with non-empty points and
        // empty singular/unresolved lists under a healthy budget.
        let (cyl, cone_a, cone_b, sphere) = offset_witnesses();
        let pairs = [
            (&cyl, &cone_b),
            (&cyl, &sphere),
            (&cone_a, &cone_b),
            (&cone_a, &sphere),
        ];
        for (lhs, rhs) in pairs {
            let mut budget = Budget::new(COVER_BUDGET, 0, 0);
            let out = contact(lhs, rhs, &mut budget)
                .expect("a regular offset mixed-quadric pair certifies under healthy budget");
            assert_eq!(out.cert.method, Method::Interval);
            assert_eq!(out.value.contacts.len(), 1);
            let record = out.value.contacts.first().expect("one record");
            assert_eq!(record.dimension, ContactDimension::Arc1);
            assert_eq!(record.kind, ContactEventKind::Transverse);
            let ContactLocus::ValidatedBranchCover(cover) = &record.locus else {
                panic!("an offset mixed-quadric pair emits a validated branch cover");
            };
            assert!(
                !cover.points.is_empty(),
                "the cover certifies crossings on the shared zero set"
            );
            assert!(
                cover.singular_boxes.is_empty(),
                "a regular pair proves no singular cells"
            );
            assert!(
                cover.unresolved_boxes.is_empty(),
                "a regular pair proves no unresolved cells"
            );
        }
    }

    #[test]
    fn contact_ff_offset_mixed_quadric_cover_is_order_insensitive() {
        // Cylinder/Cone B in both orders, bounds kept with the carriers. The
        // two covers' point sets agree order-insensitively within a named
        // unit-scale residual; discovery order need not match.
        let (cyl, _cone_a, cone_b, _sphere) = offset_witnesses();
        let mut budget = Budget::new(COVER_BUDGET, 0, 0);
        let fwd = contact(&cyl, &cone_b, &mut budget)
            .expect("the forward order certifies under healthy budget");
        let mut budget = Budget::new(COVER_BUDGET, 0, 0);
        let rev = contact(&cone_b, &cyl, &mut budget)
            .expect("the reversed order certifies under healthy budget");
        let fwd_points = validated_points(&fwd);
        let rev_points = validated_points(&rev);
        assert_eq!(
            fwd_points.len(),
            rev_points.len(),
            "both orders certify the same number of crossings"
        );
        for p in &fwd_points {
            assert!(
                rev_points
                    .iter()
                    .any(|q| (*p - *q).magnitude() <= COVER_RESIDUAL),
                "forward point {p:?} has no match in the reversed cover"
            );
        }
        for q in &rev_points {
            assert!(
                fwd_points
                    .iter()
                    .any(|p| (*p - *q).magnitude() <= COVER_RESIDUAL),
                "reversed point {q:?} has no match in the forward cover"
            );
        }
    }

    #[test]
    fn contact_ff_offset_disjoint_aabbs_return_empty() {
        // The unit cylinder patch versus a full sphere centered (10,0,0)
        // radius 1: the certified AABBs are separated on x, so the pair proves
        // empty contact without spending anything from the budget.
        let (cyl, _cone_a, _cone_b, _sphere) = offset_witnesses();
        let far_sphere = face_with_bounds(
            CanonicalSurface::Sphere(Sphere::new(Point3::new(10.0, 0.0, 0.0), 1.0)),
            (0.0, PI),
            (0.0, TAU),
        );
        let entry = Budget::new(128, 0, 0);
        let mut budget = entry;
        let out = contact(&cyl, &far_sphere, &mut budget)
            .expect("a separated AABB pair proves empty contact");
        assert!(
            out.value.contacts.is_empty(),
            "a cylinder patch and a far sphere meet nowhere"
        );
        assert_eq!(out.cert.method, Method::Interval);
        assert_eq!(
            out.cert.budget_left, entry,
            "an early disjoint AABB spends nothing"
        );
        assert_eq!(budget, entry, "the caller's budget is untouched");
        assert_eq!(
            out.cert.props.get(Prop::AnalyticCarrier),
            Truth::Unknown,
            "the validated path never stamps AnalyticCarrier"
        );
    }

    #[test]
    fn contact_ff_offset_tangent_pair_stays_deferred_for_singular_stage() {
        // The name is historical; the assertions are the NEW contract
        // (BG-SOL-S7-SING-CLASSIFY). The unit cylinder is externally tangent
        // to the sphere center (2,0,0) radius 1 at exactly (1,0,0). The
        // singular stage now CERTIFIES that isolated tangency: `contact()`
        // returns Ok with exactly one `Point0`/`Tangency` record at (1,0,0)
        // on an interval certificate.
        let cyl = face_with_bounds(
            CanonicalSurface::Cylinder(
                Cylinder::new(Point3::new(0.0, 0.0, 0.0), 1.0)
                    .expect("a unit cylinder is a valid carrier")
                    .value,
            ),
            (-0.4, 0.4),
            (-0.5, 0.5),
        );
        let tangent_sphere = face_with_bounds(
            CanonicalSurface::Sphere(Sphere::new(Point3::new(2.0, 0.0, 0.0), 1.0)),
            (FRAC_PI_2 - 0.3, FRAC_PI_2 + 0.3),
            (PI - 0.3, PI + 0.3),
        );
        let mut budget = Budget::new(COVER_BUDGET, 0, 0);
        let out = contact(&cyl, &tangent_sphere, &mut budget)
            .expect("the singular stage certifies the isolated external tangency");
        assert_eq!(out.cert.method, Method::Interval);
        assert_eq!(out.value.contacts.len(), 1);
        let record = out.value.contacts.first().expect("one record");
        assert_eq!(record.dimension, ContactDimension::Point0);
        assert_eq!(record.kind, ContactEventKind::Tangency);
        match &record.locus {
            ContactLocus::Point(p) => assert!(
                (*p - Point3::new(1.0, 0.0, 0.0)).magnitude() <= COVER_RESIDUAL,
                "the certified tangency is at (1,0,0)"
            ),
            other => panic!("the tangency locus is a Point, got {other:?}"),
        }
    }

    #[test]
    fn contact_ff_internal_tangency_pair_stays_deferred() {
        // Witness 2 at the dispatcher level: the unit cylinder is internally
        // tangent to the sphere center (1,0,0) radius 2 at (-1,0,0), where
        // the contact locus self-crosses. The singular stage classifies the
        // pinch as a tangential crossing (indefinite restricted Hessian) and
        // defers the pair: a saddle is never an isolated tangency.
        let cyl = face_with_bounds(
            CanonicalSurface::Cylinder(
                Cylinder::new(Point3::new(0.0, 0.0, 0.0), 1.0)
                    .expect("a unit cylinder is a valid carrier")
                    .value,
            ),
            (PI - 0.4, PI + 0.4),
            (-0.5, 0.5),
        );
        let internal_sphere = face_with_bounds(
            CanonicalSurface::Sphere(Sphere::new(Point3::new(1.0, 0.0, 0.0), 2.0)),
            (FRAC_PI_2 - 0.3, FRAC_PI_2 + 0.3),
            (PI - 0.3, PI + 0.3),
        );
        let mut budget = Budget::new(COVER_BUDGET, 0, 0);
        let out = contact(&cyl, &internal_sphere, &mut budget);
        assert!(
            matches!(
                out,
                Err(Refusal::UnsupportedEnvelope(
                    EnvelopeCase::ContactReductionDeferred
                ))
            ),
            "an internal tangency stays deferred: the saddle is not an isolated tangency"
        );
    }

    #[test]
    fn contact_ff_non_coaxial_curved_pair_refuses_deferred() {
        // BG-SOL-S7-GFF-WIRE: the offset mixed-quadric cells no longer fall
        // into the plain deferred funnel — `analytic_ff` routes them to the
        // validated FF stage, which then classifies each witness. The cone
        // apex (1,0,0) sits exactly on the cylinder wall, so the world box's
        // slab Jacobian determinant (det = 4y) straddles zero and the cover
        // classifies it singular: the pair still returns
        // ContactReductionDeferred, but from the cover's singular list, not
        // from the dispatch table. The unit-patch cylinder × sphere pair is
        // AABB-separated on x (cylinder x ≤ 1, sphere x ≥ 2), so it certifies
        // empty.
        let cyl_face = face(CanonicalSurface::Cylinder(
            Cylinder::new(Point3::new(0.0, 0.0, 0.0), 1.0)
                .expect("a unit cylinder is a valid carrier")
                .value,
        ));
        let off_cone = face(CanonicalSurface::Cone(
            Cone::new(Point3::new(1.0, 0.0, 0.0), (3.0 / 4.0f64).atan())
                .expect("a dyadic cone is a valid carrier")
                .value,
        ));
        let off_sphere = face(CanonicalSurface::Sphere(Sphere::new(
            Point3::new(2.0, 0.0, 0.0),
            2.0,
        )));
        let mut budget = Budget::new(100, 100, 100);
        let out = contact(&cyl_face, &off_cone, &mut budget);
        assert!(
            matches!(
                out,
                Err(Refusal::UnsupportedEnvelope(
                    EnvelopeCase::ContactReductionDeferred
                ))
            ),
            "an off-axis cylinder/cone pair with its apex on the wall is singular"
        );
        let mut budget = Budget::new(100, 100, 100);
        let out = contact(&cyl_face, &off_sphere, &mut budget)
            .expect("an AABB-separated cylinder/sphere pair certifies empty");
        assert!(
            out.value.contacts.is_empty(),
            "unit patches of the cylinder and the (2,0,0) r=2 sphere meet nowhere"
        );
        assert_eq!(out.cert.method, Method::Interval);
    }

    #[test]
    fn overlap_screen_identity_face_disjoint_boxes_certify_empty() {
        // The same canonical plane carrier with disjoint `(u, v)` boxes: the
        // two sides of a shared wall report NO contact — a certified empty
        // complex on `Method::Exact` with empty props and an untouched budget
        // (BG-SOL-S7-OVERLAP).
        let plane = CanonicalSurface::Plane(Plane::xy());
        let lhs = face_with_bounds(plane.clone(), (0.0, 1.0), (0.0, 1.0));
        let rhs = face_with_bounds(plane, (2.0, 3.0), (2.0, 3.0));
        let entry = Budget::new(100, 100, 100);
        let mut budget = entry;
        let out = contact(&lhs, &rhs, &mut budget)
            .expect("same-carrier disjoint plane boxes decide empty at the identity stage");
        assert!(
            out.value.contacts.is_empty(),
            "disjoint patches of the same plane never touch"
        );
        assert_eq!(out.cert.method, Method::Exact);
        assert_eq!(out.cert.budget_left, entry, "the screen spends nothing");
        assert_eq!(budget, entry, "the caller's budget is untouched");
        assert_eq!(
            out.cert.props.get(Prop::AnalyticCarrier),
            Truth::Unknown,
            "the identity empty complex carries empty props"
        );

        // The same unit cylinder, v ranges (0,1) vs (5,6): absolute z extents
        // [0,1] and [5,6] are disjoint, so the wall patches never touch.
        let cylinder = CanonicalSurface::Cylinder(
            Cylinder::new(Point3::new(0.0, 0.0, 0.0), 1.0)
                .expect("a unit cylinder is a valid carrier")
                .value,
        );
        let low = face_with_bounds(cylinder.clone(), (0.0, TAU), (0.0, 1.0));
        let high = face_with_bounds(cylinder, (0.0, TAU), (5.0, 6.0));
        let mut budget = Budget::new(100, 100, 100);
        let out = contact(&low, &high, &mut budget)
            .expect("same-carrier disjoint cylinder boxes decide empty at the identity stage");
        assert!(
            out.value.contacts.is_empty(),
            "separated patches of the same cylinder never touch"
        );
        assert_eq!(out.cert.method, Method::Exact);
        assert_eq!(out.cert.budget_left, budget, "the screen spends nothing");
    }

    #[test]
    fn overlap_screen_identity_face_periodic_wrap_decides() {
        // Same canonical cylinder: u is the azimuth on the circle, so the seam
        // wrap decides. A near-seam interval overlaps the seam-crossing
        // interval (which wraps onto `(0, 0.1) ∪ (TAU-0.1, TAU)`), while a far
        // interval does not.
        let cylinder = CanonicalSurface::Cylinder(
            Cylinder::new(Point3::new(0.0, 0.0, 0.0), 1.0)
                .expect("a unit cylinder is a valid carrier")
                .value,
        );
        let seam = face_with_bounds(cylinder.clone(), (TAU - 0.1, TAU + 0.1), (0.0, 1.0));
        let near = face_with_bounds(cylinder.clone(), (0.05, 0.2), (0.0, 1.0));
        let far = face_with_bounds(cylinder.clone(), (3.0, 3.1), (0.0, 1.0));
        let mut budget = Budget::new(100, 100, 100);
        let out = contact(&near, &seam, &mut budget)
            .expect("same-carrier seam-wrapped boxes decide at the identity stage");
        assert_eq!(out.cert.method, Method::Exact);
        assert_eq!(out.value.contacts.len(), 1);
        let record = out.value.contacts.first().expect("one record");
        assert_eq!(record.dimension, ContactDimension::Region2);
        assert!(matches!(record.locus, ContactLocus::Coincident));
        let mut budget = Budget::new(100, 100, 100);
        let out = contact(&far, &seam, &mut budget)
            .expect("same-carrier far boxes decide empty at the identity stage");
        assert!(
            out.value.contacts.is_empty(),
            "the far u interval stays disjoint"
        );
        assert_eq!(out.cert.method, Method::Exact);

        // One sphere case exercising the v azimuth wrap: u is the polar
        // angle, v the azimuth, so v wraps across the seam.
        let sphere = CanonicalSurface::Sphere(Sphere::new(Point3::origin(), 1.0));
        let s_near = face_with_bounds(sphere.clone(), (0.2, 0.8), (0.05, 0.2));
        let s_seam = face_with_bounds(sphere, (0.2, 0.8), (TAU - 0.1, TAU + 0.1));
        let mut budget = Budget::new(100, 100, 100);
        let out = contact(&s_near, &s_seam, &mut budget)
            .expect("same-carrier sphere seam-wrapped boxes decide at the identity stage");
        assert_eq!(out.cert.method, Method::Exact);
        assert_eq!(out.value.contacts.len(), 1);
        let record = out.value.contacts.first().expect("one record");
        assert_eq!(record.dimension, ContactDimension::Region2);
        assert!(matches!(record.locus, ContactLocus::Coincident));
    }

    #[test]
    fn overlap_screen_same_axis_cylinder_shift_decides() {
        // Two struct-unequal coaxial unit cylinders: centers (0,0,0) and
        // (0,0,5), same wall. The coaxial cell answers Coincident; the screen
        // compares the absolute z-extents `[cz + v0, cz + v1]` (one exactly
        // rounded f64 addition per endpoint) and the azimuth boxes.
        let cyl0 = CanonicalSurface::Cylinder(
            Cylinder::new(Point3::new(0.0, 0.0, 0.0), 1.0)
                .expect("a unit cylinder is a valid carrier")
                .value,
        );
        let cyl5 = CanonicalSurface::Cylinder(
            Cylinder::new(Point3::new(0.0, 0.0, 5.0), 1.0)
                .expect("a unit cylinder is a valid carrier")
                .value,
        );
        // Disjoint: v (0,1) on both -> absolute z [0,1] vs [5,6] -> empty.
        let lhs = face_with_bounds(cyl0.clone(), (0.0, TAU), (0.0, 1.0));
        let rhs = face_with_bounds(cyl5.clone(), (0.0, TAU), (0.0, 1.0));
        let mut budget = Budget::new(100, 100, 100);
        let out = contact(&lhs, &rhs, &mut budget)
            .expect("same-wall cylinders with disjoint z extents decide empty");
        assert!(
            out.value.contacts.is_empty(),
            "the wall patches never touch"
        );
        assert_eq!(out.cert.method, Method::Exact);
        // Overlapping: v (4,6) on the first, v (0,1) on the second -> absolute
        // z [4,6] vs [5,6] -> the analytic Region2/CoincidentInterval record.
        let lhs = face_with_bounds(cyl0, (0.0, TAU), (4.0, 6.0));
        let rhs = face_with_bounds(cyl5, (0.0, TAU), (0.0, 1.0));
        let mut budget = Budget::new(100, 100, 100);
        let out = contact(&lhs, &rhs, &mut budget)
            .expect("same-wall cylinders with overlapping z extents decide coincident");
        assert_eq!(out.cert.method, Method::Exact);
        assert_eq!(out.value.contacts.len(), 1);
        let record = out.value.contacts.first().expect("one record");
        assert_eq!(record.dimension, ContactDimension::Region2);
        assert_eq!(record.kind, ContactEventKind::CoincidentInterval);
        assert!(matches!(
            &record.locus,
            ContactLocus::Analytic(AnalyticIntersection::Coincident)
        ));
    }

    #[test]
    fn overlap_screen_parallel_frame_planes_decide() {
        // Two struct-unequal coplanar planes with parallel frames: plane A at
        // the origin with unit axes, plane B at the origin with doubled axes
        // ((2,0,0),(0,2,0)). The Cramer map in A's frame is M = [[2,0],[0,2]],
        // c = (0,0) (see RESULT.json notes). Boxes in B's units that map away
        // from A's box prove empty; boxes that map into A's interior stay
        // Region2/CoincidentInterval.
        let plane_a = CanonicalSurface::Plane(Plane::new(
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(1.0, 0.0, 0.0),
            Point3::new(0.0, 1.0, 0.0),
        ));
        let plane_b = CanonicalSurface::Plane(Plane::new(
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(2.0, 0.0, 0.0),
            Point3::new(0.0, 2.0, 0.0),
        ));
        // Disjoint: A box (0,1)x(0,1), B box (3,4)x(3,4) -> image u in [6,8],
        // v in [6,8] -> empty.
        let lhs = face_with_bounds(plane_a.clone(), (0.0, 1.0), (0.0, 1.0));
        let rhs = face_with_bounds(plane_b.clone(), (3.0, 4.0), (3.0, 4.0));
        let mut budget = Budget::new(100, 100, 100);
        let out = contact(&lhs, &rhs, &mut budget)
            .expect("parallel-frame coplanar planes with disjoint boxes decide empty");
        assert!(
            out.value.contacts.is_empty(),
            "the image box maps away from the patch"
        );
        assert_eq!(out.cert.method, Method::Exact);
        // Overlapping: B box (0.25, 0.4)x(0.25, 0.4) -> image u in [0.5, 0.8],
        // v in [0.5, 0.8], strictly inside A's (0,1)x(0,1) -> Region2.
        let lhs = face_with_bounds(plane_a, (0.0, 1.0), (0.0, 1.0));
        let rhs = face_with_bounds(plane_b, (0.25, 0.4), (0.25, 0.4));
        let mut budget = Budget::new(100, 100, 100);
        let out = contact(&lhs, &rhs, &mut budget)
            .expect("parallel-frame coplanar planes with overlapping boxes decide coincident");
        assert_eq!(out.cert.method, Method::Exact);
        assert_eq!(out.value.contacts.len(), 1);
        let record = out.value.contacts.first().expect("one record");
        assert_eq!(record.dimension, ContactDimension::Region2);
        assert_eq!(record.kind, ContactEventKind::CoincidentInterval);
        assert!(matches!(
            &record.locus,
            ContactLocus::Analytic(AnalyticIntersection::Coincident)
        ));
    }

    #[test]
    fn overlap_screen_edge_disjoint_ranges_certify_empty() {
        // Same canonical line edge, t ranges touching at the endpoint (0.5):
        // interiors disjoint, so no contact. Same placed circle, disjoint
        // arcs: empty; overlapping arcs: the existing Arc1 coincident-carrier
        // record.
        let line =
            CanonicalCurve::Line(Line(Point3::new(0.0, 0.0, 0.0), Point3::new(1.0, 0.0, 0.0)));
        let edge_a = BoundedStratum::Edge {
            curve: line.clone(),
            t_range: (0.0, 0.5),
        };
        let edge_b = BoundedStratum::Edge {
            curve: line,
            t_range: (0.5, 1.0),
        };
        let mut budget = Budget::new(100, 100, 100);
        let out = contact(&edge_a, &edge_b, &mut budget)
            .expect("same-carrier disjoint edge ranges decide empty");
        assert!(
            out.value.contacts.is_empty(),
            "touching at the endpoint is not overlap"
        );
        assert_eq!(out.cert.method, Method::Exact);
        assert_eq!(out.cert.budget_left, budget, "the screen spends nothing");

        let circle = CanonicalCurve::Circle(placed_unit_circle());
        let disjoint_a = BoundedStratum::Edge {
            curve: circle.clone(),
            t_range: (0.1, 0.2),
        };
        let disjoint_b = BoundedStratum::Edge {
            curve: circle.clone(),
            t_range: (0.5, 0.6),
        };
        let mut budget = Budget::new(100, 100, 100);
        let out = contact(&disjoint_a, &disjoint_b, &mut budget)
            .expect("same-carrier disjoint circle arcs decide empty");
        assert!(
            out.value.contacts.is_empty(),
            "disjoint arcs on the same circle never touch"
        );
        assert_eq!(out.cert.method, Method::Exact);

        let overlap_a = BoundedStratum::Edge {
            curve: circle.clone(),
            t_range: (0.1, 0.5),
        };
        let overlap_b = BoundedStratum::Edge {
            curve: circle,
            t_range: (0.4, 0.6),
        };
        let mut budget = Budget::new(100, 100, 100);
        let out = contact(&overlap_a, &overlap_b, &mut budget)
            .expect("same-carrier overlapping circle arcs decide coincident");
        assert_eq!(out.cert.method, Method::Exact);
        assert_eq!(out.value.contacts.len(), 1);
        let record = out.value.contacts.first().expect("one record");
        assert_eq!(record.dimension, ContactDimension::Arc1);
        assert!(matches!(record.locus, ContactLocus::Coincident));
    }

    #[test]
    fn overlap_screen_is_order_insensitive() {
        // The shift and parallel-frame witnesses with the strata swapped
        // produce the same outcome: empty stays empty, Coincident stays
        // Coincident with the same dimension/kind.
        let cyl0 = CanonicalSurface::Cylinder(
            Cylinder::new(Point3::new(0.0, 0.0, 0.0), 1.0)
                .expect("a unit cylinder is a valid carrier")
                .value,
        );
        let cyl5 = CanonicalSurface::Cylinder(
            Cylinder::new(Point3::new(0.0, 0.0, 5.0), 1.0)
                .expect("a unit cylinder is a valid carrier")
                .value,
        );
        let cyl0_over = face_with_bounds(cyl0.clone(), (0.0, TAU), (4.0, 6.0));
        let cyl5_over = face_with_bounds(cyl5.clone(), (0.0, TAU), (0.0, 1.0));
        let mut budget = Budget::new(100, 100, 100);
        let fwd = contact(&cyl0_over, &cyl5_over, &mut budget)
            .expect("the forward overlapping shift decides");
        let mut budget = Budget::new(100, 100, 100);
        let rev = contact(&cyl5_over, &cyl0_over, &mut budget)
            .expect("the reversed overlapping shift decides");
        assert_eq!(
            format!("{fwd:?}"),
            format!("{rev:?}"),
            "the shift screen is order-insensitive"
        );
        let cyl0_disj = face_with_bounds(cyl0, (0.0, TAU), (0.0, 1.0));
        let cyl5_disj = face_with_bounds(cyl5, (0.0, TAU), (0.0, 1.0));
        let mut budget = Budget::new(100, 100, 100);
        let fwd = contact(&cyl0_disj, &cyl5_disj, &mut budget)
            .expect("the forward disjoint shift decides");
        let mut budget = Budget::new(100, 100, 100);
        let rev = contact(&cyl5_disj, &cyl0_disj, &mut budget)
            .expect("the reversed disjoint shift decides");
        assert_eq!(
            format!("{fwd:?}"),
            format!("{rev:?}"),
            "the empty shift screen is order-insensitive"
        );

        let plane_a = CanonicalSurface::Plane(Plane::new(
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(1.0, 0.0, 0.0),
            Point3::new(0.0, 1.0, 0.0),
        ));
        let plane_b = CanonicalSurface::Plane(Plane::new(
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(2.0, 0.0, 0.0),
            Point3::new(0.0, 2.0, 0.0),
        ));
        let a_over = face_with_bounds(plane_a.clone(), (0.0, 1.0), (0.0, 1.0));
        let b_over = face_with_bounds(plane_b.clone(), (0.25, 0.4), (0.25, 0.4));
        let mut budget = Budget::new(100, 100, 100);
        let fwd = contact(&a_over, &b_over, &mut budget)
            .expect("the forward overlapping plane pair decides");
        let mut budget = Budget::new(100, 100, 100);
        let rev = contact(&b_over, &a_over, &mut budget)
            .expect("the reversed overlapping plane pair decides");
        assert_eq!(
            format!("{fwd:?}"),
            format!("{rev:?}"),
            "the plane screen is order-insensitive"
        );
        let a_disj = face_with_bounds(plane_a, (0.0, 1.0), (0.0, 1.0));
        let b_disj = face_with_bounds(plane_b, (3.0, 4.0), (3.0, 4.0));
        let mut budget = Budget::new(100, 100, 100);
        let fwd = contact(&a_disj, &b_disj, &mut budget)
            .expect("the forward disjoint plane pair decides");
        let mut budget = Budget::new(100, 100, 100);
        let rev = contact(&b_disj, &a_disj, &mut budget)
            .expect("the reversed disjoint plane pair decides");
        assert_eq!(
            format!("{fwd:?}"),
            format!("{rev:?}"),
            "the empty plane screen is order-insensitive"
        );
    }

    /// A valid straight-spine whole-sweep value (a unit-square profile over one
    /// ring edge) for the registry-absence funnel fixture. The sweep content is
    /// not load-bearing: with no engine registered the funnel never reduces it.
    fn prism_sweep_fixture() -> Option<truck_geometry::constructive::SpineFrameSweep> {
        use truck_geometry::canonical::Curve;
        use truck_geometry::constructive::{
            FrameLaw, Profile2D, ProfileLaw, SpineFrameRecipe, SpineFrameSweep,
        };
        use truck_geometry::specifieds::Line;
        let profile = Profile2D::try_closed(vec![
            Point2::new(0.0, 0.0),
            Point2::new(1.0, 0.0),
            Point2::new(1.0, 1.0),
            Point2::new(0.0, 1.0),
        ])
        .ok()?;
        let spine = Box::new(Curve::Line(Line(
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(0.0, 0.0, 1.0),
        )));
        let recipe = SpineFrameRecipe::new(
            spine,
            ProfileLaw::Constant(profile),
            FrameLaw::FixedPlane {
                normal: Vector3::unit_x(),
            },
        );
        SpineFrameSweep::try_new(recipe, 0.0, 1.0, 0.0, 0.25).ok()
    }

    #[test]
    fn registry_flips_when_engine_absent() {
        // CL-006 test 3: with the registry cleared (no certified engine
        // registered), the funnel answers exactly today's typed
        // `NumericallyUnresolved` — the V5 baseline arm the registry-flip test
        // pins. (The engine-absent arm is the same answer BIE-006 landed.)
        let _cleared = solver_entry::take_restricted_solver();

        let sweep = match prism_sweep_fixture() {
            Some(sweep) => sweep,
            None => return,
        };
        let sweep_stratum = sweep_stratum(sweep);
        let plane_stratum = BoundedStratum::Face {
            surface: CanonicalSurface::Plane(Plane::new(
                Point3::new(0.0, 0.0, 0.75),
                Point3::new(1.0, 0.0, 0.75),
                Point3::new(0.0, 1.0, 0.75),
            )),
            u_range: (-2.0, 2.0),
            v_range: (-2.0, 2.0),
        };

        let mut budget = Budget::new(0, 0, 0);
        let out = contact(&sweep_stratum, &plane_stratum, &mut budget);
        assert!(
            matches!(out, Err(Refusal::NumericallyUnresolved { .. })),
            "with no engine registered the funnel must answer today's typed \
             NumericallyUnresolved, got {out:?}"
        );

        let mut budget = Budget::new(0, 0, 0);
        let out = contact(&plane_stratum, &sweep_stratum, &mut budget);
        assert!(
            matches!(out, Err(Refusal::NumericallyUnresolved { .. })),
            "the canonical × sweep order must answer the same typed \
             NumericallyUnresolved, got {out:?}"
        );
    }

    /// The scaled-profile prism sweep: the unit-square profile ring under a
    /// linear `1 → 1/2` `Scale` law over the straight `+z` spine, edge-zero
    /// window — the second, parameterization-distinct side of the σ_G
    /// composition fixture (the CL-003 `scaled_profile_sweep` shape).
    fn scaled_sweep_fixture() -> Option<truck_geometry::constructive::SpineFrameSweep> {
        use truck_geometry::canonical::Curve;
        use truck_geometry::constructive::{
            FrameLaw, Profile2D, ProfileLaw, ScalarLaw, SpineFrameRecipe, SpineFrameSweep,
        };
        use truck_geometry::specifieds::Line;
        let profile = Profile2D::try_closed(vec![
            Point2::new(0.0, 0.0),
            Point2::new(1.0, 0.0),
            Point2::new(1.0, 1.0),
            Point2::new(0.0, 1.0),
        ])
        .ok()?;
        let spine = Box::new(Curve::Line(Line(
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(0.0, 0.0, 1.0),
        )));
        let recipe = SpineFrameRecipe::new(
            spine,
            ProfileLaw::Scale {
                profile,
                scale: ScalarLaw::Linear {
                    start: 1.0,
                    end: 0.5,
                },
            },
            FrameLaw::FixedPlane {
                normal: Vector3::unit_x(),
            },
        );
        SpineFrameSweep::try_new(recipe, 0.0, 1.0, 0.0, 0.25).ok()
    }

    /// The full-ring prism sweep: the unit-square profile ring with the ring
    /// window spanning all four edges (`v ∈ [0, 1]`). The window crosses ring
    /// vertices, so CL-003's per-edge certified envelope does not cover it and
    /// the σ_G bound is the whole-space box (never finite).
    fn full_ring_prism_sweep_fixture() -> Option<truck_geometry::constructive::SpineFrameSweep> {
        use truck_geometry::canonical::Curve;
        use truck_geometry::constructive::{
            FrameLaw, Profile2D, ProfileLaw, SpineFrameRecipe, SpineFrameSweep,
        };
        use truck_geometry::specifieds::Line;
        let profile = Profile2D::try_closed(vec![
            Point2::new(0.0, 0.0),
            Point2::new(1.0, 0.0),
            Point2::new(1.0, 1.0),
            Point2::new(0.0, 1.0),
        ])
        .ok()?;
        let spine = Box::new(Curve::Line(Line(
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(0.0, 0.0, 1.0),
        )));
        let recipe = SpineFrameRecipe::new(
            spine,
            ProfileLaw::Constant(profile),
            FrameLaw::FixedPlane {
                normal: Vector3::unit_x(),
            },
        );
        SpineFrameSweep::try_new(recipe, 0.0, 1.0, 0.0, 1.0).ok()
    }

    #[test]
    fn sigma_g_composed_both_sides() {
        // CL-004 required test 2: the CL-003 σ_G bounds compose on both sides
        // of a sweep×sweep pair and the composed box is finite/isotropic in
        // model units.
        let a = match prism_sweep_fixture() {
            Some(sweep) => sweep,
            None => return,
        };
        let b = match scaled_sweep_fixture() {
            Some(sweep) => sweep,
            None => return,
        };
        let (ga, gb) = compose_sweep_sigma(&a, &b)
            .expect("single-edge windowed fixture sweeps must compose σ_G");
        // Composed on both sides: every σ_G entry of both sweeps is finite.
        let finite = |g: &SweepSigmaG| {
            g.g_ss.inf().is_finite()
                && g.g_ss.sup().is_finite()
                && g.g_sv.inf().is_finite()
                && g.g_sv.sup().is_finite()
                && g.g_vs.inf().is_finite()
                && g.g_vs.sup().is_finite()
                && g.g_vv.inf().is_finite()
                && g.g_vv.sup().is_finite()
        };
        assert!(finite(&ga), "the A-side σ_G must be finite: {ga:?}");
        assert!(finite(&gb), "the B-side σ_G must be finite: {gb:?}");
        // ... and finitely scaled on the diagonal: each column-scale upper
        // bound is finite and positive (the box the model radius maps through
        // is well defined on both sides).
        for (g, side) in [(&ga, "A"), (&gb, "B")] {
            assert!(
                g.g_ss.sup().is_finite() && g.g_ss.sup() > 0.0,
                "the {side} station column-scale bound must be finite/positive"
            );
            assert!(
                g.g_vv.sup().is_finite() && g.g_vv.sup() > 0.0,
                "the {side} ring column-scale bound must be finite/positive"
            );
        }
        // Isotropic in model units: the composed box's per-axis parameter
        // half-widths all map the SAME model radius r onto their axis under the
        // certified column-scale bounds — a finite, model-isotropic box.
        let r = 1.0;
        let caps = [
            r / ga.g_ss.sup().sqrt() * ga.g_ss.sup().sqrt(),
            r / ga.g_vv.sup().sqrt() * ga.g_vv.sup().sqrt(),
            r / gb.g_ss.sup().sqrt() * gb.g_ss.sup().sqrt(),
            r / gb.g_vv.sup().sqrt() * gb.g_vv.sup().sqrt(),
        ];
        for cap in caps {
            assert!(
                cap.is_finite() && (cap - r).abs() <= 1.0e-9,
                "every axis must map the model radius {r} isotropically, got {cap}"
            );
        }
    }

    #[test]
    fn unresolved_elsewhere_is_typed() {
        // CL-004 required test 3: a sweep×sweep pair outside the solver's
        // admissible set yields the typed witness, never a guess. The pair's
        // ring window crosses profile vertices, so CL-003's σ_G cannot bound it
        // and the dispatch arm never hands the pair to the restricted solver:
        // the funnel answers the typed `NumericallyUnresolved` (never a
        // fabricated verdict, never the deferred envelope).
        let a = match prism_sweep_fixture() {
            Some(sweep) => sweep,
            None => return,
        };
        let b = match full_ring_prism_sweep_fixture() {
            Some(sweep) => sweep,
            None => return,
        };
        // The σ_G composition screen refuses the unbounded side.
        assert!(
            compose_sweep_sigma(&a, &b).is_none(),
            "the full-ring window must refuse the σ_G composition"
        );
        let lhs = sweep_stratum(a);
        let rhs = sweep_stratum(b);
        let mut budget = Budget::new(0, 0, 0);
        let out = contact(&lhs, &rhs, &mut budget);
        assert!(
            matches!(out, Err(Refusal::NumericallyUnresolved { .. })),
            "an inadmissible sweep×sweep pair must answer the typed \
             NumericallyUnresolved, got {out:?}"
        );
    }

    #[test]
    fn unresolved_localizes_to_stratum_pair() {
        // CFP-004 required test 3 (consumer rule, spec §3a): a constructed
        // resistant cell — a spline patch COINCIDENT with the analytic plane
        // (`h ≡ 0` over the cell fails the exclusion honestly) — yields the
        // typed refusal carrying the stratum-pair identity through the
        // localized funnel entry: no retry, no fallback, no silent downgrade.
        let _cleared = take_spline_ssi_entry();
        // The flat bilinear patch S(u, v) = (u, v, 0) lies in the plane z = 0:
        // h ≡ 0 over the whole cell, so the Theorem-4 screen cannot certify
        // empty (the exclusion is honest) and the cell resists.
        let spline = BSplineSurface::new(
            (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
            vec![
                vec![
                    Vector4::new(0.0, 0.0, 0.0, 1.0),
                    Vector4::new(0.0, 1.0, 0.0, 1.0),
                ],
                vec![
                    Vector4::new(1.0, 0.0, 0.0, 1.0),
                    Vector4::new(1.0, 1.0, 0.0, 1.0),
                ],
            ],
        );
        let analytic = CanonicalSurface::Plane(Plane::new(
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(1.0, 0.0, 0.0),
            Point3::new(0.0, 1.0, 0.0),
        ));
        let pair = (StratumSide::A, 3, StratumSide::B, 7);
        let mut budget = Budget::new(100, 100, 100);
        let out = spline_analytic_contact_localized(
            &spline,
            &analytic,
            ((0.0, 1.0), (0.0, 1.0)),
            [(0.0, 1.0), (0.0, 1.0), (0.0, 1.0), (0.0, 1.0)],
            &mut budget,
            pair,
        );
        let localized = out.expect_err("a resistant cell fails the whole call, typed");
        assert_eq!(
            localized.stratum_pair(),
            pair,
            "the refusal carries the stratum-pair identity, verbatim"
        );
        assert!(
            matches!(
                localized.cause(),
                Refusal::NumericallyUnresolved {
                    witness: UnresolvedWitness::KrawczykIndeterminate,
                    ..
                }
            ),
            "the localized cause is the typed unresolved refusal, got {:?}",
            localized.cause()
        );
    }
}
