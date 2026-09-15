//! CT-402C-PROJECTION-COVERAGE-JUNCTIONS — T4 projection coverage and T5
//! junction isolation.
//!
//! Build-spec Wave 4, topology tranche. Normative theory:
//! `docs/CONTACT_ATLAS_SPEC.md` §9 (the finite certified contact atlas —
//! "chart boxes cover the entire zero set and the exclusion boxes cover every
//! point not already covered by a chart box"), §15 (isolated events), §19
//! (T4 projection coverage, T5 trace-junction handling), and §26 (the refusal
//! taxonomy); the theory gap is `docs/THEORY_GAPS_ADMISSION_CONTACT.md`.
//!
//! This leaf closes the two topology obligations left open by CT-402a:
//!
//! * **T4 — projection coverage.** The pair's common parameter box is
//!   partitioned by the CT-402a subdivision engine; every terminal leaf is
//!   either a C0 [`LeafClass::Excluded`], a C1 [`LeafClass::Chart`], or a
//!   [`LeafClass::Junction`] — and a leaf that is none of these is the typed
//!   [`ProjectionRefusal::ProjectionIncomplete`], never a dropped rectangle.
//!   The chart leaves reconnect to CT-402a's cover exactly: the domains and
//!   Krawczyk certificates are the ones CT-402a produced.
//! * **T5 — junction isolation.** A terminal box over which the contact
//!   system's Jacobian is rank-deficient — the CT-400 margin device answers
//!   [`RankMargin::RankUncertified`] (the `sigma_min` enclosure contains zero)
//!   — is a junction candidate. The junction is certified ISOLATED when it is
//!   the *unique* rank-deficient terminal box: every other terminal box is
//!   certified regular (a chart, or a rank-margin-certified C0/refusal box),
//!   so no other singular point shares the subdivision. The junction is typed
//!   [`JunctionBox`] and handed to CT-406. When the rank-deficient region
//!   cannot be confined to one box — a genuinely tangential contact, whose
//!   singular locus has positive dimension — the coverage refuses
//!   [`ProjectionRefusal::ProjectionIncomplete`] at MIN_BOX (the honest limit,
//!   pre-made judgement 3).
//!
//! # One subdivision engine, reused
//!
//! The domain partition is not a second subdivision loop. The module consumes
//! [`chart_cover`](crate::atlas::cover::chart_cover), the CT-402a engine
//! (largest-axis-first, canonical tie-break, MIN_BOX floor), and only
//! *classifies* its terminal boxes: included boxes are charts, excluded boxes
//! are exclusions, and the MIN_BOX `Incomplete` boxes are rank-tested with the
//! CT-400 margin device. The engine already localised the unresolved region to
//! MIN_BOX; this leaf types it (pre-made judgement 1). No analytic singularity
//! classification happens here — that geometry is CT-406's.
//!
//! # The Krawczyk exclusion argument
//!
//! Isolation is a uniqueness claim over the finite partition, not a new
//! numerical operator: a chart box carries a Krawczyk containment certificate
//! (CT-401a) and therefore no unresolved branch; an excluded box carries a C0
//! sign-definite residual and therefore no contact point; a MIN_BOX box whose
//! rank margin certifies `sigma_min_lo > 0` is certified free of a rank
//! deficiency. If exactly one terminal box remains rank-uncertified, every
//! other box is certified regular, so the singular point is isolated to that
//! box. Two or more rank-uncertified boxes mean the singular locus is not a
//! single event and the coverage refuses.
//!
//! # Scope
//!
//! The module is additive and inert: it changes no solver behavior and the
//! certified boolean funnel is untouched. Like the other Wave-4 leaves it is
//! deliberately not registered in the frozen CT-000 `mod.rs` (the packet's
//! `write_allow` covers only this leaf and its suite); the suite compiles it
//! through `#[path]`.

use serde::{Deserialize, Serialize};

