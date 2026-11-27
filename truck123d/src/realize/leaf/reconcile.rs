#![deny(dead_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! RZ-37 seam-origin reconciliation: the authored ring carrier, the typed
//! refusal vocabulary, and the joint (shift, insertion) argmin.
//!
//! The generator and referenced-insertion machinery live in `prism.rs` beside
//! the profile-ring assembly. This module keeps the pieces that must run AFTER
//! the unchanged RZ-35 winding certifier (winding is upstream of the 2D
//! argmin), plus the shared refusal vocabulary.

use truck_epistemics::realize::{Cause, RefusalKind};

use super::loft::SegmentNet;
use super::prism::{CORRESPONDENCE_MARGIN_REL, ReconcileError, ReconciledSections};
use super::{CorrespondenceRecord, EdgeGeom, P3, inconclusive, refuse};

/// One station's authored ring: the closed vertex cycle (no duplicated closing
/// point), the carrier class of each cycle edge, whether the recorded edges
/// chained into a closed ring (otherwise the closing edge is the authored
/// chord, a `Line`), and the authored identity flags.
pub(crate) struct Ring {
    pub(crate) pts: Vec<P3>,
    pub(crate) geoms: Vec<EdgeGeom>,
    /// The exact authored net of each ring segment, aligned with `pts` (RZ-39).
    pub(crate) segments: Vec<SegmentNet>,
    /// Smooth geometric strip id of each ring segment, aligned with `segments` (M1).
    /// Consecutive spans of the same `ProfileEdge::Spline` that meet with `G¹`
    /// tangent continuity share one id (independent of redundant knot multiplicity).
    pub(crate) smooth_groups: Vec<Option<u32>>,
    pub(crate) closed: bool,
    /// The RZ-35 P-AuthoredIdentity flag: `true` when this station's authored
    /// vertex order was reversed to match its predecessor.
    pub(crate) reversed: bool,
    /// The RZ-36 per-run reverse flags, in original run order.
    pub(crate) run_reversals: Vec<bool>,
    /// RZ-37 semantic-seam candidate origins: run endpoints plus any
    /// split-created point. Empty on the `reconcile = false` verbatim path.
    pub(crate) candidates: Vec<usize>,
}

/// The refusal buckets of RZ-35 and RZ-37, tagged in the typed cause's
/// predicate so the owner can route the row without parsing prose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LoftRefusal {
    /// A section self-intersects (the figure-eight class); caught before the
    /// winding test because no orientation flag can make it a simple ring.
    NonSimpleSection,
    /// The projected section area is below `MIN_PROJECTED_AREA_REL`, so the
    /// winding sign is not decidable.
    WindingUndecidable,
    /// The stations need a seam-origin shift or an edge-count match. With
    /// `reconcile = false` this is the verbatim author-declaration path; with
    /// reconciliation on the remaining cases are decomposed into the two RZ-37
    /// buckets below.
    SeamReconciliationRequired,
    /// The joint (shift, insertion) argmin has no unique winner: the runner-up
    /// is within the pre-registered margin `tau`.
    CorrespondenceAmbiguous,
    /// A run is degenerate or an insertion is ill-conditioned, so no valid
    /// referenced refinement exists.
    RefinementImpossible,
}

impl LoftRefusal {
    fn tag(self) -> &'static str {
        match self {
            Self::NonSimpleSection => "NonSimpleSection",
            Self::WindingUndecidable => "WindingUndecidable",
            Self::SeamReconciliationRequired => "SeamReconciliationRequired",
            Self::CorrespondenceAmbiguous => "CorrespondenceAmbiguous",
            Self::RefinementImpossible => "RefinementImpossible",
        }
    }
}

/// Builds a typed refusal for one bucket. `SeamReconciliationRequired` and
/// the non-simple class are Disproven for the authored leaf; an undecidable
/// winding or a margin tie is Inconclusive (the threshold, not the outcome, is
/// the thing to re-examine).
pub(crate) fn loft_refuse(kind: LoftRefusal, detail: &str) -> Cause {
    let tagged = format!("{}: {detail}", kind.tag());
    match kind {
        LoftRefusal::WindingUndecidable | LoftRefusal::CorrespondenceAmbiguous => {
            inconclusive(RefusalKind::Conditioning, &tagged)
        }
        LoftRefusal::NonSimpleSection | LoftRefusal::RefinementImpossible => {
            refuse(RefusalKind::ProfileCollapse, &tagged)
        }
        LoftRefusal::SeamReconciliationRequired => {
            refuse(RefusalKind::ProfileCorrespondenceMismatch, &tagged)
        }
    }
}