use crate::atlas::chart_inclusion::{ChartCertificate, ContactBox, ContactSystem};
use crate::atlas::cover::{CoverConfig, CoverTerminal, chart_cover};
use crate::atlas::margin::{ContactJacobian as RankJacobian, RankMargin, certify_rank_margin};

/// A terminal coverage-box identifier. Deterministic and caller-visible; the
/// identifiers are CT-402a's box identifiers.
pub type BoxId = u64;

/// The projection-coverage configuration: the MIN_BOX floor.
///
/// The floor is the same largest-axis width CT-402a subdivides to; this leaf
/// never picks a second one (pre-made judgement 1). It must be positive and
/// finite for the reused engine to terminate on a finite root.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CoverageConfig {
    /// MIN_BOX: the largest-axis width at or below which an unresolved box is
    /// terminal.
    pub min_width: f64,
}

impl CoverageConfig {
    /// Builds a coverage configuration with the given MIN_BOX floor.
    pub fn new(min_width: f64) -> Self {
        CoverageConfig { min_width }
    }
}

/// A certified junction: a rank-deficient box isolated to MIN_BOX.
///
/// The box carries the CT-400 rank verdict that typed it: `rank` is
/// [`RankMargin::RankUncertified`] (the `sigma_min` enclosure contains zero),
/// so there is no certified positive margin to record. `isolated` is the T5
/// certificate — the box is the unique rank-deficient terminal box of the
/// partition, so no other singular point shares the subdivision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JunctionBox {
    /// The deterministic box identifier (CT-402a's id).
    pub id: BoxId,
    /// The MIN_BOX parameter box the singular point is isolated to.
    pub domain: ContactBox,
    /// Whether the junction is certified isolated (T5). A junction is only
    /// ever emitted with this true; an unisolatable singular region is
    /// refused instead, never emitted as a junction.
    pub isolated: bool,
}

/// The terminal state of one coverage box.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LeafClass {
    /// The box is certified free of the contact curve: a C0 exclusion.
    Excluded,
    /// The box certified a unique contact branch through it: a C1 chart.
    Chart(ChartCertificate),
    /// The box is a certified isolated junction (T5), handed to CT-406.
    Junction(JunctionBox),
    /// The box reached MIN_BOX without a chart, an exclusion, or an isolated
    /// junction: the honest [`ProjectionRefusal::ProjectionIncomplete`].
    Refused,
}

/// One terminal leaf of the projection coverage: its identity, its parameter
/// box, and its class.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoverageBox {
    /// The deterministic box identifier (CT-402a's id).
    pub id: BoxId,
    /// The parameter box `X`.
    pub domain: ContactBox,
    /// The terminal class.
    pub class: LeafClass,
}

impl CoverageBox {
    /// Whether the box is a certified C1 chart.
    pub fn is_chart(&self) -> bool {
        matches!(self.class, LeafClass::Chart(_))
    }

    /// Whether the box is a certified C0 exclusion.
    pub fn is_excluded(&self) -> bool {
        matches!(self.class, LeafClass::Excluded)
    }

    /// Whether the box is a certified isolated junction.
    pub fn is_junction(&self) -> bool {
        matches!(self.class, LeafClass::Junction(_))
    }

    /// Whether the box is a `ProjectionIncomplete` refusal.
    pub fn is_refused(&self) -> bool {
        matches!(self.class, LeafClass::Refused)
    }

    /// The Krawczyk certificate of a chart box, if it is one.
    pub fn certificate(&self) -> Option<&ChartCertificate> {
        match &self.class {
            LeafClass::Chart(certificate) => Some(certificate),
            _ => None,
        }
    }

    /// The junction record of a junction box, if it is one.
    pub fn junction(&self) -> Option<&JunctionBox> {
        match &self.class {
            LeafClass::Junction(junction) => Some(junction),
            _ => None,
        }
    }
}

/// The per-fixture leaf-class histogram the packet reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageCounts {
    /// The number of C0 exclusion leaves.
    pub excluded: usize,
    /// The number of C1 chart leaves.
    pub chart: usize,
    /// The number of isolated junction leaves.
    pub junction: usize,
    /// The number of `ProjectionIncomplete` refusal leaves.
    pub refused: usize,
    /// The total number of terminal leaves.
    pub terminal: usize,
}

/// The typed projection refusal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectionRefusal {
    /// At least one MIN_BOX box could neither be charted, excluded, nor typed
    /// as an isolated junction. The offending terminal boxes are carried so the
    /// caller can escalate them; the refusal is never a silent drop.
    ProjectionIncomplete {
        /// The MIN_BOX boxes that could not be certified either way.
        boxes: Vec<CoverageBox>,
    },
}

impl ProjectionRefusal {
    /// The stable machine slug of this refusal.
    pub fn code(&self) -> &'static str {
        "projection_incomplete"
    }
}

/// The projection coverage of the pair's common parameter box.
///
/// `leaves` holds every terminal box of the reused CT-402a subdivision, in
/// ascending box-id order. The chart leaves are the C1 charts, the excluded
/// leaves are the C0 zero-free boxes, the junction leaves are the isolated T5
/// events, and any refused leaves are the
/// [`ProjectionRefusal::ProjectionIncomplete`] events.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectionCoverage {
    /// The certified contact-curve component seed the cover is built from.
    pub seed: [f64; 3],
    /// The root parameter box that was covered.
    pub root: ContactBox,
    /// The MIN_BOX floor the coverage was built with.
    pub min_width: f64,
    /// The terminal leaves, ascending by box id.
    pub leaves: Vec<CoverageBox>,
}

impl ProjectionCoverage {
    /// The C1 chart leaves.
    pub fn charts(&self) -> impl Iterator<Item = &CoverageBox> {
        self.leaves.iter().filter(|b| b.is_chart())
    }

    /// The C0 exclusion leaves.
    pub fn excluded(&self) -> impl Iterator<Item = &CoverageBox> {
        self.leaves.iter().filter(|b| b.is_excluded())
    }

    /// The isolated junction leaves.
    pub fn junctions(&self) -> impl Iterator<Item = &CoverageBox> {
        self.leaves.iter().filter(|b| b.is_junction())
    }

    /// The `ProjectionIncomplete` refusal leaves.
    pub fn refusals(&self) -> impl Iterator<Item = &CoverageBox> {
        self.leaves.iter().filter(|b| b.is_refused())
    }

    /// The leaf-class histogram.
    pub fn counts(&self) -> CoverageCounts {
        let mut counts = CoverageCounts {
            excluded: 0,
            chart: 0,
            junction: 0,
            refused: 0,
            terminal: self.leaves.len(),
        };
        for leaf in &self.leaves {
            match leaf.class {
                LeafClass::Excluded => counts.excluded += 1,
                LeafClass::Chart(_) => counts.chart += 1,
                LeafClass::Junction(_) => counts.junction += 1,
                LeafClass::Refused => counts.refused += 1,
            }
        }
        counts
    }

    /// Whether the coverage is total: every leaf is excluded, charted, or a
    /// certified isolated junction, with no `ProjectionIncomplete` event.
    pub fn is_total(&self) -> bool {
        self.leaves.iter().all(|b| !b.is_refused())
    }

    /// The typed refusal of this coverage, or `None` when it is total.
    pub fn refusal(&self) -> Option<ProjectionRefusal> {
        let boxes: Vec<CoverageBox> = self.refusals().cloned().collect();
        if boxes.is_empty() {
            None
        } else {
            Some(ProjectionRefusal::ProjectionIncomplete { boxes })
        }
    }
}