/// Maps the RZ-37 reconciliation error to the typed refusal taxonomy.
pub(crate) fn reconcile_refuse(err: ReconcileError) -> Cause {
    match err {
        ReconcileError::Ambiguous {
            station,
            best,
            runner_up,
            tau,
        } => loft_refuse(
            LoftRefusal::CorrespondenceAmbiguous,
            &format!(
                "loft station {station} correspondence is ambiguous: best cost {best}, \
                 runner-up {runner_up}, margin tau {tau}"
            ),
        ),
        ReconcileError::Impossible { station, detail } => loft_refuse(
            LoftRefusal::RefinementImpossible,
            &format!("loft station {station} cannot be refined: {detail}"),
        ),
    }
}

/// The joint (shift, insertion) argmin, run after the RZ-35 winding flags.
/// The insertion placement was generated by the pre-registered rule; here the
/// remaining cyclic shift is chosen over the run-endpoint candidates on the
/// dense recorded points. A runner-up within `tau` refuses ambiguous.
pub(crate) fn apply_reconciliation_shifts(
    rings: &mut [Ring],
    reconciled: &mut ReconciledSections,
) -> Result<(), Cause> {
    let n = rings.len();
    let m = rings.first().map(|ring| ring.pts.len()).unwrap_or(0);
    let scale = model_scale(rings);
    let tau = CORRESPONDENCE_MARGIN_REL * scale * scale * m as f64;
    let mut shifts = vec![0usize; n];
    for station in 1..n {
        let candidates = rings[station].candidates.clone();
        if candidates.is_empty() {
            continue;
        }
        let mut costs: Vec<(f64, usize)> = candidates
            .iter()
            .filter(|shift| **shift < m)
            .map(|shift| {
                let mut cost = 0.0;
                for i in 0..m {
                    let d = sub(
                        rings[station - 1].pts[i],
                        rings[station].pts[(i + shift) % m],
                    );
                    cost += dot(d, d);
                }
                (cost, *shift)
            })
            .collect();
        costs.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let Some((best, shift)) = costs.first().copied() else {
            continue;
        };
        let runner_up = costs.get(1).map(|entry| entry.0).unwrap_or(f64::INFINITY);
        if runner_up - best <= tau {
            return Err(reconcile_refuse(ReconcileError::Ambiguous {
                station,
                best,
                runner_up,
                tau,
            }));
        }
        if shift != 0 {
            rotate_ring(&mut rings[station], shift);
            shifts[station] = shift;
        }
    }
    let fired = reconciled.reordered
        || reconciled
            .insertions
            .iter()
            .any(|records| !records.is_empty())
        || shifts.iter().any(|shift| *shift != 0);
    reconciled.fired = fired;
    reconciled.correspondence = if fired {
        (0..n)
            .map(|station| CorrespondenceRecord {
                station,
                shift: shifts[station],
                insertions: reconciled.insertions[station].clone(),
            })
            .collect()
    } else {
        Vec::new()
    };
    Ok(())
}

/// Rotates one reconciled ring by `shift` dense points, remapping the semantic
/// seam candidates so the next band's argmin sees the same origin set.
fn rotate_ring(ring: &mut Ring, shift: usize) {
    let m = ring.pts.len();
    if m == 0 {
        return;
    }
    let k = shift % m;
    if k == 0 {
        return;
    }
    ring.pts = (0..m).map(|i| ring.pts[(i + k) % m]).collect();
    ring.geoms = (0..m).map(|i| ring.geoms[(i + k) % m]).collect();
    // The carrier nets ride beside the segments; a rotation preserves each
    // segment's direction, so the exact permutation suffices (no recompute).
    ring.segments = (0..m).map(|i| ring.segments[(i + k) % m].clone()).collect();
    ring.smooth_groups = (0..m).map(|i| ring.smooth_groups[(i + k) % m]).collect();
    let remap = |s: usize| (s + m - k) % m;
    ring.candidates = ring.candidates.iter().map(|s| remap(*s)).collect();
    ring.candidates.sort_unstable();
    ring.candidates.dedup();
}

fn model_scale(rings: &[Ring]) -> f64 {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for ring in rings {
        for p in &ring.pts {
            for axis in 0..3 {
                lo[axis] = lo[axis].min(p[axis]);
                hi[axis] = hi[axis].max(p[axis]);
            }
        }
    }
    (0..3)
        .map(|axis| hi[axis] - lo[axis])
        .fold(0.0f64, f64::max)
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