/// Builds the raw projection coverage of `root` (refused boxes included).
///
/// This is the T4/T5 classifier over the reused CT-402a partition. It never
/// drops a box: every terminal box, including a MIN_BOX box that neither
/// charts, excludes, nor isolates as a junction, appears in
/// [`ProjectionCoverage::leaves`]. Use [`cover_projection`] when the typed
/// refusal is wanted.
pub fn projection_coverage(
    system: &impl ContactSystem,
    seed: [f64; 3],
    root: ContactBox,
    config: CoverageConfig,
) -> ProjectionCoverage {
    // The one subdivision engine (CT-402a), reused: it returns the terminal
    // boxes with their included/excluded/incomplete state and deterministic ids.
    let cover = chart_cover(system, seed, root, CoverConfig::new(config.min_width));

    // First pass: classify every terminal box. Incomplete boxes are rank-tested
    // with the CT-400 margin device; the rank-uncertified ones are the T5
    // junction candidates and start as refused placeholders.
    let mut leaves: Vec<CoverageBox> = Vec::with_capacity(cover.terminal.len());
    let mut candidates: Vec<usize> = Vec::new();
    for box_ in &cover.terminal {
        let class = match &box_.terminal {
            CoverTerminal::Included(certificate) => LeafClass::Chart(certificate.clone()),
            CoverTerminal::Excluded => LeafClass::Excluded,
            CoverTerminal::Incomplete => {
                if !valid_box(&box_.domain) || rank_margin(system, &box_.domain).is_transversal() {
                    // A malformed box, or a regular box that merely failed to
                    // chart: the honest `ProjectionIncomplete`.
                    LeafClass::Refused
                } else {
                    candidates.push(leaves.len());
                    LeafClass::Refused
                }
            }
        };
        leaves.push(CoverageBox {
            id: box_.id,
            domain: box_.domain,
            class,
        });
    }

    // T5 isolation: the junction is certified only when it is the unique
    // rank-deficient terminal box, so every other leaf is certified regular.
    if candidates.len() == 1 {
        let index = candidates[0];
        let box_ = &leaves[index];
        leaves[index].class = LeafClass::Junction(JunctionBox {
            id: box_.id,
            domain: box_.domain,
            isolated: true,
        });
    }

    ProjectionCoverage {
        seed,
        root,
        min_width: config.min_width,
        leaves,
    }
}

/// Builds the projection coverage and returns the typed
/// [`ProjectionRefusal::ProjectionIncomplete`] when any MIN_BOX box neither
/// charts, excludes, nor isolates as a junction.
pub fn cover_projection(
    system: &impl ContactSystem,
    seed: [f64; 3],
    root: ContactBox,
    config: CoverageConfig,
) -> Result<ProjectionCoverage, ProjectionRefusal> {
    let coverage = projection_coverage(system, seed, root, config);
    match coverage.refusal() {
        Some(refusal) => Err(refusal),
        None => Ok(coverage),
    }
}

// ---------------------------------------------------------------------------
// The CT-400 rank test over the contact system's Jacobian.
// ---------------------------------------------------------------------------

/// The CT-400 rank margin of the contact system over `domain`.
///
/// The chart contact system's interval Jacobian is the `2 x 3` map
/// `dF_r/dx_c`; it is handed to the landed CT-400 device unchanged (row-major,
/// `from_entries`), which forms the smaller Gram matrix `J Jᵀ` and certifies
/// the smallest nonzero singular value. A non-positive enclosure is
/// [`RankMargin::RankUncertified`] — the rank-deficient box T5 isolates.
fn rank_margin(system: &impl ContactSystem, domain: &ContactBox) -> RankMargin {
    let jacobian = system.jacobian(domain);
    let mut entries = Vec::with_capacity(6);
    for row in &jacobian {
        for entry in row {
            entries.push(*entry);
        }
    }
    certify_rank_margin(&RankJacobian::from_entries(2, 3, entries)).answer
}

/// Whether a box is finite and ordered on every axis. A malformed box cannot
/// carry a rank test and stays the honest refusal, never a junction.
fn valid_box(domain: &ContactBox) -> bool {
    domain
        .iter()
        .all(|axis| axis[0].is_finite() && axis[1].is_finite() && axis[0] <= axis[1])
}
