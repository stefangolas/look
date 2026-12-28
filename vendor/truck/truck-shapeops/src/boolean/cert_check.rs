//! TT-2: the Gate-1 certificate checker skeleton (theory §14, §5).
//!
//! The checker is independent of every emitter: it recomputes each claim from
//! the stored certificate data and compares the result with what the data
//! records. It does arithmetic and comparisons only — never a search, never a
//! re-derivation of geometry — so a corrupted witness cannot be accepted by
//! being plausible. The census does not call this module yet; TT-4's
//! arrangement is its production consumer, and the module's tests are its
//! first consumers.
//!
//! # Check families
//!
//! * [`CertFamily::Adjacency`] — every claimed predecessor/successor pair's
//!   guard boxes overlap in all four parameters. The guard is the landed
//!   emitter's `TRACE_ADJACENCY_GUARD` (`nary.rs`), mirrored here because the
//!   checker must not borrow the producer's decision; the recompute is from the
//!   two stored boxes alone.
//! * [`CertFamily::EnclosureSanity`] — every retained four-parameter enclosure
//!   is a finite ordered interval box. At most one axis may be degenerate (the
//!   fixed parameter of the landed Krawczyk system). The link does not store
//!   which axis was fixed, so the checker verifies the structural consequence
//!   rather than inventing an index.
//! * [`CertFamily::FootprintConsistency`] — each maximal-chain end's `(u, v)`
//!   and `(s, t)` footprints are classified against the owning face's
//!   `[0, 1]^2` domain; the class must agree with the chart's recorded
//!   boundary incidences whenever those determine a class. A footprint outside
//!   the domain is a failure.
//! * [`CertFamily::Maximality`] — predecessor/successor indices are in range,
//!   reciprocal, acyclic, and the number of maximal-chain runs equals the
//!   number of runs the indices name. Each link's chart index must address a
//!   landed chart.
//! * [`CertFamily::ExclusionCauses`] — every exclusion-cause record parses to
//!   the landed five-class vocabulary and the per-class counts sum to the
//!   recorded total (the additive ledger rule).
//!
//! The entry point is [`check_contacts`]: one call over the landed
//! [`Contacts`], a per-family pass/fail report, and a named [`CertFailure`]
//! carrying the pair and link indices that locate the corrupted witness.
//!
//! # H-1
//!
//! This module carries `#![deny(clippy::unwrap_used)]`; it is reachable from
//! untrusted geometry and never unwraps.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::wildcard_enum_match_arm
)]

use std::collections::BTreeMap;
use std::fmt;

use crate::boolean::arrangement::Point2;
use crate::face_arrangement::{
    ClippedRegularLeaf, CrossingVerdict, FaceArrangementCertificate, InjectivityCertificate,
    MergedFaceArrangement, PairArrangement, PointClassification, POINT_TOL,
};

use super::nary::{
    CertifiedTraceChain, ChainCell, Contacts, GraphCell, LeafKind, PairOutcome,
    ParameterizedRootWitness, RegularLeaf,
};

/// The guard width of the landed trace-chain adjacency contract, mirrored from
/// `nary.rs`'s `TRACE_ADJACENCY_GUARD`. Two consecutive accepted boxes are
/// adjacent when their widened intervals overlap in all four parameters.
const TRACE_ADJACENCY_GUARD: f64 = 1.0e-5;

/// One independently checked certificate family.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CertFamily {
    /// The claimed chain adjacency recomputes from the stored guard boxes.
    Adjacency,
    /// The stored four-parameter enclosures are well-formed interval boxes.
    EnclosureSanity,
    /// Each chain end's footprint class recomputes against the face domain.
    FootprintConsistency,
    /// The predecessor/successor graph is in range, reciprocal and acyclic.
    Maximality,
    /// The exclusion-cause records parse and their counts sum to the total.
    ExclusionCauses,
    /// The nonvanishing exclusion witness has a strictly positive recompute.
    Exclude,
    /// The uniform parameterized-root witness certifies a graph cell.
    Graph,
    /// Two graph proofs join through a transition box and common root.
    Join,
    /// A separator's signed difference lower bounds are strictly positive.
    Margin,
    /// Every partition leaf has one kind and the closed cover has no boundary
    /// gap.
    Partition,
}

impl CertFamily {
    /// Every family in stable reporting order (TT-2's five first, then TT-3's
    /// five).
    pub const ALL: [Self; 10] = [
        Self::Adjacency,
        Self::EnclosureSanity,
        Self::FootprintConsistency,
        Self::Maximality,
        Self::ExclusionCauses,
        Self::Exclude,
        Self::Graph,
        Self::Join,
        Self::Margin,
        Self::Partition,
    ];

    /// The stable family label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Adjacency => "adjacency",
            Self::EnclosureSanity => "enclosure-sanity",
            Self::FootprintConsistency => "footprint-consistency",
            Self::Maximality => "maximality",
            Self::ExclusionCauses => "exclusion-causes",
            Self::Exclude => "exclude",
            Self::Graph => "graph",
            Self::Join => "join",
            Self::Margin => "margin",
            Self::Partition => "partition",
        }
    }
}

/// One named rejection. The pair and link indices locate the corrupted witness
/// in [`Contacts::pairs`] and [`CertifiedTraceChain::links`] respectively.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CertFailure {
    family: CertFamily,
    pair: Option<usize>,
    link: Option<usize>,
    detail: String,
}

impl CertFailure {
    fn new(
        family: CertFamily,
        pair: Option<usize>,
        link: Option<usize>,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            family,
            pair,
            link,
            detail: detail.into(),
        }
    }

    /// The family whose recompute rejected the witness.
    pub const fn family(&self) -> CertFamily {
        self.family
    }

    /// The broadphase pair index, when the failure names one.
    pub const fn pair_index(&self) -> Option<usize> {
        self.pair
    }

    /// The trace-link index, when the failure names one.
    pub const fn link_index(&self) -> Option<usize> {
        self.link
    }

    /// The human-readable reason.
    pub fn detail(&self) -> &str {
        &self.detail
    }
}

impl fmt::Display for CertFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.pair, self.link) {
            (Some(pair), Some(link)) => write!(
                formatter,
                "{}: pair {pair} link {link}: {}",
                self.family.label(),
                self.detail
            ),
            (Some(pair), None) => {
                write!(
                    formatter,
                    "{}: pair {pair}: {}",
                    self.family.label(),
                    self.detail
                )
            }
            (None, Some(link)) => {
                write!(
                    formatter,
                    "{}: link {link}: {}",
                    self.family.label(),
                    self.detail
                )
            }
            (None, None) => write!(formatter, "{}: {}", self.family.label(), self.detail),
        }
    }
}

impl std::error::Error for CertFailure {}

/// The pass/fail counts of one check family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CertFamilyReport {
    family: CertFamily,
    checked: usize,
    passed: usize,
    failed: usize,
}

impl CertFamilyReport {
    /// The family these counts describe.
    pub const fn family(&self) -> CertFamily {
        self.family
    }

    /// The number of recomputes attempted.
    pub const fn checked(&self) -> usize {
        self.checked
    }

    /// The number that agreed with the stored data.
    pub const fn passed(&self) -> usize {
        self.passed
    }

    /// The number that were rejected.
    pub const fn failed(&self) -> usize {
        self.failed
    }
}

/// The full certificate report. On a clean row every family is present with a
/// zero failure count; [`CertReport::failures`] is empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CertReport {
    families: Vec<CertFamilyReport>,
    failures: Vec<CertFailure>,
}

impl CertReport {
    fn build(audit: &Audit) -> Self {
        let families = CertFamily::ALL
            .iter()
            .copied()
            .map(|family| {
                let (checked, failed) = match audit.tallies.get(&family) {
                    Some(tally) => (tally.checked, tally.failed),
                    None => (0, 0),
                };
                CertFamilyReport {
                    family,
                    checked,
                    passed: checked.saturating_sub(failed),
                    failed,
                }
            })
            .collect();
        Self {
            families,
            failures: audit.failures.clone(),
        }
    }

    /// The per-family counts, in [`CertFamily::ALL`] order.
    pub fn families(&self) -> &[CertFamilyReport] {
        &self.families
    }

    /// The report of one family, when the row was checked.
    pub fn family(&self, family: CertFamily) -> Option<&CertFamilyReport> {
        self.families.iter().find(|report| report.family == family)
    }

    /// Every recorded failure (empty on a clean report).
    pub fn failures(&self) -> &[CertFailure] {
        &self.failures
    }

    /// Whether the row passed every family.
    pub fn is_clean(&self) -> bool {
        self.failures.is_empty()
    }
}

/// The landed exclusion-cause vocabulary (`nsplit.rs`'s `ExclusionClass`),
/// duplicated as data so the checker can parse records without borrowing the
/// emitter's private enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ExclusionCause {
    /// A certified or unresolved trace crosses the cell.
    TraceCrossed,
    /// The cell's chart is singular.
    Singular,
    /// The leaf's authored geometry coincides with another input leaf.
    Coincident,
    /// The leaf is in a disconnected cover component.
    Disconnected,
    /// The carrier could not certify the cell.
    CarrierRefused,
}

impl ExclusionCause {
    /// Every cause in the vocabulary's stable reporting order.
    pub const ALL: [Self; 5] = [
        Self::TraceCrossed,
        Self::Singular,
        Self::Coincident,
        Self::Disconnected,
        Self::CarrierRefused,
    ];

    /// The stable class label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::TraceCrossed => "trace-crossed",
            Self::Singular => "singular",
            Self::Coincident => "coincident",
            Self::Disconnected => "disconnected",
            Self::CarrierRefused => "carrier-refused",
        }
    }

    /// Parse a recorded label. Unknown labels are rejected, never folded into a
    /// default class.
    pub fn parse(label: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|cause| cause.label() == label)
    }

    /// Classify an R2 exclusion witness exactly as the landed R3 emitter does.
    fn of_witness(detail: &str) -> Self {
        if detail.contains("trace crosses the cell") {
            Self::TraceCrossed
        } else if detail.contains("coincides with another input leaf") {
            Self::Coincident
        } else if detail.contains("disconnected cover component") {
            Self::Disconnected
        } else if detail.contains("singular") {
            Self::Singular
        } else {
            Self::CarrierRefused
        }
    }
}

/// One recorded exclusion-cause row: the owning cell and its recorded label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CauseEntry {
    leaf: usize,
    face: u32,
    label: String,
}

impl CauseEntry {
    /// A recorded cause row.
    pub fn new(leaf: usize, face: u32, label: impl Into<String>) -> Self {
        Self {
            leaf,
            face,
            label: label.into(),
        }
    }

    /// The owning leaf index.
    pub const fn leaf(&self) -> usize {
        self.leaf
    }

    /// The owning face id.
    pub const fn face(&self) -> u32 {
        self.face
    }

    /// The recorded class label.
    pub fn label(&self) -> &str {
        &self.label
    }
}

/// The additive exclusion-cause ledger: one entry per non-regular cover cell
/// and the total the emitter recorded. The classes must sum to that total.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CauseLedger {
    entries: Vec<CauseEntry>,
    recorded_total: usize,
}

impl CauseLedger {
    /// An empty ledger whose recorded total is `recorded_total`.
    pub fn new(recorded_total: usize) -> Self {
        Self {
            entries: Vec::new(),
            recorded_total,
        }
    }

    /// Append one recorded cause row.
    pub fn record(&mut self, entry: CauseEntry) {
        self.entries.push(entry);
    }

    /// The recorded cause rows.
    pub fn entries(&self) -> &[CauseEntry] {
        &self.entries
    }

    /// The total the emitter recorded.
    pub const fn recorded_total(&self) -> usize {
        self.recorded_total
    }
}

/// The landed contacts checker: recompute every chain and exclusion-cause
/// claim, and return the full per-family report when the row is clean.
///
/// Any failed recompute is returned as the first named [`CertFailure`]; the
/// caller can locate it by pair/link index. A successful report still exposes
/// the per-family counts so a later adoption can record what was checked.
pub fn check_contacts(contacts: &Contacts) -> Result<CertReport, CertFailure> {
    let mut audit = Audit::default();
    for (pair_index, pair) in contacts.pairs().iter().enumerate() {
        match pair.outcome() {
            PairOutcome::Certified(chain) => {
                let view = ChainView::from_chain(chain);
                check_chain(pair_index, &view, &mut audit);
            }
            PairOutcome::Unresolved(_) | PairOutcome::Refused(_) => {}
        }
    }
    let ledger = cause_ledger(contacts);
    check_cause_ledger(&ledger, &mut audit);

    let report = CertReport::build(&audit);
    match audit.failures.first().cloned() {
        Some(failure) => Err(failure),
        None => Ok(report),
    }
}

fn cause_ledger(contacts: &Contacts) -> CauseLedger {
    let cover = contacts.cover();
    let mut ledger = CauseLedger::new(cover.excluded().len() + cover.singular().len());
    for cell in cover.excluded() {
        let cause = ExclusionCause::of_witness(cell.witness().detail());
        ledger.record(CauseEntry::new(cell.leaf(), cell.face(), cause.label()));
    }
    for cell in cover.singular() {
        ledger.record(CauseEntry::new(
            cell.leaf(),
            cell.face(),
            ExclusionCause::Singular.label(),
        ));
    }
    ledger
}

/// The plain-data view the checks read. Production builds it from the landed
/// [`CertifiedTraceChain`] accessors; the negative suite builds it directly so
/// a deliberately corrupted witness can exercise every rejection path (the
/// producer-only constructors cannot mint malformed landed data).
#[derive(Clone, Debug, PartialEq)]
struct ChainView {
    links: Vec<LinkView>,
    chart_count: usize,
}

#[derive(Clone, Debug, PartialEq)]
struct LinkView {
    enclosure: Option<[[f64; 2]; 4]>,
    predecessor: Option<usize>,
    successor: Option<usize>,
    chart_index: usize,
    chart_incidences: Vec<(u8, i8)>,
}

impl ChainView {
    fn from_chain(chain: &CertifiedTraceChain) -> Self {
        let charts = chain.charts();
        let links = chain
            .links()
            .iter()
            .map(|link| {
                let chart_incidences = match charts.get(link.chart_index()) {
                    Some(chart) => chart
                        .boundary_incidences()
                        .iter()
                        .map(|incidence| (incidence.axis(), incidence.side()))
                        .collect(),
                    None => Vec::new(),
                };
                LinkView {
                    enclosure: link.enclosure().copied(),
                    predecessor: link.predecessor(),
                    successor: link.successor(),
                    chart_index: link.chart_index(),
                    chart_incidences,
                }
            })
            .collect();
        Self {
            links,
            chart_count: charts.len(),
        }
    }

    /// The same maximal-run walk as the landed chain, over the plain-data view.
    fn maximal_chains(&self) -> Vec<Vec<usize>> {
        let mut seen = vec![false; self.links.len()];
        let mut chains = Vec::new();
        for start in 0..self.links.len() {
            if self
                .links
                .get(start)
                .is_some_and(|link| link.predecessor.is_some())
                || seen.get(start).copied().unwrap_or(true)
            {
                continue;
            }
            let mut chain = Vec::new();
            let mut cursor = Some(start);
            while let Some(index) = cursor {
                if seen.get(index).copied().unwrap_or(true) {
                    break;
                }
                if let Some(slot) = seen.get_mut(index) {
                    *slot = true;
                }
                chain.push(index);
                cursor = self.links.get(index).and_then(|link| link.successor);
            }
            chains.push(chain);
        }
        for index in 0..self.links.len() {
            if !seen.get(index).copied().unwrap_or(true) {
                if let Some(slot) = seen.get_mut(index) {
                    *slot = true;
                }
                chains.push(vec![index]);
            }
        }
        chains
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct FamilyTally {
    checked: usize,
    failed: usize,
}

#[derive(Default)]
struct Audit {
    tallies: BTreeMap<CertFamily, FamilyTally>,
    failures: Vec<CertFailure>,
}

impl Audit {
    fn record<F>(
        &mut self,
        family: CertFamily,
        pair: Option<usize>,
        link: Option<usize>,
        ok: bool,
        detail: F,
    ) where
        F: FnOnce() -> String,
    {
        let tally = self.tallies.entry(family).or_default();
        tally.checked += 1;
        if ok {
            return;
        }
        tally.failed += 1;
        self.failures
            .push(CertFailure::new(family, pair, link, detail()));
    }
}

fn check_chain(pair_index: usize, view: &ChainView, audit: &mut Audit) {
    check_enclosure_sanity(pair_index, view, audit);
    check_adjacency(pair_index, view, audit);
    check_footprint_consistency(pair_index, view, audit);
    check_maximality(pair_index, view, audit);
}

fn check_enclosure_sanity(pair_index: usize, view: &ChainView, audit: &mut Audit) {
    for (link_index, link) in view.links.iter().enumerate() {
        let Some(enclosure) = link.enclosure else {
            continue;
        };
        let ok = enclosure_sane(enclosure);
        audit.record(
            CertFamily::EnclosureSanity,
            Some(pair_index),
            Some(link_index),
            ok,
            || {
                format!(
                    "pair {pair_index} link {link_index}: the stored enclosure {enclosure:?} is not a finite ordered four-parameter box (or degenerates on more than the one fixed axis)"
                )
            },
        );
    }
}

/// A finite ordered four-parameter box with at most one degenerate axis (the
/// fixed parameter of the landed Krawczyk system).
fn enclosure_sane(enclosure: [[f64; 2]; 4]) -> bool {
    let mut degenerate = 0usize;
    for interval in enclosure {
        let [low, high] = interval;
        if !low.is_finite() || !high.is_finite() || low > high {
            return false;
        }
        if low == high {
            degenerate += 1;
        }
    }
    degenerate <= 1
}

fn check_adjacency(pair_index: usize, view: &ChainView, audit: &mut Audit) {
    for (link_index, link) in view.links.iter().enumerate() {
        let Some(successor) = link.successor else {
            continue;
        };
        let Some(right) = view.links.get(successor) else {
            // The dangling index is rejected by the maximality family; there is
            // no second box to recompute adjacency against.
            continue;
        };
        let ok = match (link.enclosure, right.enclosure) {
            (Some(left_box), Some(right_box)) => guard_boxes_overlap(left_box, right_box),
            _ => false,
        };
        audit.record(
            CertFamily::Adjacency,
            Some(pair_index),
            Some(link_index),
            ok,
            || {
                format!(
                    "pair {pair_index} link {link_index} -> {successor}: the stored guard boxes do not overlap in all four parameters"
                )
            },
        );
    }
}

fn guard_boxes_overlap(left: [[f64; 2]; 4], right: [[f64; 2]; 4]) -> bool {
    for axis in 0..4 {
        let Some(left_interval) = left.get(axis) else {
            return false;
        };
        let Some(right_interval) = right.get(axis) else {
            return false;
        };
        let [left_low, left_high] = *left_interval;
        let [right_low, right_high] = *right_interval;
        if !(left_low - TRACE_ADJACENCY_GUARD <= right_high + TRACE_ADJACENCY_GUARD
            && right_low - TRACE_ADJACENCY_GUARD <= left_high + TRACE_ADJACENCY_GUARD)
        {
            return false;
        }
    }
    true
}

/// Which face of the pair a footprint is projected onto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    /// The pair's left face: parameters `(u, v)`.
    Left,
    /// The pair's right face: parameters `(s, t)`.
    Right,
}

impl Side {
    const fn offset(self) -> usize {
        match self {
            Self::Left => 0,
            Self::Right => 2,
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Left => "left (u, v)",
            Self::Right => "right (s, t)",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FootprintClass {
    Interior,
    BoundaryAdjacent,
    Outside,
}

impl FootprintClass {
    const fn label(self) -> &'static str {
        match self {
            Self::Interior => "interior",
            Self::BoundaryAdjacent => "boundary-adjacent",
            Self::Outside => "outside",
        }
    }
}

fn check_footprint_consistency(pair_index: usize, view: &ChainView, audit: &mut Audit) {
    for chain in view.maximal_chains() {
        let first_index = chain.first().copied();
        let last_index = chain.last().copied();
        let mut ends = Vec::new();
        if let Some(index) = first_index {
            if let Some(link) = view.links.get(index) {
                ends.push(("first", index, link));
            }
        }
        if let Some(index) = last_index {
            if Some(index) != first_index {
                if let Some(link) = view.links.get(index) {
                    ends.push(("last", index, link));
                }
            }
        }

        for (end_label, link_index, link) in ends {
            let Some(enclosure) = link.enclosure else {
                continue;
            };
            for side in [Side::Left, Side::Right] {
                let footprint = classify_footprint(enclosure, side.offset());
                let recorded = chart_endpoint_class(&link.chart_incidences);
                let ok = match footprint {
                    FootprintClass::Outside => false,
                    FootprintClass::Interior | FootprintClass::BoundaryAdjacent => match recorded {
                        Some(class) => class == footprint,
                        None => true,
                    },
                };
                audit.record(
                    CertFamily::FootprintConsistency,
                    Some(pair_index),
                    Some(link_index),
                    ok,
                    || {
                        let recorded_label = match recorded {
                            Some(class) => class.label(),
                            None => "undecidable",
                        };
                        format!(
                            "pair {pair_index} link {link_index}: the {end_label} footprint on the {} face recomputes {} but the chart records {recorded_label}",
                            side.label(),
                            footprint.label()
                        )
                    },
                );
            }
        }
    }
}

/// Classify a `(u, v)` or `(s, t)` footprint against the owning face's
/// `[0, 1]^2` domain. A box that intersects the domain but touches no edge is
/// outside the domain's closure and is not a certificate.
fn classify_footprint(enclosure: [[f64; 2]; 4], offset: usize) -> FootprintClass {
    let Some(u) = enclosure.get(offset).copied() else {
        return FootprintClass::Outside;
    };
    let Some(v) = enclosure.get(offset + 1).copied() else {
        return FootprintClass::Outside;
    };
    let [u0, u1] = u;
    let [v0, v1] = v;
    if !u0.is_finite()
        || !u1.is_finite()
        || !v0.is_finite()
        || !v1.is_finite()
        || u0 > u1
        || v0 > v1
    {
        return FootprintClass::Outside;
    }
    if u0 > 0.0 && u1 < 1.0 && v0 > 0.0 && v1 < 1.0 {
        return FootprintClass::Interior;
    }
    let intersects = u0 <= 1.0 && u1 >= 0.0 && v0 <= 1.0 && v1 >= 0.0;
    let touches = u0 <= 0.0 || u1 >= 1.0 || v0 <= 0.0 || v1 >= 1.0;
    if intersects && touches {
        FootprintClass::BoundaryAdjacent
    } else {
        FootprintClass::Outside
    }
}

/// The endpoint class the chart's recorded incidences determine. Only exactly
/// two incidences determine `boundary-adjacent`; anything else is undecidable
/// and cannot contradict the footprint.
fn chart_endpoint_class(incidences: &[(u8, i8)]) -> Option<FootprintClass> {
    if incidences.len() == 2 {
        Some(FootprintClass::BoundaryAdjacent)
    } else {
        None
    }
}

fn check_maximality(pair_index: usize, view: &ChainView, audit: &mut Audit) {
    let n = view.links.len();
    let mut problem: Option<String> = None;

    for (index, link) in view.links.iter().enumerate() {
        if link.chart_index >= view.chart_count {
            problem = Some(format!(
                "pair {pair_index} link {index}: chart index {} is outside the chain's {} charts",
                link.chart_index, view.chart_count
            ));
            break;
        }
        if let Some(predecessor) = link.predecessor {
            if predecessor >= n {
                problem = Some(format!(
                    "pair {pair_index} link {index}: predecessor {predecessor} is dangling (the chain has {n} links)"
                ));
                break;
            }
            if view
                .links
                .get(predecessor)
                .and_then(|other| other.successor)
                != Some(index)
            {
                problem = Some(format!(
                    "pair {pair_index} link {index}: predecessor {predecessor} does not name this link as its successor"
                ));
                break;
            }
        }
        if let Some(successor) = link.successor {
            if successor >= n {
                problem = Some(format!(
                    "pair {pair_index} link {index}: successor {successor} is dangling (the chain has {n} links)"
                ));
                break;
            }
            if view
                .links
                .get(successor)
                .and_then(|other| other.predecessor)
                != Some(index)
            {
                problem = Some(format!(
                    "pair {pair_index} link {index}: successor {successor} does not name this link as its predecessor"
                ));
                break;
            }
        }
    }

    if problem.is_none() {
        for start in 0..n {
            let mut cursor = Some(start);
            let mut steps = 0usize;
            while let Some(index) = cursor {
                if steps > n {
                    problem = Some(format!(
                        "pair {pair_index}: the successor relation contains a cycle through link {start}"
                    ));
                    break;
                }
                cursor = view.links.get(index).and_then(|link| link.successor);
                steps += 1;
            }
            if problem.is_some() {
                break;
            }
        }
    }

    if problem.is_none() {
        let starts = view
            .links
            .iter()
            .filter(|link| link.predecessor.is_none())
            .count();
        let chains = view.maximal_chains();
        if starts != chains.len() {
            problem = Some(format!(
                "pair {pair_index}: maximal_chains reports {} runs but the stored predecessor/successor indices name {starts} starts",
                chains.len()
            ));
        } else {
            let mut seen = vec![false; n];
            let mut duplicate = false;
            for chain in &chains {
                for &index in chain {
                    if let Some(slot) = seen.get_mut(index) {
                        if *slot {
                            duplicate = true;
                        }
                        *slot = true;
                    }
                }
            }
            if duplicate || seen.iter().any(|visited| !visited) {
                problem = Some(format!(
                    "pair {pair_index}: maximal_chains does not partition the chain links (duplicate or missing index)"
                ));
            }
        }
    }

    let ok = problem.is_none();
    let detail = problem.unwrap_or_default();
    audit.record(CertFamily::Maximality, Some(pair_index), None, ok, || {
        detail
    });
}

fn check_cause_ledger(ledger: &CauseLedger, audit: &mut Audit) {
    let mut counts: BTreeMap<ExclusionCause, usize> = BTreeMap::new();
    for (index, entry) in ledger.entries.iter().enumerate() {
        match ExclusionCause::parse(entry.label()) {
            Some(cause) => {
                *counts.entry(cause).or_insert(0) += 1;
                audit.record(CertFamily::ExclusionCauses, None, None, true, String::new);
            }
            None => {
                let detail = format!(
                    "cause entry {index} (leaf {} face {}): {:?} is not in the exclusion-cause vocabulary",
                    entry.leaf(),
                    entry.face(),
                    entry.label()
                );
                audit.record(CertFamily::ExclusionCauses, None, None, false, || detail);
            }
        }
    }

    let sum: usize = counts.values().copied().sum();
    let total = ledger.recorded_total();
    let ok = sum == total;
    audit.record(CertFamily::ExclusionCauses, None, None, ok, || {
        format!("the exclusion-cause counts sum to {sum} but the recorded total is {total}")
    });
}

// ---------------------------------------------------------------------------
// TT-3: the five Addendum checker families.
// ---------------------------------------------------------------------------

/// The arithmetic form of a nonvanishing witness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NonzeroKind {
    /// Componentwise Bernstein exclusion with a certified positive denominator.
    Bernstein,
    /// A plain interval (or Krawczyk) exclusion bound.
    Interval,
}

/// A nonvanishing witness over a rational cell. The checker recomputes the
/// lower bound from the component intervals and the certified denominator and
/// requires it to be strictly positive and equal to the stored bound.
#[derive(Clone, Debug, PartialEq)]
pub struct NonzeroWitness {
    kind: NonzeroKind,
    cell: [[f64; 2]; 4],
    components: Vec<(f64, f64)>,
    denominator_lower: f64,
    sign: i8,
    lower_bound: f64,
}

impl NonzeroWitness {
    /// The producer-only constructor. It checks structure, not the claim: the
    /// checker owns the recompute.
    #[doc(hidden)]
    pub fn from_parts(
        kind: NonzeroKind,
        cell: [[f64; 2]; 4],
        components: Vec<(f64, f64)>,
        denominator_lower: f64,
        sign: i8,
        lower_bound: f64,
    ) -> Option<Self> {
        if !box_ordered(cell)
            || components
                .iter()
                .any(|&(lo, hi)| !lo.is_finite() || !hi.is_finite() || lo > hi)
            || !denominator_lower.is_finite()
            || denominator_lower <= 0.0
            || !(sign == -1 || sign == 1)
            || !lower_bound.is_finite()
        {
            return None;
        }
        Some(Self {
            kind,
            cell,
            components,
            denominator_lower,
            sign,
            lower_bound,
        })
    }

    /// The arithmetic form.
    pub const fn kind(&self) -> NonzeroKind {
        self.kind
    }

    /// The rational parameter cell.
    pub const fn cell(&self) -> [[f64; 2]; 4] {
        self.cell
    }

    /// The component intervals of the defining numerator.
    pub fn components(&self) -> &[(f64, f64)] {
        &self.components
    }

    /// The certified positive denominator lower bound.
    pub const fn denominator_lower(&self) -> f64 {
        self.denominator_lower
    }

    /// The certified sign.
    pub const fn sign(&self) -> i8 {
        self.sign
    }

    /// The recorded lower bound the checker must reproduce.
    pub const fn lower_bound(&self) -> f64 {
        self.lower_bound
    }
}

/// One graph proof: a [`GraphCell`] plus the chart data a join needs.
#[derive(Clone, Debug, PartialEq)]
pub struct GraphProof {
    cell: GraphCell,
    projection: u8,
    incidences: Vec<(u8, i8)>,
}

impl GraphProof {
    /// The producer-only constructor. The projection is a world axis and every
    /// incidence is a valid face axis/side pair.
    #[doc(hidden)]
    pub fn from_parts(cell: GraphCell, projection: u8, incidences: Vec<(u8, i8)>) -> Option<Self> {
        if projection < 3
            && incidences
                .iter()
                .all(|&(axis, side)| axis < 3 && (side == -1 || side == 1))
        {
            Some(Self {
                cell,
                projection,
                incidences,
            })
        } else {
            None
        }
    }

    /// The exact graph cell.
    pub const fn cell(&self) -> &GraphCell {
        &self.cell
    }

    /// The transverse projection axis.
    pub const fn projection(&self) -> u8 {
        self.projection
    }

    /// The chart's boundary incidences.
    pub fn incidences(&self) -> &[(u8, i8)] {
        &self.incidences
    }
}

/// One join witness over two graph proofs: the transition box, the
/// common-section root, the rank minor, orientation/incidence and join-region
/// coverage.
#[derive(Clone, Debug, PartialEq)]
pub struct JoinWitness {
    first: GraphProof,
    second: GraphProof,
    transition_box: [[f64; 2]; 4],
    common_root: ParameterizedRootWitness,
    rank_minor: [[f64; 3]; 3],
    rank_interval: (f64, f64),
    orientation: i8,
    join_region: Vec<[[f64; 2]; 4]>,
}

impl JoinWitness {
    /// The producer-only constructor. Structural validation only; the checker
    /// recomputes the join conditions.
    #[doc(hidden)]
    pub fn from_parts(
        first: GraphProof,
        second: GraphProof,
        transition_box: [[f64; 2]; 4],
        common_root: ParameterizedRootWitness,
        rank_minor: [[f64; 3]; 3],
        rank_interval: (f64, f64),
        orientation: i8,
        join_region: Vec<[[f64; 2]; 4]>,
    ) -> Option<Self> {
        if !box_ordered(transition_box)
            || !rank_interval.0.is_finite()
            || !rank_interval.1.is_finite()
            || !(orientation == -1 || orientation == 1)
            || join_region.is_empty()
            || join_region.iter().any(|&box_| !box_ordered(box_))
        {
            return None;
        }
        Some(Self {
            first,
            second,
            transition_box,
            common_root,
            rank_minor,
            rank_interval,
            orientation,
            join_region,
        })
    }

    /// The first graph proof.
    pub const fn first(&self) -> &GraphProof {
        &self.first
    }

    /// The second graph proof.
    pub const fn second(&self) -> &GraphProof {
        &self.second
    }

    /// The transition box `(u, v, s, t)`.
    pub const fn transition_box(&self) -> [[f64; 2]; 4] {
        self.transition_box
    }

    /// The common-section root witness.
    pub const fn common_root(&self) -> &ParameterizedRootWitness {
        &self.common_root
    }

    /// The rank witness minor.
    pub const fn rank_minor(&self) -> [[f64; 3]; 3] {
        self.rank_minor
    }

    /// The certified nonzero determinant interval of the rank minor.
    pub const fn rank_interval(&self) -> (f64, f64) {
        self.rank_interval
    }

    /// The orientation sign.
    pub const fn orientation(&self) -> i8 {
        self.orientation
    }

    /// The join-region coverage pieces.
    pub fn join_region(&self) -> &[[[f64; 2]; 4]] {
        &self.join_region
    }
}

/// One separator piece: both signed difference intervals and their recorded
/// lower bounds. No external delta enters the checker.
#[derive(Clone, Debug, PartialEq)]
pub struct MarginPiece {
    first_difference: (f64, f64),
    second_difference: (f64, f64),
    first_lower: f64,
    second_lower: f64,
}

impl MarginPiece {
    /// The producer-only constructor.
    #[doc(hidden)]
    pub fn from_parts(
        first_difference: (f64, f64),
        second_difference: (f64, f64),
        first_lower: f64,
        second_lower: f64,
    ) -> Self {
        Self {
            first_difference,
            second_difference,
            first_lower,
            second_lower,
        }
    }

    /// The signed difference interval on the first side.
    pub const fn first_difference(&self) -> (f64, f64) {
        self.first_difference
    }

    /// The signed difference interval on the second side.
    pub const fn second_difference(&self) -> (f64, f64) {
        self.second_difference
    }

    /// The recorded first lower bound.
    pub const fn first_lower(&self) -> f64 {
        self.first_lower
    }

    /// The recorded second lower bound.
    pub const fn second_lower(&self) -> f64 {
        self.second_lower
    }
}

/// A separator witness over two graph proofs.
#[derive(Clone, Debug, PartialEq)]
pub struct SeparatorWitness {
    first: GraphProof,
    second: GraphProof,
    pieces: Vec<MarginPiece>,
}

impl SeparatorWitness {
    /// The producer-only constructor.
    #[doc(hidden)]
    pub fn from_parts(
        first: GraphProof,
        second: GraphProof,
        pieces: Vec<MarginPiece>,
    ) -> Option<Self> {
        if pieces.is_empty() {
            return None;
        }
        Some(Self {
            first,
            second,
            pieces,
        })
    }

    /// The first graph proof.
    pub const fn first(&self) -> &GraphProof {
        &self.first
    }

    /// The second graph proof.
    pub const fn second(&self) -> &GraphProof {
        &self.second
    }

    /// The separator pieces.
    pub fn pieces(&self) -> &[MarginPiece] {
        &self.pieces
    }
}

/// One partition leaf: exactly one kind, its closed cell, and its boundary
/// ownership/overlap record.
#[derive(Clone, Debug, PartialEq)]
pub struct PartitionLeaf {
    kind: LeafKind,
    cell: [[f64; 2]; 4],
    classified: bool,
    boundary_owner: bool,
    overlaps: Vec<usize>,
}

impl PartitionLeaf {
    /// The producer-only constructor.
    #[doc(hidden)]
    pub fn from_parts(
        kind: LeafKind,
        cell: [[f64; 2]; 4],
        classified: bool,
        boundary_owner: bool,
        overlaps: Vec<usize>,
    ) -> Self {
        Self {
            kind,
            cell,
            classified,
            boundary_owner,
            overlaps,
        }
    }

    /// The leaf kind (A2).
    pub const fn kind(&self) -> LeafKind {
        self.kind
    }

    /// The closed cell.
    pub const fn cell(&self) -> [[f64; 2]; 4] {
        self.cell
    }

    /// Whether the emitter claims this leaf as classified.
    pub const fn classified(&self) -> bool {
        self.classified
    }

    /// Whether the leaf explicitly owns its boundary.
    pub const fn boundary_owner(&self) -> bool {
        self.boundary_owner
    }

    /// The checked overlap identities.
    pub fn overlaps(&self) -> &[usize] {
        &self.overlaps
    }
}

/// The partition witness A2/A5 requires: a closed-cell cover of the domain by
/// leaves carrying exactly one `LeafKind`.
#[derive(Clone, Debug, PartialEq)]
pub struct PartitionWitness {
    domain: [[f64; 2]; 4],
    leaves: Vec<PartitionLeaf>,
}

impl PartitionWitness {
    /// The producer-only constructor.
    #[doc(hidden)]
    pub fn from_parts(domain: [[f64; 2]; 4], leaves: Vec<PartitionLeaf>) -> Option<Self> {
        if !box_ordered(domain) || leaves.is_empty() {
            return None;
        }
        Some(Self { domain, leaves })
    }

    /// The closed domain box.
    pub const fn domain(&self) -> [[f64; 2]; 4] {
        self.domain
    }

    /// The partition leaves.
    pub fn leaves(&self) -> &[PartitionLeaf] {
        &self.leaves
    }
}

/// The measured composition of one complete partition record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartitionRecord {
    leaves: usize,
    graph_leaves: usize,
    exclude_leaves: usize,
    typed_u_leaves: usize,
}

impl PartitionRecord {
    /// A recorded partition composition.
    pub const fn new(
        leaves: usize,
        graph_leaves: usize,
        exclude_leaves: usize,
        typed_u_leaves: usize,
    ) -> Self {
        Self {
            leaves,
            graph_leaves,
            exclude_leaves,
            typed_u_leaves,
        }
    }

    /// Counts the leaves of a partition witness by kind.
    pub fn of(partition: &PartitionWitness) -> Self {
        let mut record = Self::new(partition.leaves().len(), 0, 0, 0);
        for leaf in partition.leaves() {
            match leaf.kind() {
                LeafKind::Graph => record.graph_leaves += 1,
                LeafKind::Exclude => record.exclude_leaves += 1,
                LeafKind::TypedU => record.typed_u_leaves += 1,
            }
        }
        record
    }

    /// The total number of leaves.
    pub const fn leaves(&self) -> usize {
        self.leaves
    }

    /// The exact Graph leaves.
    pub const fn graph_leaves(&self) -> usize {
        self.graph_leaves
    }

    /// The excluded leaves.
    pub const fn exclude_leaves(&self) -> usize {
        self.exclude_leaves
    }

    /// The typed-unresolved leaves.
    pub const fn typed_u_leaves(&self) -> usize {
        self.typed_u_leaves
    }
}

/// The §5 completeness identity certificate of one pair domain (T3.1's
/// `ExclusionRegionCertificate` fields plus the partition record).
///
/// A certificate exists only for a checked cover with no TypedU leaf: every
/// cell is either an exact Graph leaf or an Exclude leaf carrying a
/// componentwise nonvanishing witness. The rounding policy is the declared
/// certified RN+ulp arithmetic; separator refs are optional boundary-ordering
/// data and never substitute for direct exclusion.
#[derive(Clone, Debug, PartialEq)]
pub struct CompletenessCertificate {
    domain: [[f64; 2]; 4],
    partition: PartitionWitness,
    exclusions: Vec<NonzeroWitness>,
    record: PartitionRecord,
    rounding_policy: String,
    separator_refs: Vec<usize>,
}

impl CompletenessCertificate {
    /// The producer-only constructor. It refuses a partition with any TypedU
    /// leaf, or whose Exclude leaves do not match the supplied witnesses.
    #[doc(hidden)]
    pub fn from_parts(
        partition: PartitionWitness,
        exclusions: Vec<NonzeroWitness>,
    ) -> Option<Self> {
        let record = PartitionRecord::of(&partition);
        if record.typed_u_leaves != 0 || record.leaves == 0 {
            return None;
        }
        if record.exclude_leaves != exclusions.len() {
            return None;
        }
        let domain = partition.domain();
        for leaf in partition.leaves() {
            if leaf.kind() != LeafKind::Exclude {
                continue;
            }
            let found = exclusions
                .iter()
                .any(|witness| clip_cell(witness.cell(), domain) == leaf.cell());
            if !found {
                return None;
            }
        }
        Some(Self {
            domain,
            partition,
            exclusions,
            record,
            rounding_policy: "RN+ulp".to_string(),
            separator_refs: Vec::new(),
        })
    }

    /// The certified pair domain.
    pub const fn domain(&self) -> [[f64; 2]; 4] {
        self.domain
    }

    /// The checked closed-cell cover.
    pub const fn partition(&self) -> &PartitionWitness {
        &self.partition
    }

    /// The admitted nonvanishing witnesses, one per Exclude leaf.
    pub fn exclusions(&self) -> &[NonzeroWitness] {
        &self.exclusions
    }

    /// The partition composition record.
    pub const fn record(&self) -> PartitionRecord {
        self.record
    }

    /// The declared arithmetic of the certificate.
    pub fn rounding_policy(&self) -> &str {
        &self.rounding_policy
    }

    /// The optional F1 separator refs (boundary ordering only).
    pub fn separator_refs(&self) -> &[usize] {
        &self.separator_refs
    }
}

fn clip_cell(cell: [[f64; 2]; 4], domain: [[f64; 2]; 4]) -> [[f64; 2]; 4] {
    let mut out = [[0.0, 0.0]; 4];
    for axis in 0..4 {
        out[axis] = [
            cell[axis][0].max(domain[axis][0]),
            cell[axis][1].min(domain[axis][1]),
        ];
    }
    out
}

/// The positive completeness branch of the partition checker (theory §5): the
/// cover is checked by [`check_partition`] and additionally requires zero
/// TypedU leaves, the recorded composition, and one admitted nonvanishing
/// witness per Exclude leaf.
pub fn check_completeness(certificate: &CompletenessCertificate) -> Result<(), CertFailure> {
    check_partition(&certificate.partition)?;
    if certificate.partition.domain() != certificate.domain {
        return Err(CertFailure::new(
            CertFamily::Partition,
            None,
            None,
            "the completeness certificate domain disagrees with its partition",
        ));
    }
    let record = PartitionRecord::of(&certificate.partition);
    if record != certificate.record {
        return Err(CertFailure::new(
            CertFamily::Partition,
            None,
            None,
            "the completeness certificate composition does not recompute",
        ));
    }
    if record.typed_u_leaves != 0 {
        return Err(CertFailure::new(
            CertFamily::Partition,
            None,
            None,
            "a cover with a TypedU leaf can never be accepted Complete",
        ));
    }
    let leaves = certificate.partition.leaves();
    let mut matched = vec![false; certificate.exclusions.len()];
    for leaf in leaves
        .iter()
        .filter(|leaf| leaf.kind() == LeafKind::Exclude)
    {
        let mut found = false;
        for (index, witness) in certificate.exclusions.iter().enumerate() {
            if clip_cell(witness.cell(), certificate.domain) == leaf.cell() {
                matched[index] = true;
                found = true;
                break;
            }
        }
        if !found {
            return Err(CertFailure::new(
                CertFamily::Partition,
                None,
                None,
                "an Exclude leaf has no admitted nonvanishing witness",
            ));
        }
    }
    if matched.iter().any(|matched| !matched) {
        return Err(CertFailure::new(
            CertFamily::Partition,
            None,
            None,
            "a completeness witness is not owned by an Exclude leaf",
        ));
    }
    for witness in &certificate.exclusions {
        check_exclude(witness)?;
    }
    if certificate.rounding_policy != "RN+ulp" {
        return Err(CertFailure::new(
            CertFamily::Partition,
            None,
            None,
            "the completeness certificate does not declare the certified RN+ulp arithmetic",
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// TT-6: the five-stage planar face-arrangement checker (A3.3).
// ---------------------------------------------------------------------------

/// One stage of the A3.3 five-stage accept verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ArrangementStage {
    /// Stage 1: the 2D partition table and its 4D preimage bijection.
    PartitionBijection,
    /// Stage 2: pairwise arc disjointness and the certified cyclic order.
    Disjointness,
    /// Stage 3: the DCEL, C4 valence and C5 face closure.
    Dcel,
    /// Stage 4: the material-side sign flip at every transversal arc.
    SignFlip,
    /// Stage 5: unresolved regions carried as certified excised holes.
    Unresolved,
}

impl ArrangementStage {
    /// The five stages in reporting order.
    pub const ALL: [Self; 5] = [
        Self::PartitionBijection,
        Self::Disjointness,
        Self::Dcel,
        Self::SignFlip,
        Self::Unresolved,
    ];

    /// The stable stage label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::PartitionBijection => "partition-bijection",
            Self::Disjointness => "disjointness",
            Self::Dcel => "dcel",
            Self::SignFlip => "sign-flip",
            Self::Unresolved => "unresolved",
        }
    }
}

/// The pass/fail record of one stage.
#[derive(Clone, Debug, PartialEq)]
pub struct StageVerdict {
    /// The stage.
    pub stage: ArrangementStage,
    /// Whether the stage accepted.
    pub accepted: bool,
    /// The stage's itemized detail.
    pub detail: String,
}

/// The one accept verdict of the five-stage A3.3 checker.
#[derive(Clone, Debug, PartialEq)]
pub struct ArrangementVerdict {
    /// Whether all five stages accepted.
    pub accepted: bool,
    /// The stage-by-stage table, in [`ArrangementStage::ALL`] order.
    pub stages: Vec<StageVerdict>,
    /// Every named refusal (empty on an accepted arrangement).
    pub refusals: Vec<String>,
}

impl ArrangementVerdict {
    /// The stage record, when present.
    pub fn stage(&self, stage: ArrangementStage) -> Option<&StageVerdict> {
        self.stages.iter().find(|record| record.stage == stage)
    }

    /// The deterministic one-line verdict (the L3 observable).
    pub fn summary_line(&self) -> String {
        let table = self
            .stages
            .iter()
            .map(|record| {
                format!(
                    "{}={}",
                    record.stage.label(),
                    if record.accepted { "accept" } else { "REFUSE" }
                )
            })
            .collect::<Vec<_>>()
            .join(" ");
        format!(
            "TT-6 A3.3: accepted={} stages[{}] refusals[{}]",
            self.accepted,
            table,
            self.refusals.join("; ")
        )
    }
}

/// The one accept verdict of the five-stage A3.3 checker. Every stage
/// recomputes its claim from the stored certificate data.
pub fn check_face_arrangement(certificate: &FaceArrangementCertificate) -> ArrangementVerdict {
    let mut stages = Vec::with_capacity(5);
    let mut refusals = Vec::new();
    let stage_results = [
        (
            ArrangementStage::PartitionBijection,
            check_arrangement_partition(certificate),
        ),
        (
            ArrangementStage::Disjointness,
            check_arrangement_disjointness(certificate),
        ),
        (ArrangementStage::Dcel, check_arrangement_dcel(certificate)),
        (
            ArrangementStage::SignFlip,
            check_arrangement_signs(certificate),
        ),
        (
            ArrangementStage::Unresolved,
            check_arrangement_unresolved(certificate),
        ),
    ];
    for (stage, failures) in stage_results {
        let accepted = failures.is_empty();
        let detail = if accepted {
            format!("{}: accept", stage.label())
        } else {
            format!("{}: {} refusal(s)", stage.label(), failures.len())
        };
        refusals.extend(failures.iter().cloned());
        stages.push(StageVerdict {
            stage,
            accepted,
            detail,
        });
    }
    ArrangementVerdict {
        accepted: stages.iter().all(|record| record.accepted),
        stages,
        refusals,
    }
}

/// The merged multi-pair arrangement verdict: the meet of every pair's
/// five-stage verdict plus the cross-pair invariants (the merged cover is
/// exactly the per-pair composition, and lifted regular leaves on a shared face
/// never overlap across pairs).
#[derive(Clone, Debug, PartialEq)]
pub struct MergedArrangementVerdict {
    /// Whether every pair accepted and every cross-pair invariant holds.
    pub accepted: bool,
    /// The per-pair five-stage verdicts, in input order.
    pub pairs: Vec<ArrangementVerdict>,
    /// Every named cross-pair refusal (empty on acceptance).
    pub refusals: Vec<String>,
    /// The graded (non-certified) band leaves checked structurally (G-1). They
    /// are reported separately and never counted as certified.
    pub graded_leaves: usize,
}

impl MergedArrangementVerdict {
    /// The per-pair verdict at `index`, when present.
    pub fn pair(&self, index: usize) -> Option<&ArrangementVerdict> {
        self.pairs.get(index)
    }

    /// The deterministic one-line merged verdict (the L2 observable).
    pub fn summary_line(&self) -> String {
        let table = self
            .pairs
            .iter()
            .enumerate()
            .map(|(index, verdict)| {
                format!(
                    "{index}:{}",
                    if verdict.accepted { "accept" } else { "REFUSE" }
                )
            })
            .collect::<Vec<_>>()
            .join(" ");
        format!(
            "TT-6 merged A3.3: accepted={} pairs[{}] graded={} refusals[{}]",
            self.accepted,
            table,
            self.graded_leaves,
            self.refusals.join("; ")
        )
    }
}

/// The merged-cover acceptance path (TT-6.1 B/checker): re-runs the five
/// stages on every per-pair certificate and checks that the global cover is
/// exactly their composition. The global verdict is the meet.
pub fn check_merged_face_arrangement(merged: &MergedFaceArrangement) -> MergedArrangementVerdict {
    let mut refusals = Vec::new();
    let mut pairs = Vec::new();
    let mut expected_incidence = Vec::new();
    let mut expected_regular = 0usize;
    let mut expected_excluded = 0usize;
    let mut graded_leaves = 0usize;
    if merged.pairs.is_empty() {
        refusals.push("merged: no pair certificates".to_string());
    }
    for (index, pair) in merged.pairs.iter().enumerate() {
        let verdict = check_face_arrangement(&pair.certificate);
        if !verdict.accepted {
            refusals.push(format!(
                "merged: pair {index} refused: {}",
                verdict.summary_line()
            ));
        }
        if pair.certificate.incidence != Some(pair.incidence) {
            refusals.push(format!(
                "merged: pair {index} certificate names a different incidence row"
            ));
        }
        if pair.regular.len() < pair.certificate.certified_face_count {
            refusals.push(format!(
                "merged: pair {index} lifted {} of {} certified faces",
                pair.regular.len(),
                pair.certificate.certified_face_count
            ));
        }
        for clipped in &pair.regular {
            if let Some(failure) = check_clipped_regular(pair, clipped) {
                refusals.push(format!("merged: pair {index} {failure}"));
            }
        }
        for cell in &pair.graded {
            if let Some(failure) = check_graded_regular(pair, cell) {
                refusals.push(format!("merged: pair {index} {failure}"));
            }
        }
        expected_incidence.push(pair.incidence);
        expected_regular += pair.regular.len() + pair.graded.len();
        graded_leaves += pair.graded.len();
        expected_excluded += pair.certificate.holes.len() + pair.certificate.excised_arcs.len();
        pairs.push(verdict);
    }
    if merged.cover.face_incidence() != expected_incidence.as_slice() {
        refusals
            .push("merged: the global face-incidence rows are not the per-pair rows".to_string());
    }
    if merged.cover.regular().len() != expected_regular {
        refusals.push(format!(
            "merged: the global cover carries {} regular leaves, the pairs lifted {expected_regular}",
            merged.cover.regular().len()
        ));
    }
    if merged.cover.excluded().len() != expected_excluded {
        refusals.push(format!(
            "merged: the global cover carries {} excluded leaves, the pairs excised {expected_excluded}",
            merged.cover.excluded().len()
        ));
    }
    let expected_excluded_leaves = merged
        .pairs
        .iter()
        .flat_map(|pair| {
            pair.certificate
                .emit_graded_intersection_cover()
                .excluded()
                .to_vec()
        })
        .collect::<Vec<_>>();
    if merged.cover.excluded() != expected_excluded_leaves.as_slice() {
        refusals.push(
            "merged: the global excluded leaves do not preserve the per-pair causes".to_string(),
        );
    }
    let mut flat = merged.pairs.iter().flat_map(|pair| {
        pair.regular
            .iter()
            .map(|clipped| &clipped.cell)
            .chain(pair.graded.iter())
    });
    for (index, recorded) in merged.cover.regular().iter().enumerate() {
        match flat.next() {
            Some(expected) if expected == recorded => {}
            _ => refusals.push(format!(
                "merged: global regular leaf {index} is not the per-pair lifted cell"
            )),
        }
    }
    for first in 0..expected_incidence.len() {
        for second in (first + 1)..expected_incidence.len() {
            if expected_incidence.get(first) == expected_incidence.get(second) {
                refusals.push(format!(
                    "merged: face-incidence pair {first} is repeated at {second}"
                ));
            }
        }
    }
    for first in 0..merged.pairs.len() {
        for second in (first + 1)..merged.pairs.len() {
            let (Some(left), Some(right)) = (merged.pairs.get(first), merged.pairs.get(second))
            else {
                continue;
            };
            if left.incidence.left() != right.incidence.left() {
                continue;
            }
            for clipped_left in &left.regular {
                for clipped_right in &right.regular {
                    if trim_polygons_overlap(clipped_left, clipped_right) {
                        refusals.push(format!(
                            "merged: pairs {first} and {second} carry overlapping regular leaves on the same face"
                        ));
                    }
                }
            }
        }
    }
    let accepted = refusals.is_empty() && pairs.iter().all(|verdict| verdict.accepted);
    MergedArrangementVerdict {
        accepted,
        pairs,
        refusals,
        graded_leaves,
    }
}

/// Verifies one graded band leaf structurally (G-1, stage E): the leaf lies in
/// its owning face, its loops close, and its identities are aligned. The check
/// never upgrades the grade: a `Certified` cell in the graded list is a
/// fabrication and is rejected.
fn check_graded_regular(pair: &PairArrangement, cell: &RegularLeaf) -> Option<String> {
    let left = pair.incidence.left();
    if cell.leaf() != left.leaf() || cell.face() != left.face() {
        return Some("a graded leaf names the wrong owning face".to_string());
    }
    if matches!(cell.grade(), truck_epistemics::P2Grade::Certified) {
        return Some("a graded leaf claims a certified grade".to_string());
    }
    if !cell.measure().is_finite() || cell.measure() < 0.0 {
        return Some("a graded leaf carries a non-finite measure".to_string());
    }
    if cell.loops().is_empty() || cell.vertices().is_empty() {
        return Some("a graded leaf carries no cell geometry".to_string());
    }
    if cell.ids().len() != cell.vertices().len() {
        return Some("a graded leaf's identities do not align with its vertices".to_string());
    }
    let mut ids = cell.ids().to_vec();
    ids.sort_unstable();
    ids.dedup();
    if ids.len() != cell.ids().len() {
        return Some("a graded leaf repeats a vertex identity".to_string());
    }
    if !cell.boundary_is_incident() {
        return Some("a graded leaf's loops do not close by identity".to_string());
    }
    if cell
        .loops()
        .iter()
        .any(|loop_| loop_.len() < 3 || loop_.iter().any(|index| *index >= cell.vertices().len()))
    {
        return Some("a graded leaf's loop is not a closed cell cycle".to_string());
    }
    None
}

/// Recomputes one lifted regular leaf's trim-loop provenance against the
/// accepted DCEL. A fabricated loop (an endpoint or edge the DCEL does not
/// certify) is rejected; this is the stage-C positive control.
fn check_clipped_regular(pair: &PairArrangement, clipped: &ClippedRegularLeaf) -> Option<String> {
    let certificate = &pair.certificate;
    let left = pair.incidence.left();
    if clipped.cell.leaf() != left.leaf() || clipped.cell.face() != left.face() {
        return Some("a regular leaf names the wrong owning face".to_string());
    }
    let Some(face) = certificate.dcel.faces.get(clipped.dcel_face) else {
        return Some(format!(
            "a regular leaf names dangling DCEL face {}",
            clipped.dcel_face
        ));
    };
    if !face.bounded {
        return Some("a regular leaf came from the unbounded DCEL face".to_string());
    }
    let expected_loops = 1 + face.holes.len();
    if clipped.cell.loops().len() != expected_loops {
        return Some(format!(
            "a lifted regular leaf must carry {} trim loop(s), found {}",
            expected_loops,
            clipped.cell.loops().len()
        ));
    }
    let expected_cycles: Vec<&Vec<usize>> = std::iter::once(&face.cycle)
        .chain(face.holes.iter())
        .collect();
    let total_vertices: usize = expected_cycles.iter().map(|cycle| cycle.len()).sum();
    if clipped.trim.len() != total_vertices || clipped.cell.vertices().len() != total_vertices {
        return Some("the trim loop length disagrees with the DCEL face cycles".to_string());
    }
    let mut offset = 0usize;
    for (loop_, dcel_cycle) in clipped.cell.loops().iter().zip(expected_cycles.iter()) {
        if loop_.len() != dcel_cycle.len() {
            return Some("a trim loop length disagrees with its DCEL face cycle".to_string());
        }
        for position in 0..loop_.len() {
            let slot = offset + position;
            if loop_.get(position) != Some(&slot) {
                return Some("the trim loop does not index its vertices in order".to_string());
            }
            let Some(entry) = clipped.trim.get(slot) else {
                return Some("the trim provenance is shorter than the loop".to_string());
            };
            let Some(edge) = certificate.dcel.edges.get(entry.dcel_edge) else {
                return Some(format!(
                    "trim segment {slot} names dangling DCEL edge {}",
                    entry.dcel_edge
                ));
            };
            let matches = (edge.from == entry.from && edge.to == entry.to)
                || (edge.from == entry.to && edge.to == entry.from);
            if !matches {
                return Some(format!(
                    "trim segment {slot} does not trace its named DCEL edge"
                ));
            }
            let Some(from_uv) = certificate.dcel.vertices.get(entry.from) else {
                return Some(format!("trim segment {slot} names a dangling tail"));
            };
            let Some(to_uv) = certificate.dcel.vertices.get(entry.to) else {
                return Some(format!("trim segment {slot} names a dangling head"));
            };
            if !points_close(*from_uv, entry.from_uv) || !points_close(*to_uv, entry.to_uv) {
                return Some(format!(
                    "trim segment {slot} carries a fabricated face parameter"
                ));
            }
            if dcel_cycle.get(position) != Some(&entry.from) {
                return Some(format!(
                    "trim segment {slot} does not start at the DCEL cycle vertex"
                ));
            }
            let next = dcel_cycle.get((position + 1) % dcel_cycle.len());
            if next != Some(&entry.to) {
                return Some(format!(
                    "trim segment {slot} does not end at the next DCEL cycle vertex"
                ));
            }
        }
        offset += loop_.len();
    }
    None
}

/// The face-parameter polygon of one lifted regular leaf's trim loop.
fn trim_polygon(clipped: &ClippedRegularLeaf) -> Vec<Point2> {
    clipped.trim.iter().map(|entry| entry.from_uv).collect()
}

/// Whether two lifted trim polygons overlap in positive area (boundary contact
/// is not overlap). Used only across different pairs on the same owning face.
fn trim_polygons_overlap(left: &ClippedRegularLeaf, right: &ClippedRegularLeaf) -> bool {
    let left_polygon = trim_polygon(left);
    let right_polygon = trim_polygon(right);
    if left_polygon.len() < 3 || right_polygon.len() < 3 {
        return false;
    }
    let lo = |polygon: &[Point2]| {
        (
            polygon
                .iter()
                .fold(f64::INFINITY, |value, point| value.min(point[0])),
            polygon
                .iter()
                .fold(f64::INFINITY, |value, point| value.min(point[1])),
        )
    };
    let hi = |polygon: &[Point2]| {
        (
            polygon
                .iter()
                .fold(f64::NEG_INFINITY, |value, point| value.max(point[0])),
            polygon
                .iter()
                .fold(f64::NEG_INFINITY, |value, point| value.max(point[1])),
        )
    };
    let (left_lo, left_hi) = (lo(&left_polygon), hi(&left_polygon));
    let (right_lo, right_hi) = (lo(&right_polygon), hi(&right_polygon));
    if left_hi.0 <= right_lo.0
        || right_hi.0 <= left_lo.0
        || left_hi.1 <= right_lo.1
        || right_hi.1 <= left_lo.1
    {
        return false;
    }
    let centroid = |polygon: &[Point2]| {
        let count = polygon.len() as f64;
        let mut center = [0.0, 0.0];
        for point in polygon {
            center[0] += point[0];
            center[1] += point[1];
        }
        [center[0] / count, center[1] / count]
    };
    left_polygon
        .iter()
        .any(|point| point_in_polygon_strict(*point, &right_polygon))
        || right_polygon
            .iter()
            .any(|point| point_in_polygon_strict(*point, &left_polygon))
        || point_in_polygon_strict(centroid(&left_polygon), &right_polygon)
        || point_in_polygon_strict(centroid(&right_polygon), &left_polygon)
}

/// Strict point-in-polygon (boundary points count as outside), for the
/// cross-pair positive-area overlap test.
fn point_in_polygon_strict(point: Point2, polygon: &[Point2]) -> bool {
    let count = polygon.len();
    let mut inside = false;
    for index in 0..count {
        let current = polygon[index];
        let next = polygon[(index + 1) % count];
        if point_on_segment(point, current, next) {
            return false;
        }
        if (current[1] > point[1]) != (next[1] > point[1]) {
            let intersection = current[0]
                + (point[1] - current[1]) * (next[0] - current[0]) / (next[1] - current[1]);
            if point[0] < intersection {
                inside = !inside;
            }
        }
    }
    inside
}

fn check_arrangement_partition(certificate: &FaceArrangementCertificate) -> Vec<String> {
    let mut failures = Vec::new();
    let domain = certificate.domain;
    if !domain_ordered(domain) {
        failures.push("stage 1: the face domain is not a finite ordered square".to_string());
        return failures;
    }
    let mut graph_refs = vec![0usize; certificate.preimages.len()];
    let mut typed_refs = vec![0usize; certificate.preimages.len()];
    for (index, preimage) in certificate.preimages.iter().enumerate() {
        if !box4_ordered(preimage.cell) {
            failures.push(format!(
                "stage 1: preimage {index} is not an ordered 4D cell"
            ));
            continue;
        }
        if !box2_ordered(preimage.projected) {
            failures.push(format!(
                "stage 1: preimage {index} is not an ordered 2D projection"
            ));
            continue;
        }
        let expected = projected_2d(preimage.cell, domain);
        if !box2_close(preimage.projected, expected) {
            failures.push(format!(
                "stage 1: preimage {index} projection disagrees with its 4D cell"
            ));
        }
        if !box2_inside(preimage.projected, domain) {
            failures.push(format!(
                "stage 1: preimage {index} projects outside the face domain"
            ));
        }
    }
    for arc in &certificate.arcs {
        if arc.preimages.is_empty() {
            failures.push(format!("stage 1: arc {} carries no 4D preimage", arc.index));
            continue;
        }
        let mut seen = Vec::new();
        for &preimage in &arc.preimages {
            let Some(row) = certificate.preimages.get(preimage) else {
                failures.push(format!(
                    "stage 1: arc {} names dangling preimage {preimage}",
                    arc.index
                ));
                continue;
            };
            if row.kind != LeafKind::Graph {
                failures.push(format!(
                    "stage 1: arc {} names a {} preimage",
                    arc.index,
                    row.kind.label()
                ));
            }
            if seen.contains(&preimage) {
                failures.push(format!(
                    "stage 1: arc {} repeats preimage {preimage}",
                    arc.index
                ));
            }
            seen.push(preimage);
            if let Some(slot) = graph_refs.get_mut(preimage) {
                *slot += 1;
            }
        }
    }
    for (index, preimage) in certificate.preimages.iter().enumerate() {
        if preimage.kind == LeafKind::Graph && graph_refs.get(index).copied().unwrap_or(0) != 1 {
            failures.push(format!(
                "stage 1: Graph preimage {index} is not owned by exactly one arc"
            ));
        }
    }
    for (index, hole) in certificate.holes.iter().enumerate() {
        let Some(row) = certificate.preimages.get(hole.preimage) else {
            failures.push(format!(
                "stage 1: hole {index} names dangling preimage {}",
                hole.preimage
            ));
            continue;
        };
        if row.kind != LeafKind::TypedU {
            failures.push(format!(
                "stage 1: hole {index} names a {} preimage",
                row.kind.label()
            ));
        }
        if let Some(slot) = typed_refs.get_mut(hole.preimage) {
            *slot += 1;
        }
        if !box2_ordered(hole.projected) || !box2_inside(hole.projected, domain) {
            failures.push(format!(
                "stage 1: hole {index} is not a closed rectangle inside the domain"
            ));
        }
    }
    for (index, preimage) in certificate.preimages.iter().enumerate() {
        if preimage.kind == LeafKind::TypedU && typed_refs.get(index).copied().unwrap_or(0) != 1 {
            failures.push(format!(
                "stage 1: TypedU preimage {index} is not carried by exactly one hole"
            ));
        }
    }
    for crossing in &certificate.crossings {
        if crossing.arcs[0] == crossing.arcs[1] {
            failures.push("stage 1: a crossing names one arc twice".to_string());
        }
        match &crossing.verdict {
            CrossingVerdict::GenuineIncidence { preimage } => {
                match certificate.preimages.get(*preimage) {
                    Some(row) if row.kind == LeafKind::Graph => {
                        if !point_in_box(crossing.point, row.projected) {
                            failures.push(format!(
                                "stage 1: genuine incidence preimage {preimage} does not project over the junction"
                            ));
                        }
                    }
                    _ => failures.push(format!(
                        "stage 1: genuine incidence names non-Graph preimage {preimage}"
                    )),
                }
            }
            CrossingVerdict::DoublePoint { preimages } => {
                let (first, second) = (preimages[0], preimages[1]);
                if first == second {
                    failures.push("stage 1: a DoublePoint names one preimage twice".to_string());
                    continue;
                }
                let Some(left) = certificate.preimages.get(first) else {
                    failures.push(format!(
                        "stage 1: a DoublePoint names dangling preimage {first}"
                    ));
                    continue;
                };
                let Some(right) = certificate.preimages.get(second) else {
                    failures.push(format!(
                        "stage 1: a DoublePoint names dangling preimage {second}"
                    ));
                    continue;
                };
                if left.kind != LeafKind::Graph || right.kind != LeafKind::Graph {
                    failures.push(
                        "stage 1: a DoublePoint preimage is not an exact Graph cell".to_string(),
                    );
                }
                if !point_in_box(crossing.point, left.projected)
                    || !point_in_box(crossing.point, right.projected)
                {
                    failures.push(
                        "stage 1: a DoublePoint preimage does not project over the junction"
                            .to_string(),
                    );
                }
                if !separated_4d(left.cell, right.cell) {
                    failures.push(
                        "stage 1: a DoublePoint's two preimages are not separated in 4D"
                            .to_string(),
                    );
                }
            }
            CrossingVerdict::Unresolved { detail } => {
                if detail.is_empty() {
                    failures.push("stage 1: an unresolved crossing carries no reason".to_string());
                }
            }
        }
    }
    for (index, face) in certificate.dcel.faces.iter().enumerate() {
        if !face.bounded {
            continue;
        }
        if face.preimages.is_empty() {
            failures.push(format!(
                "stage 1: bounded 2D face {index} names no 4D preimage"
            ));
            continue;
        }
        let mut typed_present = false;
        for &preimage in &face.preimages {
            let Some(row) = certificate.preimages.get(preimage) else {
                failures.push(format!(
                    "stage 1: bounded face {index} names dangling preimage {preimage}"
                ));
                continue;
            };
            if !point_in_box(face.seed, row.projected) {
                failures.push(format!(
                    "stage 1: bounded face {index} names a preimage that does not project over it"
                ));
            }
            if row.kind == LeafKind::TypedU {
                typed_present = true;
            }
        }
        let inside_hole = certificate
            .holes
            .iter()
            .any(|hole| point_in_box(face.seed, hole.projected));
        if inside_hole && !typed_present {
            failures.push(format!(
                "stage 1: bounded face {index} lies in a hole but names no TypedU preimage"
            ));
        }
    }
    failures
}

fn check_arrangement_disjointness(certificate: &FaceArrangementCertificate) -> Vec<String> {
    let mut failures = Vec::new();
    for first in 0..certificate.arcs.len() {
        let Some(left) = certificate.arcs.get(first) else {
            continue;
        };
        for second in first..certificate.arcs.len() {
            let Some(right) = certificate.arcs.get(second) else {
                continue;
            };
            for (left_index, left_segment) in left.segments.iter().enumerate() {
                for (right_index, right_segment) in right.segments.iter().enumerate() {
                    if first == second && same_arc_adjacent(left, left_index, right_index) {
                        continue;
                    }
                    if first == second && left_index >= right_index {
                        continue;
                    }
                    match segment_meeting(
                        left_segment.from,
                        left_segment.to,
                        right_segment.from,
                        right_segment.to,
                    ) {
                        SegmentMeeting::None => {}
                        SegmentMeeting::Overlap => {
                            failures.push(format!(
                                "stage 2: arcs {first} and {second} overlap off a certified junction"
                            ));
                        }
                        SegmentMeeting::Point(point) => {
                            let recorded = certificate.crossings.iter().any(|crossing| {
                                ((crossing.arcs == [first, second])
                                    || (crossing.arcs == [second, first]))
                                    && points_close(crossing.point, point)
                            });
                            if !recorded {
                                failures.push(format!(
                                    "stage 2: arcs {first} and {second} meet at an uncertified point"
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    for crossing in &certificate.crossings {
        let (Some(first), Some(second)) = (
            certificate.arcs.get(crossing.arcs[0]),
            certificate.arcs.get(crossing.arcs[1]),
        ) else {
            failures.push("stage 2: a crossing names a dangling arc".to_string());
            continue;
        };
        let mut found = false;
        for left in &first.segments {
            for right in &second.segments {
                if point_on_segment(crossing.point, left.from, left.to)
                    && point_on_segment(crossing.point, right.from, right.to)
                {
                    found = true;
                }
            }
        }
        if !found {
            failures.push(format!(
                "stage 2: crossing at {:?} is not on both named arcs",
                crossing.point
            ));
        }
        let (branch_count, cyclic_order) = junction_rays(certificate, crossing.point);
        if crossing.branch_count != branch_count {
            failures.push(format!(
                "stage 2: crossing at {:?} records branch_count {} but recomputes {branch_count}",
                crossing.point, crossing.branch_count
            ));
        }
        if crossing.cyclic_order.len() != cyclic_order.len()
            || crossing
                .cyclic_order
                .iter()
                .zip(cyclic_order.iter())
                .any(|(left, right)| (left - right).abs() > POINT_TOL)
        {
            failures.push(format!(
                "stage 2: crossing at {:?} carries an uncertified cyclic order",
                crossing.point
            ));
        }
    }
    failures
}

fn check_arrangement_dcel(certificate: &FaceArrangementCertificate) -> Vec<String> {
    let mut failures = Vec::new();
    let dcel = &certificate.dcel;
    if dcel.faces.is_empty() || dcel.edges.is_empty() {
        failures.push("stage 3: the DCEL was not built".to_string());
        return failures;
    }
    let mut valence = vec![0usize; dcel.vertices.len()];
    for (index, edge) in dcel.edges.iter().enumerate() {
        if edge.from >= dcel.vertices.len() || edge.to >= dcel.vertices.len() {
            failures.push(format!("stage 3: edge {index} names a dangling vertex"));
            continue;
        }
        if edge.from == edge.to {
            failures.push(format!("stage 3: edge {index} is a self-loop"));
        }
        if let Some(slot) = valence.get_mut(edge.from) {
            *slot += 1;
        }
        if let Some(slot) = valence.get_mut(edge.to) {
            *slot += 1;
        }
    }
    for (index, count) in valence.iter().enumerate() {
        if *count < 2 {
            failures.push(format!(
                "stage 3: vertex {index} has valence {count} (< 2, C4)"
            ));
        }
    }
    match recompute_cycles(certificate) {
        Err(detail) => failures.push(detail),
        Ok((cycle_of_dart, cycles)) => {
            if cycles.len() != dcel.faces.len() {
                failures.push(format!(
                    "stage 3: the DCEL records {} faces but recomputes {}",
                    dcel.faces.len(),
                    cycles.len()
                ));
            }
            let mut expected: Vec<Vec<usize>> =
                cycles.iter().map(|cycle| canonical_cycle(cycle)).collect();
            let mut recorded: Vec<Vec<usize>> = dcel
                .faces
                .iter()
                .map(|face| canonical_cycle(&face.cycle))
                .collect();
            expected.sort();
            recorded.sort();
            if expected != recorded {
                failures.push("stage 3: a face boundary does not close (C5)".to_string());
            }
            let points = &dcel.vertices;
            for (index, edge) in dcel.edges.iter().enumerate() {
                let left = cycle_of_dart.get(index * 2).copied().unwrap_or(usize::MAX);
                let right = cycle_of_dart
                    .get(index * 2 + 1)
                    .copied()
                    .unwrap_or(usize::MAX);
                if edge.left_face != left || edge.right_face != right {
                    failures.push(format!(
                        "stage 3: edge {index} has an inconsistent half-edge pairing"
                    ));
                }
            }
            for (index, face) in dcel.faces.iter().enumerate() {
                if face.cycle.len() < 1 {
                    failures.push(format!("stage 3: face {index} has an empty boundary"));
                    continue;
                }
                for pair in face.cycle.windows(2) {
                    if !dcel
                        .edges
                        .iter()
                        .any(|edge| edge_between(edge, pair[0], pair[1]))
                    {
                        failures.push(format!(
                            "stage 3: face {index} boundary is not an edge sequence"
                        ));
                        break;
                    }
                }
                let (Some(first), Some(last)) = (face.cycle.first(), face.cycle.last()) else {
                    continue;
                };
                if !dcel
                    .edges
                    .iter()
                    .any(|edge| edge_between(edge, *last, *first))
                {
                    failures.push(format!("stage 3: face {index} boundary does not close"));
                }
                let polygon: Vec<Point2> = face
                    .cycle
                    .iter()
                    .filter_map(|&vertex| points.get(vertex).copied())
                    .collect();
                let bounded = polygon_area(&polygon) > 0.0;
                if face.bounded != bounded {
                    failures.push(format!(
                        "stage 3: face {index} bounded flag disagrees with its orientation"
                    ));
                }
            }
        }
    }
    failures
}

fn check_arrangement_signs(certificate: &FaceArrangementCertificate) -> Vec<String> {
    let mut failures = Vec::new();
    if certificate.sign_conflicts != 0 {
        failures.push(format!(
            "stage 4: {} dual-graph sign conflict(s)",
            certificate.sign_conflicts
        ));
    }
    for (index, arc) in certificate.arcs.iter().enumerate() {
        let all_immersion = arc
            .segments
            .iter()
            .all(|segment| is_immersion(&segment.injectivity));
        let has_fold = arc
            .segments
            .iter()
            .any(|segment| is_fold(&segment.injectivity));
        if all_immersion && !arc.flip {
            failures.push(format!(
                "stage 4: arc {index} suppresses the flip of a transversal arc"
            ));
        }
        if !all_immersion && !has_fold && arc.flip {
            failures.push(format!(
                "stage 4: arc {index} claims a flip without a transversal certificate"
            ));
        }
        if let Some((axis, valence, antipodal, parity)) = arc.fold {
            if axis > 1 || valence < 2 || !antipodal || !parity {
                failures.push(format!(
                    "stage 4: arc {index} carries a malformed fold certificate"
                ));
            }
        }
    }
    let signatures: Vec<u8> = certificate
        .dcel
        .faces
        .iter()
        .map(|face| face.signature)
        .collect();
    for (index, edge) in certificate.dcel.edges.iter().enumerate() {
        let (Some(left), Some(right)) = (
            signatures.get(edge.left_face),
            signatures.get(edge.right_face),
        ) else {
            failures.push(format!(
                "stage 4: edge {index} names a dangling face signature"
            ));
            continue;
        };
        if edge.arc.is_none() {
            continue;
        }
        if edge.left_face == edge.right_face {
            if let Some(arc) = edge.arc.and_then(|arc| certificate.arcs.get(arc)) {
                if arc.flip {
                    failures.push(format!(
                        "stage 4: transversal arc edge {index} does not separate two faces"
                    ));
                }
            }
            continue;
        }
        let left_bounded = certificate
            .dcel
            .faces
            .get(edge.left_face)
            .is_some_and(|face| face.bounded);
        let right_bounded = certificate
            .dcel
            .faces
            .get(edge.right_face)
            .is_some_and(|face| face.bounded);
        if !left_bounded || !right_bounded {
            continue;
        }
        let expected = if let Some(arc) = edge.arc.and_then(|arc| certificate.arcs.get(arc)) {
            u8::from(arc.flip)
        } else {
            0
        };
        if (left ^ right) != expected {
            failures.push(format!(
                "stage 4: edge {index} signature flip {} does not match its certificate {expected}",
                left ^ right
            ));
        }
    }
    failures
}

fn check_arrangement_unresolved(certificate: &FaceArrangementCertificate) -> Vec<String> {
    let mut failures = Vec::new();
    let typed_total = certificate
        .preimages
        .iter()
        .filter(|preimage| preimage.kind == LeafKind::TypedU)
        .count();
    if certificate.holes.len() != typed_total {
        failures.push(format!(
            "stage 5: {} TypedU leaves but {} excised holes (a hole was dropped)",
            typed_total,
            certificate.holes.len()
        ));
    }
    let hole_boxes: Vec<[[f64; 2]; 2]> = certificate
        .holes
        .iter()
        .map(|hole| hole.projected)
        .collect();
    let recomputed_covered = cover_gap_2d(certificate.domain, &hole_boxes).is_none();
    if recomputed_covered != certificate.domain_covered_by_holes {
        failures.push("stage 5: the recorded hole coverage does not recompute".to_string());
    }
    let recomputed_area = union_area_2d(certificate.domain, &hole_boxes);
    if (recomputed_area - certificate.hole_area).abs() > 1.0e-9 {
        failures.push("stage 5: the recorded hole area does not recompute".to_string());
    }
    let mut certified_faces = 0usize;
    let mut hole_faces = 0usize;
    for face in certificate.dcel.faces.iter().filter(|face| face.bounded) {
        if certificate
            .holes
            .iter()
            .any(|hole| point_in_box(face.seed, hole.projected))
        {
            hole_faces += 1;
        } else {
            certified_faces += 1;
        }
    }
    if certified_faces != certificate.certified_face_count
        || hole_faces != certificate.hole_face_count
    {
        failures.push("stage 5: the certified/hole face accounting does not recompute".to_string());
    }
    let total_faces = certificate
        .dcel
        .faces
        .iter()
        .filter(|face| face.bounded)
        .count();
    if total_faces != certified_faces + hole_faces {
        failures.push("stage 5: the bounded face accounting does not sum".to_string());
    }
    let mut excised = vec![false; certificate.arcs.len()];
    for entry in &certificate.excised_arcs {
        let Some(arc) = certificate.arcs.get(entry.arc) else {
            failures.push(format!(
                "stage 5: an excised arc names dangling arc {}",
                entry.arc
            ));
            continue;
        };
        if let Some(slot) = excised.get_mut(entry.arc) {
            *slot = true;
        }
        let center = [
            0.5 * arc.footprint[0][0] + 0.5 * arc.footprint[1][0],
            0.5 * arc.footprint[0][1] + 0.5 * arc.footprint[1][1],
        ];
        let cause = certificate
            .holes
            .iter()
            .find(|hole| point_in_box(center, hole.projected))
            .map(|hole| hole.cause);
        if cause != Some(entry.cause) {
            failures.push(format!(
                "stage 5: excised arc {} cause does not match its covering hole",
                entry.arc
            ));
        }
    }
    for (index, arc) in certificate.arcs.iter().enumerate() {
        let center = [
            0.5 * arc.footprint[0][0] + 0.5 * arc.footprint[1][0],
            0.5 * arc.footprint[0][1] + 0.5 * arc.footprint[1][1],
        ];
        let inside = certificate
            .holes
            .iter()
            .any(|hole| point_in_box(center, hole.projected));
        if inside != excised.get(index).copied().unwrap_or(false) {
            failures.push(format!(
                "stage 5: arc {index} is not carried with the right excised status"
            ));
        }
    }
    if typed_total == 0 {
        if !certificate.holes.is_empty() {
            failures.push("stage 5: holes exist without a TypedU preimage".to_string());
        }
        if certificate.domain_covered_by_holes {
            failures.push("stage 5: a hole-free arrangement cannot cover the domain".to_string());
        }
    } else if certificate.holes.is_empty() || !(certificate.hole_area > 0.0) {
        failures.push("stage 5: the excised region is vacuous".to_string());
    }
    if certificate.hole_area > 1.0 + 1.0e-9 {
        failures.push("stage 5: the excised area exceeds the domain".to_string());
    }
    if certificate.domain_covered_by_holes {
        if certificate.certified_face_count != 0 {
            failures
                .push("stage 5: a fully excised domain still claims certified faces".to_string());
        }
        if (certificate.hole_area - 1.0).abs() > 1.0e-9 {
            failures.push(
                "stage 5: a fully excised domain does not account for the whole area".to_string(),
            );
        }
    }
    for face in certificate.dcel.faces.iter().filter(|face| face.bounded) {
        let expected = match certificate
            .holes
            .iter()
            .find(|hole| point_in_box(face.seed, hole.projected))
        {
            Some(hole) => PointClassification::Unresolved { cause: hole.cause },
            None => PointClassification::Certified {
                signature: face.signature,
            },
        };
        if certificate.classify_point(face.seed) != expected {
            failures.push(format!(
                "stage 5: the face seed {:?} is classified against its carried region",
                face.seed
            ));
        }
    }
    for (index, hole) in certificate.holes.iter().enumerate() {
        let center = [
            0.5 * (hole.projected[0][0] + hole.projected[1][0]),
            0.5 * (hole.projected[0][1] + hole.projected[1][1]),
        ];
        if let Some(candidate) = certificate
            .holes
            .iter()
            .find(|candidate| point_in_box(center, candidate.projected))
        {
            let expected = PointClassification::Unresolved {
                cause: candidate.cause,
            };
            if certificate.classify_point(center) != expected {
                failures.push(format!(
                    "stage 5: the hole {index} center is not explicitly unresolved"
                ));
            }
        }
    }
    failures
}

fn is_immersion(certificate: &InjectivityCertificate) -> bool {
    match certificate {
        InjectivityCertificate::Immersion { minor } => *minor > 0.0,
        InjectivityCertificate::Fold { .. } => false,
        InjectivityCertificate::Unresolved { .. } => false,
    }
}

fn is_fold(certificate: &InjectivityCertificate) -> bool {
    match certificate {
        InjectivityCertificate::Immersion { .. } => false,
        InjectivityCertificate::Fold { .. } => true,
        InjectivityCertificate::Unresolved { .. } => false,
    }
}

fn domain_ordered(domain: [Point2; 2]) -> bool {
    domain[0][0].is_finite()
        && domain[0][1].is_finite()
        && domain[1][0].is_finite()
        && domain[1][1].is_finite()
        && domain[0][0] < domain[1][0]
        && domain[0][1] < domain[1][1]
}

fn box4_ordered(box_: [[f64; 2]; 4]) -> bool {
    box_.iter().all(|interval| {
        interval[0].is_finite() && interval[1].is_finite() && interval[0] <= interval[1]
    })
}

fn box2_ordered(box_: [[f64; 2]; 2]) -> bool {
    box_.iter().all(|interval| {
        interval[0].is_finite() && interval[1].is_finite() && interval[0] <= interval[1]
    })
}

fn box2_inside(box_: [[f64; 2]; 2], domain: [Point2; 2]) -> bool {
    box_[0][0] >= domain[0][0]
        && box_[0][1] <= domain[1][0]
        && box_[1][0] >= domain[0][1]
        && box_[1][1] <= domain[1][1]
}

fn box2_close(left: [[f64; 2]; 2], right: [[f64; 2]; 2]) -> bool {
    (left[0][0] - right[0][0]).abs() <= POINT_TOL
        && (left[0][1] - right[0][1]).abs() <= POINT_TOL
        && (left[1][0] - right[1][0]).abs() <= POINT_TOL
        && (left[1][1] - right[1][1]).abs() <= POINT_TOL
}

fn projected_2d(cell: [[f64; 2]; 4], domain: [Point2; 2]) -> [[f64; 2]; 2] {
    [
        [
            cell[0][0].max(domain[0][0]).min(domain[1][0]),
            cell[0][1].max(domain[0][0]).min(domain[1][0]),
        ],
        [
            cell[1][0].max(domain[0][1]).min(domain[1][1]),
            cell[1][1].max(domain[0][1]).min(domain[1][1]),
        ],
    ]
}

fn separated_4d(left: [[f64; 2]; 4], right: [[f64; 2]; 4]) -> bool {
    (0..4).any(|axis| left[axis][1] < right[axis][0] || right[axis][1] < left[axis][0])
}

fn point_in_box(point: Point2, box_: [[f64; 2]; 2]) -> bool {
    box_[0][0] <= point[0]
        && point[0] <= box_[0][1]
        && box_[1][0] <= point[1]
        && point[1] <= box_[1][1]
}

fn points_close(left: Point2, right: Point2) -> bool {
    (left[0] - right[0]).abs() <= POINT_TOL && (left[1] - right[1]).abs() <= POINT_TOL
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum SegmentMeeting {
    None,
    Point(Point2),
    Overlap,
}

fn segment_meeting(a: Point2, b: Point2, c: Point2, d: Point2) -> SegmentMeeting {
    let da = [b[0] - a[0], b[1] - a[1]];
    let db = [d[0] - c[0], d[1] - c[1]];
    let denominator = da[0] * db[1] - da[1] * db[0];
    let offset = [c[0] - a[0], c[1] - a[1]];
    if denominator == 0.0 {
        if offset[0] * da[1] - offset[1] * da[0] == 0.0 {
            let length_squared = da[0] * da[0] + da[1] * da[1];
            if length_squared == 0.0 {
                return SegmentMeeting::None;
            }
            let t0 = (offset[0] * da[0] + offset[1] * da[1]) / length_squared;
            let t1 = ((d[0] - a[0]) * da[0] + (d[1] - a[1]) * da[1]) / length_squared;
            let (low, high) = (t0.min(t1), t0.max(t1));
            if high < 0.0 || low > 1.0 {
                return SegmentMeeting::None;
            }
            return SegmentMeeting::Overlap;
        }
        return SegmentMeeting::None;
    }
    let t = (offset[0] * db[1] - offset[1] * db[0]) / denominator;
    let s = (offset[0] * da[1] - offset[1] * da[0]) / denominator;
    if !(0.0..=1.0).contains(&t) || !(0.0..=1.0).contains(&s) {
        return SegmentMeeting::None;
    }
    SegmentMeeting::Point([a[0] + t * da[0], a[1] + t * da[1]])
}

fn point_on_segment(point: Point2, a: Point2, b: Point2) -> bool {
    let direction = [b[0] - a[0], b[1] - a[1]];
    let length_squared = direction[0] * direction[0] + direction[1] * direction[1];
    if length_squared == 0.0 {
        return points_close(point, a);
    }
    let parameter =
        ((point[0] - a[0]) * direction[0] + (point[1] - a[1]) * direction[1]) / length_squared;
    if !(-POINT_TOL..=1.0 + POINT_TOL).contains(&parameter) {
        return false;
    }
    let nearest = [
        a[0] + parameter * direction[0],
        a[1] + parameter * direction[1],
    ];
    points_close(nearest, point)
}

fn same_arc_adjacent(
    arc: &crate::face_arrangement::ArcCertificate,
    first: usize,
    second: usize,
) -> bool {
    let closed = arc.vertices.first() == arc.vertices.last();
    if closed {
        let count = arc.segments.len();
        (first + 1) % count == second || (second + 1) % count == first
    } else {
        first.abs_diff(second) <= 1
    }
}

fn junction_rays(certificate: &FaceArrangementCertificate, point: Point2) -> (usize, Vec<f64>) {
    let mut angles: Vec<f64> = Vec::new();
    for arc in &certificate.arcs {
        for segment in &arc.segments {
            if !point_on_segment(point, segment.from, segment.to) {
                continue;
            }
            for endpoint in [segment.from, segment.to] {
                let dx = endpoint[0] - point[0];
                let dy = endpoint[1] - point[1];
                if dx.abs() <= POINT_TOL && dy.abs() <= POINT_TOL {
                    continue;
                }
                let angle = dy.atan2(dx);
                if !angles
                    .iter()
                    .any(|existing| (existing - angle).abs() <= POINT_TOL)
                {
                    angles.push(angle);
                }
            }
        }
    }
    angles.sort_by(|left, right| left.total_cmp(right));
    (angles.len(), angles)
}

#[derive(Clone, Copy, Debug)]
struct CheckDart {
    from: usize,
    to: usize,
    twin: usize,
    next: usize,
}

fn recompute_cycles(
    certificate: &FaceArrangementCertificate,
) -> Result<(Vec<usize>, Vec<Vec<usize>>), String> {
    let dcel = &certificate.dcel;
    let mut darts: Vec<CheckDart> = Vec::with_capacity(dcel.edges.len() * 2);
    for edge in &dcel.edges {
        let index = darts.len();
        darts.push(CheckDart {
            from: edge.from,
            to: edge.to,
            twin: index + 1,
            next: usize::MAX,
        });
        darts.push(CheckDart {
            from: edge.to,
            to: edge.from,
            twin: index,
            next: usize::MAX,
        });
    }
    let mut outgoing: Vec<Vec<usize>> = vec![Vec::new(); dcel.vertices.len()];
    for (index, dart) in darts.iter().enumerate() {
        if let Some(list) = outgoing.get_mut(dart.from) {
            list.push(index);
        }
    }
    for list in &mut outgoing {
        list.sort_by(|left, right| {
            let angle_left = check_dart_angle(darts.get(*left), &dcel.vertices);
            let angle_right = check_dart_angle(darts.get(*right), &dcel.vertices);
            angle_left
                .partial_cmp(&angle_right)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(left.cmp(right))
        });
    }
    for index in 0..darts.len() {
        let Some(dart) = darts.get(index).copied() else {
            continue;
        };
        let Some(list) = outgoing.get(dart.to) else {
            return Err("stage 3: a dart head has no outgoing list".to_string());
        };
        let position = list
            .iter()
            .position(|&candidate| candidate == dart.twin)
            .unwrap_or(0);
        let previous = if position == 0 {
            list.len().saturating_sub(1)
        } else {
            position - 1
        };
        let next = list.get(previous).copied();
        if let (Some(slot), Some(next)) = (darts.get_mut(index), next) {
            slot.next = next;
        }
    }
    let mut visited = vec![false; darts.len()];
    let mut cycle_of_dart = vec![0usize; darts.len()];
    let mut cycles: Vec<Vec<usize>> = Vec::new();
    for start in 0..darts.len() {
        if visited.get(start).copied().unwrap_or(true) {
            continue;
        }
        let mut cycle = Vec::new();
        let mut current = start;
        let face = cycles.len();
        let mut guard = 0usize;
        loop {
            if current >= darts.len() {
                return Err("stage 3: a dart cycle leaves the half-edge set".to_string());
            }
            if let Some(slot) = visited.get_mut(current) {
                *slot = true;
            }
            if let Some(slot) = cycle_of_dart.get_mut(current) {
                *slot = face;
            }
            if let Some(dart) = darts.get(current) {
                cycle.push(dart.from);
                current = dart.next;
            }
            guard += 1;
            if current == start {
                break;
            }
            if current == usize::MAX || guard > darts.len() {
                return Err("stage 3: a face boundary does not close".to_string());
            }
        }
        cycles.push(cycle);
    }
    if visited.iter().any(|value| !value) {
        return Err("stage 3: a half-edge is not on any face cycle".to_string());
    }
    Ok((cycle_of_dart, cycles))
}

fn check_dart_angle(dart: Option<&CheckDart>, vertices: &[Point2]) -> f64 {
    let Some(dart) = dart else {
        return 0.0;
    };
    let from = vertices.get(dart.from).copied().unwrap_or([0.0, 0.0]);
    let to = vertices.get(dart.to).copied().unwrap_or([0.0, 0.0]);
    (to[1] - from[1]).atan2(to[0] - from[0])
}

fn canonical_cycle(cycle: &[usize]) -> Vec<usize> {
    if cycle.is_empty() {
        return Vec::new();
    }
    let mut best: Option<Vec<usize>> = None;
    for rotation in 0..cycle.len() {
        let mut candidate = Vec::with_capacity(cycle.len());
        for offset in 0..cycle.len() {
            if let Some(&value) = cycle.get((rotation + offset) % cycle.len()) {
                candidate.push(value);
            }
        }
        if best.as_ref().is_none_or(|current| candidate < *current) {
            best = Some(candidate);
        }
    }
    best.unwrap_or_default()
}

fn edge_between(edge: &crate::face_arrangement::DcelEdge, first: usize, second: usize) -> bool {
    (edge.from == first && edge.to == second) || (edge.from == second && edge.to == first)
}

fn polygon_area(points: &[Point2]) -> f64 {
    let mut area = 0.0;
    for index in 0..points.len() {
        let current = points[index];
        let next = points[(index + 1) % points.len()];
        area += current[0] * next[1] - next[0] * current[1];
    }
    0.5 * area
}

fn cover_gap_2d(domain: [Point2; 2], boxes: &[[[f64; 2]; 2]]) -> Option<Point2> {
    let mut xs = vec![domain[0][0], domain[1][0]];
    let mut ys = vec![domain[0][1], domain[1][1]];
    for box_ in boxes {
        let lo_x = box_[0][0].max(domain[0][0]);
        let hi_x = box_[0][1].min(domain[1][0]);
        let lo_y = box_[1][0].max(domain[0][1]);
        let hi_y = box_[1][1].min(domain[1][1]);
        if lo_x < hi_x {
            xs.push(lo_x);
            xs.push(hi_x);
        }
        if lo_y < hi_y {
            ys.push(lo_y);
            ys.push(hi_y);
        }
    }
    xs.sort_by(|left, right| left.total_cmp(right));
    xs.dedup_by(|left, right| (*left - *right).abs() <= POINT_TOL);
    ys.sort_by(|left, right| left.total_cmp(right));
    ys.dedup_by(|left, right| (*left - *right).abs() <= POINT_TOL);
    for x in xs.windows(2) {
        for y in ys.windows(2) {
            let midpoint = [0.5 * (x[0] + x[1]), 0.5 * (y[0] + y[1])];
            if !boxes.iter().any(|box_| point_in_box(midpoint, *box_)) {
                return Some(midpoint);
            }
        }
    }
    None
}

fn union_area_2d(domain: [Point2; 2], boxes: &[[[f64; 2]; 2]]) -> f64 {
    let mut xs = vec![domain[0][0], domain[1][0]];
    let mut ys = vec![domain[0][1], domain[1][1]];
    for box_ in boxes {
        let lo_x = box_[0][0].max(domain[0][0]);
        let hi_x = box_[0][1].min(domain[1][0]);
        let lo_y = box_[1][0].max(domain[0][1]);
        let hi_y = box_[1][1].min(domain[1][1]);
        if lo_x < hi_x {
            xs.push(lo_x);
            xs.push(hi_x);
        }
        if lo_y < hi_y {
            ys.push(lo_y);
            ys.push(hi_y);
        }
    }
    xs.sort_by(|left, right| left.total_cmp(right));
    xs.dedup_by(|left, right| (*left - *right).abs() <= POINT_TOL);
    ys.sort_by(|left, right| left.total_cmp(right));
    ys.dedup_by(|left, right| (*left - *right).abs() <= POINT_TOL);
    let mut area = 0.0;
    for x in xs.windows(2) {
        for y in ys.windows(2) {
            let midpoint = [0.5 * (x[0] + x[1]), 0.5 * (y[0] + y[1])];
            if boxes.iter().any(|box_| point_in_box(midpoint, *box_)) {
                area += (x[1] - x[0]) * (y[1] - y[0]);
            }
        }
    }
    area
}

type Iv = [f64; 2];

fn iv_add(a: Iv, b: Iv) -> Iv {
    [(a[0] + b[0]).next_down(), (a[1] + b[1]).next_up()]
}

fn iv_sub(a: Iv, b: Iv) -> Iv {
    [(a[0] - b[1]).next_down(), (a[1] - b[0]).next_up()]
}

fn iv_mul(a: Iv, b: Iv) -> Iv {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [lo.next_down(), hi.next_up()]
}

fn iv_sup(a: Iv) -> f64 {
    a[0].abs().max(a[1].abs())
}

fn iv_inside(inner: Iv, outer: Iv) -> bool {
    inner[0] > outer[0] && inner[1] < outer[1]
}

fn interval_ordered(interval: (f64, f64)) -> bool {
    interval.0.is_finite() && interval.1.is_finite() && interval.0 <= interval.1
}

fn interval_ordered_iv(interval: Iv) -> bool {
    interval[0].is_finite() && interval[1].is_finite() && interval[0] <= interval[1]
}

fn box_ordered(box_: [[f64; 2]; 4]) -> bool {
    box_.iter().copied().all(interval_ordered_iv)
}

fn units_box(box_: [[f64; 2]; 4]) -> bool {
    box_.iter()
        .all(|interval| interval_ordered_iv(*interval) && interval[0] >= 0.0 && interval[1] <= 1.0)
}

fn box_inside(inner: [[f64; 2]; 4], outer: [[f64; 2]; 4]) -> bool {
    (0..4).all(|axis| inner[axis][0] >= outer[axis][0] && inner[axis][1] <= outer[axis][1])
}

fn boxes_overlap(left: [[f64; 2]; 4], right: [[f64; 2]; 4]) -> bool {
    (0..4).all(|axis| left[axis][0] <= right[axis][1] && right[axis][0] <= left[axis][1])
}

fn approx_eq(left: f64, right: f64) -> bool {
    (left - right).abs() <= 1.0e-9 * (1.0 + left.abs().max(right.abs()))
}

fn strictly_one_signed(interval: (f64, f64)) -> bool {
    let (lo, hi) = interval;
    lo.is_finite() && hi.is_finite() && ((lo > 0.0 && hi > 0.0) || (lo < 0.0 && hi < 0.0))
}

fn det3(matrix: [[f64; 3]; 3]) -> f64 {
    matrix[0][0] * (matrix[1][1] * matrix[2][2] - matrix[1][2] * matrix[2][1])
        - matrix[0][1] * (matrix[1][0] * matrix[2][2] - matrix[1][2] * matrix[2][0])
        + matrix[0][2] * (matrix[1][0] * matrix[2][1] - matrix[1][1] * matrix[2][0])
}

fn det3_interval(matrix: [[Iv; 3]; 3]) -> Iv {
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

fn defect_from(inverse: [[f64; 3]; 3], jacobian: [[[f64; 2]; 3]; 3]) -> [[[f64; 2]; 3]; 3] {
    let mut defect = [[[0.0, 0.0]; 3]; 3];
    for row in 0..3 {
        for column in 0..3 {
            let mut sum = [0.0, 0.0];
            for k in 0..3 {
                sum = iv_add(
                    sum,
                    iv_mul([inverse[row][k], inverse[row][k]], jacobian[k][column]),
                );
            }
            let identity = if row == column { 1.0 } else { 0.0 };
            defect[row][column] = iv_sub([identity, identity], sum);
        }
    }
    defect
}

fn contraction_of(defect: [[[f64; 2]; 3]; 3]) -> f64 {
    let mut norm: f64 = 0.0;
    for row in 0..3 {
        let mut sum = 0.0;
        for column in 0..3 {
            sum += iv_sup(defect[row][column]);
        }
        norm = norm.max(sum);
    }
    norm
}

fn image_from(witness: &ParameterizedRootWitness, defect: [[[f64; 2]; 3]; 3]) -> [[f64; 2]; 3] {
    let mut image = [[0.0, 0.0]; 3];
    let inverse = witness.inverse();
    let residual = witness.residual();
    let center = witness.center();
    let variables = witness.variables();
    for row in 0..3 {
        let mut applied = [0.0, 0.0];
        for column in 0..3 {
            applied = iv_add(
                applied,
                iv_mul(
                    [inverse[row][column], inverse[row][column]],
                    residual[column],
                ),
            );
        }
        let mut correction = [0.0, 0.0];
        for column in 0..3 {
            let offset = iv_sub(variables[column], [center[column], center[column]]);
            correction = iv_add(correction, iv_mul(defect[row][column], offset));
        }
        let start = [center[row], center[row]];
        image[row] = iv_add(iv_sub(start, applied), correction);
    }
    image
}

fn witness_box(witness: &ParameterizedRootWitness) -> [[f64; 2]; 4] {
    let mut box_ = [[0.0, 0.0]; 4];
    let axis = witness.continuation_axis() as usize;
    let mut slot = 0;
    for index in 0..4usize {
        if index == axis {
            box_[index] = witness.continuation_interval();
        } else if let Some(variable) = witness.variables().get(slot) {
            box_[index] = *variable;
            slot += 1;
        }
    }
    box_
}

fn family_failure(family: CertFamily, source: &CertFailure, context: &str) -> CertFailure {
    CertFailure::new(
        family,
        source.pair_index(),
        source.link_index(),
        format!("{context}: {}", source.detail()),
    )
}

/// A nonvanishing-witness recompute: componentwise sign exclusion against a
/// certified positive denominator, with a strictly positive lower bound.
pub fn check_exclude(witness: &NonzeroWitness) -> Result<f64, CertFailure> {
    let reject = |detail: String| Err(CertFailure::new(CertFamily::Exclude, None, None, detail));
    if !box_ordered(witness.cell()) {
        return reject("the rational cell is not a finite ordered box".to_string());
    }
    if witness.denominator_lower() <= 0.0 || !witness.denominator_lower().is_finite() {
        return reject("the denominator lower bound is not strictly positive".to_string());
    }
    if witness.components().is_empty() {
        return reject("the nonvanishing witness has no component".to_string());
    }
    let mut margin = f64::INFINITY;
    for (index, &(lo, hi)) in witness.components().iter().enumerate() {
        if !interval_ordered((lo, hi)) {
            return reject(format!(
                "component {index} is not a finite ordered interval"
            ));
        }
        let component_margin = if witness.sign() > 0 { lo } else { -hi };
        if !(component_margin > 0.0) || !component_margin.is_finite() {
            return reject(format!(
                "component {index} does not certify the recorded sign"
            ));
        }
        margin = margin.min(component_margin);
    }
    let lower = match witness.kind() {
        NonzeroKind::Bernstein => margin / witness.denominator_lower(),
        NonzeroKind::Interval => margin,
    };
    if !(lower > 0.0) || !lower.is_finite() {
        return reject("the recomputed exclusion lower bound is not strictly positive".to_string());
    }
    if !approx_eq(lower, witness.lower_bound()) {
        return reject(format!(
            "the stored lower bound {} disagrees with the recompute {lower}",
            witness.lower_bound()
        ));
    }
    Ok(lower)
}

/// The A1 checker: a graph cell's uniform parameterized Krawczyk conditions are
/// recomputed from its stored data. A sample chain presented as a graph cell is
/// rejected by type, never reinterpreted.
pub fn check_graph_cell(cell: &ChainCell) -> Result<(), CertFailure> {
    let graph = match cell {
        ChainCell::Sample(sample) => {
            return Err(CertFailure::new(
                CertFamily::Graph,
                None,
                None,
                format!(
                    "chart {} is a SampleChain (sampled root + adjacency, no completeness); it is not a GraphCell (A1)",
                    sample.chart_index()
                ),
            ))
        }
        ChainCell::Graph(graph) => graph,
    };
    check_graph_witness(graph.witness())
}

fn check_graph_witness(witness: &ParameterizedRootWitness) -> Result<(), CertFailure> {
    let reject = |detail: String| Err(CertFailure::new(CertFamily::Graph, None, None, detail));
    if witness.continuation_axis() >= 4 {
        return reject("the continuation axis is outside 0..4".to_string());
    }
    let tau = witness.continuation_interval();
    if !interval_ordered_iv(tau) || tau[0] < 0.0 || tau[1] > 1.0 || tau[0] >= tau[1] {
        return reject(
            "the continuation interval is not a non-degenerate unit interval".to_string(),
        );
    }
    if !witness
        .variables()
        .iter()
        .copied()
        .all(|interval| interval_ordered_iv(interval) && interval[0] >= 0.0 && interval[1] <= 1.0)
    {
        return reject("the variable boxes are not finite ordered unit intervals".to_string());
    }
    if witness
        .center()
        .iter()
        .zip(witness.variables().iter())
        .any(|(&value, box_)| !value.is_finite() || value < box_[0] || value > box_[1])
    {
        return reject("the Krawczyk centre is outside the variable box".to_string());
    }
    let defect = defect_from(witness.inverse(), *witness.jacobian());
    let contraction = contraction_of(defect);
    if !(contraction < 1.0) || !approx_eq(contraction, witness.contraction()) {
        return reject(format!(
            "the uniform contraction {contraction} does not reproduce the stored {}",
            witness.contraction()
        ));
    }
    let image = image_from(witness, defect);
    for (slot, variable) in witness.variables().iter().enumerate() {
        let Some(computed) = image.get(slot) else {
            return reject("the Krawczyk image is incomplete".to_string());
        };
        if !iv_inside(*computed, *variable) {
            return reject(format!(
                "the Krawczyk image on variable {slot} is not strictly inside the box"
            ));
        }
    }
    let determinant = det3_interval(*witness.jacobian());
    if !strictly_one_signed((determinant[0], determinant[1]))
        || !strictly_one_signed(witness.determinant())
    {
        return reject("the transversality determinant does not strictly exclude zero".to_string());
    }
    Ok(())
}

/// The graph proof checker (the chart plus its uniform witness).
pub fn check_graph(proof: &GraphProof) -> Result<(), CertFailure> {
    check_graph_cell(&ChainCell::Graph(proof.cell().clone()))
}

/// The join checker over two graph proofs and a join witness.
pub fn check_join(join: &JoinWitness) -> Result<(), CertFailure> {
    if let Err(failure) = check_graph(join.first()) {
        return Err(family_failure(
            CertFamily::Join,
            &failure,
            "the first graph proof is rejected",
        ));
    }
    if let Err(failure) = check_graph(join.second()) {
        return Err(family_failure(
            CertFamily::Join,
            &failure,
            "the second graph proof is rejected",
        ));
    }
    if let Err(failure) = check_graph_witness(join.common_root()) {
        return Err(family_failure(
            CertFamily::Join,
            &failure,
            "the common-section root witness is rejected",
        ));
    }
    let transition = join.transition_box();
    if !box_ordered(transition) || !units_box(transition) {
        return Err(CertFailure::new(
            CertFamily::Join,
            None,
            None,
            "the transition box is not a finite ordered unit box",
        ));
    }
    let root_box = witness_box(join.common_root());
    if !box_inside(root_box, transition) {
        return Err(CertFailure::new(
            CertFamily::Join,
            None,
            None,
            "the transition box lacks the common-section root",
        ));
    }
    if !boxes_overlap(root_box, join.first().cell().chart_box())
        || !boxes_overlap(root_box, join.second().cell().chart_box())
    {
        return Err(CertFailure::new(
            CertFamily::Join,
            None,
            None,
            "the common-section root is not chart-compatible with both graph proofs",
        ));
    }
    let determinant = det3(join.rank_minor());
    let rank = join.rank_interval();
    if !strictly_one_signed(rank)
        || determinant < rank.0
        || determinant > rank.1
        || !(determinant != 0.0)
    {
        return Err(CertFailure::new(
            CertFamily::Join,
            None,
            None,
            "the stored rank witness does not certify a nonzero 3x3 minor",
        ));
    }
    let first_incidences = join.first().incidences();
    let second_incidences = join.second().incidences();
    let mut shared_orientation = 1i8;
    for &(axis, side) in first_incidences {
        if let Some(&(_, other)) = second_incidences.iter().find(|&&(other, _)| other == axis) {
            shared_orientation *= side * other;
        }
    }
    if join.orientation() != shared_orientation {
        return Err(CertFailure::new(
            CertFamily::Join,
            None,
            None,
            "the orientation/incidence witness does not agree with the shared incidences",
        ));
    }
    if join
        .join_region()
        .iter()
        .any(|&piece| !box_inside(piece, transition))
    {
        return Err(CertFailure::new(
            CertFamily::Join,
            None,
            None,
            "a join-region piece lies outside the transition box",
        ));
    }
    if cover_gap(transition, join.join_region()).is_some() {
        return Err(CertFailure::new(
            CertFamily::Join,
            None,
            None,
            "the join-region pieces do not cover the transition box",
        ));
    }
    Ok(())
}

/// The separator/margin checker: both signed difference lower bounds are
/// recomputed per piece and must be strictly positive (T3.3). There is no
/// external delta input.
pub fn check_margin(separator: &SeparatorWitness) -> Result<(), CertFailure> {
    if let Err(failure) = check_graph(separator.first()) {
        return Err(family_failure(
            CertFamily::Margin,
            &failure,
            "the first graph proof is rejected",
        ));
    }
    if let Err(failure) = check_graph(separator.second()) {
        return Err(family_failure(
            CertFamily::Margin,
            &failure,
            "the second graph proof is rejected",
        ));
    }
    for (index, piece) in separator.pieces().iter().enumerate() {
        let first = piece.first_difference();
        let second = piece.second_difference();
        if !interval_ordered(first) || !interval_ordered(second) {
            return Err(CertFailure::new(
                CertFamily::Margin,
                None,
                None,
                format!("margin piece {index} is not a finite ordered interval"),
            ));
        }
        let first_lower = first.0;
        let second_lower = second.0;
        if !(first_lower > 0.0) || !(second_lower > 0.0) {
            return Err(CertFailure::new(
                CertFamily::Margin,
                None,
                None,
                format!("margin piece {index} has a non-positive signed difference bound"),
            ));
        }
        if !approx_eq(first_lower, piece.first_lower())
            || !approx_eq(second_lower, piece.second_lower())
        {
            return Err(CertFailure::new(
                CertFamily::Margin,
                None,
                None,
                format!(
                    "margin piece {index} stores a lower bound that disagrees with the recompute"
                ),
            ));
        }
    }
    Ok(())
}

/// The A2/A5 partition checker: exactly one leaf kind, a closed-cell cover (no
/// almost-everywhere gap), explicit boundary ownership or checked overlap
/// identities, and nonvacuous unresolved ownership.
pub fn check_partition(partition: &PartitionWitness) -> Result<(), CertFailure> {
    let domain = partition.domain();
    let leaves = partition.leaves();
    if !box_ordered(domain) {
        return Err(CertFailure::new(
            CertFamily::Partition,
            None,
            None,
            "the partition domain is not a finite ordered box",
        ));
    }
    let mut cells = Vec::with_capacity(leaves.len());
    for (index, leaf) in leaves.iter().enumerate() {
        if !box_ordered(leaf.cell()) || !box_inside(leaf.cell(), domain) {
            return Err(CertFailure::new(
                CertFamily::Partition,
                None,
                None,
                format!("partition leaf {index} is not a closed cell inside the domain"),
            ));
        }
        if leaf.classified() != (leaf.kind() != LeafKind::TypedU) {
            return Err(CertFailure::new(
                CertFamily::Partition,
                None,
                None,
                format!(
                    "partition leaf {index} carries kind {} with a contradictory classification flag (A2)",
                    leaf.kind().label()
                ),
            ));
        }
        for &other in leaf.overlaps() {
            let Some(neighbor) = leaves.get(other) else {
                return Err(CertFailure::new(
                    CertFamily::Partition,
                    None,
                    None,
                    format!("partition leaf {index} names a dangling overlap {other}"),
                ));
            };
            if other == index || !neighbor.overlaps().contains(&index) {
                return Err(CertFailure::new(
                    CertFamily::Partition,
                    None,
                    None,
                    format!(
                        "partition leaf {index} has an unchecked overlap identity with {other}"
                    ),
                ));
            }
            if !boxes_overlap(leaf.cell(), neighbor.cell()) {
                return Err(CertFailure::new(
                    CertFamily::Partition,
                    None,
                    None,
                    format!("partition leaf {index} claims an overlap with disjoint leaf {other}"),
                ));
            }
        }
        cells.push(leaf.cell());
    }
    if cover_gap(domain, &cells).is_some() {
        return Err(CertFailure::new(
            CertFamily::Partition,
            None,
            None,
            "the partition cover has a boundary gap; an almost-everywhere cover is rejected (A2)",
        ));
    }
    for (index, leaf) in leaves.iter().enumerate() {
        for axis in 0..4 {
            for (side, sign) in [(0usize, -1i8), (1usize, 1i8)] {
                let value = leaf.cell()[axis][side];
                let on_domain = if sign < 0 {
                    value <= domain[axis][0]
                } else {
                    value >= domain[axis][1]
                };
                if on_domain {
                    continue;
                }
                let overlap_owns = leaf.overlaps().iter().any(|&other| {
                    leaves.get(other).is_some_and(|neighbor| {
                        let neighbor_value = neighbor.cell()[axis][side];
                        (neighbor_value - value).abs() <= 0.0 && neighbor.boundary_owner()
                    })
                });
                if !leaf.boundary_owner() && !overlap_owns {
                    return Err(CertFailure::new(
                        CertFamily::Partition,
                        None,
                        None,
                        format!(
                            "partition leaf {index} has an unowned interior boundary on axis {axis}"
                        ),
                    ));
                }
            }
        }
    }
    Ok(())
}

/// The first uncovered midpoint of `domain` by the closed `boxes`, if any. The
/// coordinate-compressed 4D k-d walk checks exact intervals of stored boxes
/// (no sampling tolerance) while pruning completely covered subgrids in `O(1)`.
fn cover_gap(domain: [[f64; 2]; 4], boxes: &[[[f64; 2]; 4]]) -> Option<[f64; 4]> {
    let mut coords: [Vec<f64>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    for axis in 0..4 {
        coords[axis].push(domain[axis][0]);
        coords[axis].push(domain[axis][1]);
    }
    for box_ in boxes {
        for axis in 0..4 {
            let lo = box_[axis][0].max(domain[axis][0]);
            let hi = box_[axis][1].min(domain[axis][1]);
            if lo < hi {
                coords[axis].push(lo);
                coords[axis].push(hi);
            }
        }
    }
    let mut mids: [Vec<f64>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    for axis in 0..4 {
        coords[axis].sort_by(|left, right| left.total_cmp(right));
        coords[axis].dedup();
        if coords[axis].len() < 2 {
            return Some([
                domain[axis][0],
                domain[axis][0],
                domain[axis][0],
                domain[axis][0],
            ]);
        }
        mids[axis].reserve(coords[axis].len().saturating_sub(1));
        for window in coords[axis].windows(2) {
            if let [lo, hi] = *window {
                mids[axis].push(0.5 * (lo + hi));
            }
        }
    }
    let [m0, m1, m2, m3] = &mids;
    let bounds = [[0, m0.len()], [0, m1.len()], [0, m2.len()], [0, m3.len()]];
    let active: Vec<usize> = boxes
        .iter()
        .enumerate()
        .filter_map(|(index, box_)| box_ordered(*box_).then_some(index))
        .collect();
    cover_gap_region(boxes, &mids, bounds, &active)
}

fn cover_gap_region(
    boxes: &[[[f64; 2]; 4]],
    mids: &[Vec<f64>; 4],
    bounds: [[usize; 2]; 4],
    active: &[usize],
) -> Option<[f64; 4]> {
    let mut lo_mid = [0.0; 4];
    let mut hi_mid = [0.0; 4];
    let mut split_axis = 0usize;
    let mut max_span = 0usize;
    for (axis, (((&[lo, hi], axis_mids), lo_out), hi_out)) in bounds
        .iter()
        .zip(mids.iter())
        .zip(lo_mid.iter_mut())
        .zip(hi_mid.iter_mut())
        .enumerate()
    {
        if lo >= hi {
            return None;
        }
        *lo_out = *axis_mids.get(lo)?;
        *hi_out = *axis_mids.get(hi - 1)?;
        let span = hi - lo;
        if span > max_span {
            max_span = span;
            split_axis = axis;
        }
    }
    let mut filtered = Vec::with_capacity(active.len());
    for &box_index in active {
        let box_ = *boxes.get(box_index)?;
        let overlaps = box_
            .iter()
            .zip(lo_mid.iter())
            .zip(hi_mid.iter())
            .all(|((&[b0, b1], &l), &h)| b0 <= h && b1 >= l);
        if !overlaps {
            continue;
        }
        let covers_all = box_
            .iter()
            .zip(lo_mid.iter())
            .zip(hi_mid.iter())
            .all(|((&[b0, b1], &l), &h)| b0 <= l && h <= b1);
        if covers_all {
            return None;
        }
        filtered.push(box_index);
    }
    if filtered.is_empty() {
        return Some(lo_mid);
    }
    if max_span <= 1 {
        // Every axis has one elementary interval (`lo_mid == hi_mid`), so any
        // overlapping box already satisfied `covers_all` and returned `None`.
        return None;
    }
    let &[lo, hi] = bounds.get(split_axis)?;
    let mid = lo + (hi - lo) / 2;
    let mut left = bounds;
    if let Some(slot) = left.get_mut(split_axis) {
        *slot = [lo, mid];
    }
    let mut right = bounds;
    if let Some(slot) = right.get_mut(split_axis) {
        *slot = [mid, hi];
    }
    cover_gap_region(boxes, mids, left, &filtered)
        .or_else(|| cover_gap_region(boxes, mids, right, &filtered))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::nary::{
        BoundaryIncidence, ExcludedLeaf, ExhaustivenessTier, FacePairContact, FaceRef,
        IntersectionCover, RegularChart, SampleChain, SingularLeaf, TraceFailure,
        UniformKrawczykData, UniquenessWitness,
    };

    fn witness() -> Result<UniquenessWitness, String> {
        UniquenessWitness::certified([0.0, 0.0, 0.0], [1.0; 3], 0.0)
            .ok_or_else(|| "a finite witness is certified".to_string())
    }

    fn chart(incidences: usize) -> Result<RegularChart, String> {
        let rows = (0..incidences)
            .filter_map(|index| {
                BoundaryIncidence::at((index % 3) as u8, if index % 2 == 0 { -1 } else { 1 })
            })
            .collect();
        RegularChart::from_parts(0, (0.5, 1.5), witness()?, rows)
            .ok_or_else(|| "the chart admits".to_string())
    }

    fn box_(u: [f64; 2], v: [f64; 2], s: [f64; 2], t: [f64; 2]) -> [[f64; 2]; 4] {
        [u, v, s, t]
    }

    fn link(
        enclosure: Option<[[f64; 2]; 4]>,
        predecessor: Option<usize>,
        successor: Option<usize>,
        chart_index: usize,
        chart_incidences: Vec<(u8, i8)>,
    ) -> LinkView {
        LinkView {
            enclosure,
            predecessor,
            successor,
            chart_index,
            chart_incidences,
        }
    }

    fn view(links: Vec<LinkView>, chart_count: usize) -> ChainView {
        ChainView { links, chart_count }
    }

    fn audit_chain(chain_view: &ChainView) -> Audit {
        let mut audit = Audit::default();
        check_chain(0, chain_view, &mut audit);
        audit
    }

    fn audit_ledger(ledger: &CauseLedger) -> Audit {
        let mut audit = Audit::default();
        check_cause_ledger(ledger, &mut audit);
        audit
    }

    fn has_failure(audit: &Audit, family: CertFamily) -> bool {
        audit
            .failures
            .iter()
            .any(|failure| failure.family() == family)
    }

    #[test]
    fn a_clean_chain_and_ledger_pass_every_family() -> Result<(), String> {
        let chain = CertifiedTraceChain::from_accepted(
            vec![chart(0)?, chart(0)?],
            vec![
                box_([0.0, 0.10], [0.2, 0.4], [0.1, 0.2], [0.1, 0.1]),
                box_([0.099, 0.2], [0.2, 0.4], [0.1, 0.2], [0.1, 0.1]),
            ],
        );
        assert_eq!(chain.maximal_chains().len(), 1);

        let cover = IntersectionCover::from_parts_with_singular(
            Vec::new(),
            vec![ExcludedLeaf::new(
                0,
                0,
                TraceFailure::new("R2-contact", "a certified trace crosses the cell"),
            )],
            vec![SingularLeaf::named(
                0,
                1,
                TraceFailure::new("R2-contact", "the cell interior is singular"),
            )],
            Vec::new(),
            ExhaustivenessTier::Incomplete,
        );
        let contacts = Contacts::from_parts(
            vec![FacePairContact::new(
                FaceRef::new(0, 0),
                FaceRef::new(0, 1),
                PairOutcome::Certified(chain),
            )],
            cover,
        );

        let report =
            check_contacts(&contacts).map_err(|err| format!("landed witness is clean: {err:?}"))?;
        assert!(report.is_clean());
        assert_eq!(
            report.family(CertFamily::Adjacency).map(|r| r.checked()),
            Some(1)
        );
        assert_eq!(
            report
                .family(CertFamily::EnclosureSanity)
                .map(|r| r.checked()),
            Some(2)
        );
        assert_eq!(
            report
                .family(CertFamily::FootprintConsistency)
                .map(|r| r.checked()),
            Some(4)
        );
        assert_eq!(
            report.family(CertFamily::Maximality).map(|r| r.checked()),
            Some(1)
        );
        assert_eq!(
            report
                .family(CertFamily::ExclusionCauses)
                .map(|r| r.checked()),
            Some(3)
        );
        for family in report.families() {
            assert_eq!(
                family.failed(),
                0,
                "{} has no failure",
                family.family().label()
            );
        }
        Ok(())
    }

    #[test]
    fn a_widened_box_that_breaks_adjacency_is_rejected() {
        let chain_view = view(
            vec![
                link(
                    Some(box_([0.0, 0.05], [0.2, 0.4], [0.1, 0.2], [0.1, 0.1])),
                    None,
                    Some(1),
                    0,
                    Vec::new(),
                ),
                link(
                    Some(box_([0.5, 0.6], [0.2, 0.4], [0.1, 0.2], [0.1, 0.1])),
                    Some(0),
                    None,
                    1,
                    Vec::new(),
                ),
            ],
            2,
        );
        let audit = audit_chain(&chain_view);
        assert!(has_failure(&audit, CertFamily::Adjacency));
    }

    #[test]
    fn a_nan_bound_is_rejected() {
        let chain_view = view(
            vec![link(
                Some(box_([f64::NAN, 0.5], [0.2, 0.4], [0.1, 0.2], [0.1, 0.1])),
                None,
                None,
                0,
                Vec::new(),
            )],
            1,
        );
        let audit = audit_chain(&chain_view);
        assert!(has_failure(&audit, CertFamily::EnclosureSanity));
    }

    #[test]
    fn a_flipped_footprint_class_is_rejected() {
        // The stored footprint is strictly interior, but the chart records two
        // boundary incidences: the two classifications cannot both be true.
        let chain_view = view(
            vec![link(
                Some(box_([0.2, 0.3], [0.2, 0.3], [0.2, 0.3], [0.2, 0.3])),
                None,
                None,
                0,
                vec![(0, -1), (0, 1)],
            )],
            1,
        );
        let audit = audit_chain(&chain_view);
        assert!(has_failure(&audit, CertFamily::FootprintConsistency));
    }

    #[test]
    fn a_dangling_successor_index_is_rejected() {
        let chain_view = view(
            vec![link(
                Some(box_([0.2, 0.3], [0.2, 0.3], [0.2, 0.3], [0.2, 0.3])),
                None,
                Some(9),
                0,
                Vec::new(),
            )],
            1,
        );
        let audit = audit_chain(&chain_view);
        assert!(has_failure(&audit, CertFamily::Maximality));
    }

    #[test]
    fn a_cause_count_that_does_not_sum_is_rejected() {
        let mut ledger = CauseLedger::new(3);
        ledger.record(CauseEntry::new(0, 0, ExclusionCause::TraceCrossed.label()));
        ledger.record(CauseEntry::new(0, 1, ExclusionCause::Singular.label()));
        let audit = audit_ledger(&ledger);
        assert!(has_failure(&audit, CertFamily::ExclusionCauses));
        assert!(audit
            .failures
            .iter()
            .any(|failure| failure.detail().contains("sum to 2")));
    }

    #[test]
    fn an_unknown_cause_label_is_rejected() {
        let mut ledger = CauseLedger::new(1);
        ledger.record(CauseEntry::new(0, 0, "not-a-class"));
        let audit = audit_ledger(&ledger);
        assert!(has_failure(&audit, CertFamily::ExclusionCauses));
        assert!(audit
            .failures
            .iter()
            .any(|failure| failure.detail().contains("vocabulary")));
    }

    #[test]
    fn a_cycle_in_the_successor_relation_is_rejected() {
        let chain_view = view(
            vec![
                link(
                    Some(box_([0.1, 0.2], [0.2, 0.3], [0.1, 0.2], [0.1, 0.1])),
                    Some(1),
                    Some(1),
                    0,
                    Vec::new(),
                ),
                link(
                    Some(box_([0.1, 0.2], [0.2, 0.3], [0.1, 0.2], [0.1, 0.1])),
                    Some(0),
                    Some(0),
                    1,
                    Vec::new(),
                ),
            ],
            2,
        );
        let audit = audit_chain(&chain_view);
        assert!(has_failure(&audit, CertFamily::Maximality));
    }

    fn graph_witness(axis: u8) -> Result<ParameterizedRootWitness, String> {
        let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let jacobian: [[[f64; 2]; 3]; 3] = std::array::from_fn(|row| {
            std::array::from_fn(|column| {
                if row == column {
                    [1.0, 1.0]
                } else {
                    [0.0, 0.0]
                }
            })
        });
        ParameterizedRootWitness::certified(UniformKrawczykData {
            axis,
            interval: [0.0, 0.25],
            variables: [[0.0, 1.0]; 3],
            center: [0.5; 3],
            inverse: identity,
            jacobian,
            residual: [[0.0, 0.0]; 3],
            defect: [[[0.0, 0.0]; 3]; 3],
            image: [[0.5, 0.5]; 3],
            contraction: 0.0,
            determinant: (1.0, 1.0),
        })
        .ok_or_else(|| "the uniform witness is well formed".to_string())
    }

    fn graph_cell() -> Result<GraphCell, String> {
        Ok(GraphCell::from_parts(0, graph_witness(0)?))
    }

    fn graph_proof() -> Result<GraphProof, String> {
        GraphProof::from_parts(graph_cell()?, 0, vec![(0, -1)])
            .ok_or_else(|| "the proof admits".to_string())
    }

    #[test]
    fn a_nonzero_witness_is_recomputed_and_a_tampered_bound_is_rejected() -> Result<(), String> {
        let witness = NonzeroWitness::from_parts(
            NonzeroKind::Bernstein,
            box_([0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]),
            vec![(0.2, 0.4), (0.3, 0.5)],
            2.0,
            1,
            0.1,
        )
        .ok_or_else(|| "the exclusion witness admits".to_string())?;
        assert_eq!(
            check_exclude(&witness)
                .map_err(|err| format!("the lower bound recomputes: {err:?}"))?,
            0.1
        );

        let tampered = NonzeroWitness::from_parts(
            NonzeroKind::Bernstein,
            box_([0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]),
            vec![(0.2, 0.4), (0.3, 0.5)],
            2.0,
            1,
            0.9,
        )
        .ok_or_else(|| "the malformed claim still has structure".to_string())?;
        let failure = match check_exclude(&tampered) {
            Err(failure) => failure,
            Ok(_) => return Err("a disagreeing bound must be rejected".to_string()),
        };
        assert_eq!(failure.family(), CertFamily::Exclude);
        assert!(failure.detail().contains("disagrees"));
        Ok(())
    }

    #[test]
    fn check_graph_accepts_a_uniform_cell_and_rejects_a_sample_chain_masquerade(
    ) -> Result<(), String> {
        assert!(check_graph(&graph_proof()?).is_ok());
        let sample = ChainCell::Sample(SampleChain::new(0));
        let failure = match check_graph_cell(&sample) {
            Err(failure) => failure,
            Ok(_) => return Err("a SampleChain is not a GraphCell (A1)".to_string()),
        };
        assert_eq!(failure.family(), CertFamily::Graph);
        assert!(failure.detail().contains("SampleChain"));
        Ok(())
    }

    #[test]
    fn a_join_without_the_common_section_root_is_rejected() -> Result<(), String> {
        let root = graph_witness(0)?;
        let first = graph_proof()?;
        let second = graph_proof()?;
        let transition = witness_box(&root);
        let rank = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let join = JoinWitness::from_parts(
            first.clone(),
            second.clone(),
            transition,
            root.clone(),
            rank,
            (1.0, 1.0),
            1,
            vec![transition],
        )
        .ok_or_else(|| "the join witness admits".to_string())?;
        assert!(check_join(&join).is_ok());

        let mut shifted = transition;
        if let Some(first_interval) = shifted.first_mut() {
            *first_interval = [0.5, 0.75];
        }
        let broken = JoinWitness::from_parts(
            first,
            second,
            shifted,
            root,
            rank,
            (1.0, 1.0),
            1,
            vec![shifted],
        )
        .ok_or_else(|| "the structurally valid join admits".to_string())?;
        let failure = match check_join(&broken) {
            Err(failure) => failure,
            Ok(_) => return Err("a transition box without the root must be rejected".to_string()),
        };
        assert_eq!(failure.family(), CertFamily::Join);
        assert!(failure.detail().contains("common-section root"));
        Ok(())
    }

    #[test]
    fn a_margin_whose_stored_bound_disagrees_is_rejected() -> Result<(), String> {
        let piece = MarginPiece::from_parts((0.2, 0.4), (0.3, 0.5), 0.2, 0.3);
        let separator = SeparatorWitness::from_parts(graph_proof()?, graph_proof()?, vec![piece])
            .ok_or_else(|| "the separator admits".to_string())?;
        assert!(check_margin(&separator).is_ok());

        let tampered = MarginPiece::from_parts((0.2, 0.4), (0.3, 0.5), 0.9, 0.3);
        let separator =
            SeparatorWitness::from_parts(graph_proof()?, graph_proof()?, vec![tampered])
                .ok_or_else(|| "the structurally valid separator admits".to_string())?;
        let failure = match check_margin(&separator) {
            Err(failure) => failure,
            Ok(_) => return Err("a disagreeing margin must be rejected".to_string()),
        };
        assert_eq!(failure.family(), CertFamily::Margin);
        assert!(failure.detail().contains("disagrees"));
        Ok(())
    }

    fn partition_leaf(kind: LeafKind, lo: f64, hi: f64) -> PartitionLeaf {
        PartitionLeaf::from_parts(
            kind,
            box_([lo, hi], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]),
            kind != LeafKind::TypedU,
            true,
            Vec::new(),
        )
    }

    #[test]
    fn a_partition_with_a_boundary_gap_is_rejected() -> Result<(), String> {
        let domain = box_([0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]);
        let closed = PartitionWitness::from_parts(
            domain,
            vec![
                partition_leaf(LeafKind::Graph, 0.0, 0.5),
                partition_leaf(LeafKind::Exclude, 0.5, 1.0),
            ],
        )
        .ok_or_else(|| "the closed cover admits".to_string())?;
        assert!(check_partition(&closed).is_ok());

        let gapped = PartitionWitness::from_parts(
            domain,
            vec![
                partition_leaf(LeafKind::Graph, 0.0, 0.4),
                partition_leaf(LeafKind::Exclude, 0.6, 1.0),
            ],
        )
        .ok_or_else(|| "the structurally valid cover admits".to_string())?;
        let failure = match check_partition(&gapped) {
            Err(failure) => failure,
            Ok(_) => return Err("an almost-everywhere cover must be rejected".to_string()),
        };
        assert_eq!(failure.family(), CertFamily::Partition);
        assert!(failure.detail().contains("boundary gap"));
        Ok(())
    }

    #[test]
    fn a_typed_u_leaf_used_as_classified_is_rejected() -> Result<(), String> {
        let domain = box_([0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]);
        let leaf = PartitionLeaf::from_parts(LeafKind::TypedU, domain, true, true, Vec::new());
        let partition = PartitionWitness::from_parts(domain, vec![leaf])
            .ok_or_else(|| "the structurally valid partition admits".to_string())?;
        let failure = match check_partition(&partition) {
            Err(failure) => failure,
            Ok(_) => return Err("a TypedU leaf cannot be classified".to_string()),
        };
        assert_eq!(failure.family(), CertFamily::Partition);
        assert!(failure.detail().contains("typed-u"));
        Ok(())
    }

    fn exclude_witness(lo: f64, hi: f64) -> Result<NonzeroWitness, String> {
        NonzeroWitness::from_parts(
            NonzeroKind::Bernstein,
            box_([lo, hi], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]),
            vec![(0.2, 0.4)],
            1.0,
            1,
            0.2,
        )
        .ok_or_else(|| "the exclusion witness admits".to_string())
    }

    #[test]
    fn a_complete_zero_typed_u_partition_emits_and_checks_the_identity() -> Result<(), String> {
        let domain = box_([0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]);
        let partition = PartitionWitness::from_parts(
            domain,
            vec![
                partition_leaf(LeafKind::Graph, 0.0, 0.4),
                PartitionLeaf::from_parts(
                    LeafKind::Exclude,
                    box_([0.4, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]),
                    true,
                    true,
                    Vec::new(),
                ),
            ],
        )
        .ok_or_else(|| "the complete cover admits".to_string())?;
        let certificate =
            CompletenessCertificate::from_parts(partition, vec![exclude_witness(0.4, 1.0)?])
                .ok_or_else(|| "zero TypedU emits the identity".to_string())?;
        assert_eq!(certificate.record().typed_u_leaves(), 0);
        assert_eq!(certificate.record().exclude_leaves(), 1);
        assert_eq!(certificate.rounding_policy(), "RN+ulp");
        assert!(check_completeness(&certificate).is_ok());
        Ok(())
    }

    #[test]
    fn a_partition_with_a_typed_u_leaf_never_emits_completeness() -> Result<(), String> {
        let domain = box_([0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]);
        let partition = PartitionWitness::from_parts(
            domain,
            vec![
                partition_leaf(LeafKind::Graph, 0.0, 0.4),
                partition_leaf(LeafKind::TypedU, 0.4, 1.0),
            ],
        )
        .ok_or_else(|| "the partition admits".to_string())?;
        assert!(
            CompletenessCertificate::from_parts(partition, Vec::new()).is_none(),
            "any TypedU leaf forbids the completeness identity"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tt6_tests {
    use super::*;
    use crate::boolean::arrangement::exclusion::ResidueCause;
    use crate::boolean::nary::{
        CellSegment, CellSegmentSource, CellSide, ExhaustivenessTier, FaceIncidencePair, FaceRef,
        LeafKind, RegularChart, RegularLeaf, UniquenessWitness,
    };
    use crate::face_arrangement::{
        assemble, merge_pair_arrangements, ArcDraft, ArrangementInput, ClippedRegularLeaf,
        FacePreimage, HoleDraft, PairArrangement, TrimProvenance,
    };

    fn preimage(leaf: usize, kind: LeafKind, cell: [[f64; 2]; 4]) -> FacePreimage {
        FacePreimage {
            leaf,
            kind,
            cell,
            projected: [[cell[0][0], cell[0][1]], [cell[1][0], cell[1][1]]],
        }
    }

    fn graph_row(leaf: usize, u: [f64; 2], v: [f64; 2], s: [f64; 2], t: [f64; 2]) -> FacePreimage {
        preimage(leaf, LeafKind::Graph, [u, v, s, t])
    }

    fn incidence() -> FaceIncidencePair {
        FaceIncidencePair::new(FaceRef::new(0, 0), FaceRef::new(1, 0))
    }

    fn crossing_input(holes: Vec<HoleDraft>) -> ArrangementInput {
        ArrangementInput {
            domain: [[0.0, 0.0], [1.0, 1.0]],
            preimages: vec![
                graph_row(0, [0.0, 1.0], [0.49, 0.51], [0.1, 0.2], [0.1, 0.2]),
                graph_row(1, [0.49, 0.51], [0.0, 1.0], [0.8, 0.9], [0.8, 0.9]),
                preimage(2, LeafKind::Exclude, [[0.0, 1.0]; 4]),
            ],
            arcs: vec![
                ArcDraft {
                    run: 0,
                    preimages: vec![0],
                    vertices: vec![[0.0, 0.5], [1.0, 0.5]],
                    tube_radius: 0.01,
                },
                ArcDraft {
                    run: 1,
                    preimages: vec![1],
                    vertices: vec![[0.5, 0.0], [0.5, 1.0]],
                    tube_radius: 0.01,
                },
            ],
            holes,
            incidence: Some(incidence()),
        }
    }

    fn crossing_certificate() -> Result<FaceArrangementCertificate, String> {
        assemble(crossing_input(Vec::new()))
            .map_err(|err| format!("the synthetic crossing face assembles: {err:?}"))
    }

    #[test]
    fn a_fully_complete_synthetic_face_emits_the_complete_arrangement() -> Result<(), String> {
        let certificate = crossing_certificate()?;
        let verdict = check_face_arrangement(&certificate);
        assert!(verdict.accepted, "{}", verdict.summary_line());
        for stage in ArrangementStage::ALL {
            assert!(
                verdict.stage(stage).is_some_and(|record| record.accepted),
                "stage {} must accept",
                stage.label()
            );
        }
        assert_eq!(certificate.crossings.len(), 1);
        let first_crossing = certificate
            .crossings
            .first()
            .ok_or_else(|| "crossing present".to_string())?;
        assert!(matches!(
            first_crossing.verdict,
            CrossingVerdict::DoublePoint { preimages } if preimages[0] != preimages[1]
        ));
        assert_eq!(certificate.holes.len(), 0);
        assert_eq!(certificate.domain_covered_by_holes, false);
        assert!(certificate.certified_face_count > 0);
        let cover = certificate
            .cover
            .as_ref()
            .ok_or_else(|| "the seam value constructs".to_string())?;
        // The producer does not fabricate clipped regular-leaf geometry, so a
        // certified face keeps the seam Incomplete instead of an empty
        // complete cover.
        assert_eq!(cover.tier(), ExhaustivenessTier::Incomplete);
        assert!(cover.excluded().is_empty());
        assert_eq!(cover.face_incidence().len(), 1);
        eprintln!("TT-6 synthetic complete: {}", verdict.summary_line());
        Ok(())
    }

    #[test]
    fn a_tampered_double_point_refuses_stage_one() -> Result<(), String> {
        let mut certificate = crossing_certificate()?;
        let crossing = certificate
            .crossings
            .iter_mut()
            .find(|crossing| matches!(crossing.verdict, CrossingVerdict::DoublePoint { .. }))
            .ok_or_else(|| "the synthetic face carries a DoublePoint".to_string())?;
        if let CrossingVerdict::DoublePoint { preimages } = &mut crossing.verdict {
            preimages[1] = preimages[0];
        }
        let verdict = check_face_arrangement(&certificate);
        assert!(!verdict.accepted);
        assert!(
            verdict
                .refusals
                .iter()
                .any(|line| line.contains("DoublePoint")),
            "the stage-1 refusal names the tampered DoublePoint: {}",
            verdict.summary_line()
        );
        assert!(
            verdict
                .stage(ArrangementStage::PartitionBijection)
                .is_some_and(|record| !record.accepted),
            "stage 1 must refuse a DoublePoint with one preimage: {}",
            verdict.summary_line()
        );
        Ok(())
    }

    #[test]
    fn an_artificially_overlapping_arc_pair_refuses_stage_two() -> Result<(), String> {
        let mut input = crossing_input(Vec::new());
        input.arcs = vec![
            ArcDraft {
                run: 0,
                preimages: vec![0],
                vertices: vec![[0.0, 0.5], [1.0, 0.5]],
                tube_radius: 0.01,
            },
            ArcDraft {
                run: 1,
                preimages: vec![1],
                vertices: vec![[0.2, 0.5], [0.8, 0.5]],
                tube_radius: 0.01,
            },
        ];
        let certificate = assemble(input)
            .map_err(|err| format!("the overlapping pair still assembles: {err:?}"))?;
        let verdict = check_face_arrangement(&certificate);
        assert!(!verdict.accepted);
        assert!(
            verdict.refusals.iter().any(|line| line.contains("overlap")),
            "the stage-2 refusal names the artificial overlap: {}",
            verdict.summary_line()
        );
        assert!(
            verdict
                .stage(ArrangementStage::Disjointness)
                .is_some_and(|record| !record.accepted),
            "stage 2 must refuse an uncertified overlap: {}",
            verdict.summary_line()
        );
        Ok(())
    }

    #[test]
    fn a_valence_one_dcel_vertex_refuses_stage_three() -> Result<(), String> {
        let mut certificate = crossing_certificate()?;
        certificate.dcel.vertices.push([0.123, 0.456]);
        let verdict = check_face_arrangement(&certificate);
        assert!(!verdict.accepted);
        assert!(
            verdict.refusals.iter().any(|line| line.contains("valence")),
            "the stage-3 refusal names the valence-1 vertex: {}",
            verdict.summary_line()
        );
        assert!(
            verdict
                .stage(ArrangementStage::Dcel)
                .is_some_and(|record| !record.accepted),
            "stage 3 must refuse a valence-1 vertex: {}",
            verdict.summary_line()
        );
        Ok(())
    }

    #[test]
    fn a_suppressed_sign_flip_refuses_stage_four() -> Result<(), String> {
        let mut certificate = crossing_certificate()?;
        if let Some(arc) = certificate.arcs.first_mut() {
            arc.flip = false;
        }
        let verdict = check_face_arrangement(&certificate);
        assert!(!verdict.accepted);
        assert!(
            verdict
                .refusals
                .iter()
                .any(|line| line.contains("suppresses the flip")),
            "the stage-4 refusal names the suppressed flip: {}",
            verdict.summary_line()
        );
        assert!(
            verdict
                .stage(ArrangementStage::SignFlip)
                .is_some_and(|record| !record.accepted),
            "stage 4 must refuse a suppressed transversal flip: {}",
            verdict.summary_line()
        );
        Ok(())
    }

    /// The synthetic certificate's certified DCEL faces lifted to test cells:
    /// UV coordinates are embedded as `[u, v, 0]` (the checker validates the
    /// trim-loop provenance, not the owning patch, so no real carrier is
    /// needed here).
    fn clipped_faces(
        certificate: &FaceArrangementCertificate,
        left: FaceRef,
    ) -> Result<Vec<ClippedRegularLeaf>, String> {
        let chart = RegularChart::from_parts(
            0,
            (1.0, 1.0),
            UniquenessWitness::certified([0.0, 0.0, 0.0], [1.0, 1.0, 1.0], 0.0)
                .ok_or_else(|| "the test chart witness is finite".to_string())?,
            Vec::new(),
        )
        .ok_or_else(|| "the test chart is non-singular".to_string())?;
        let mut out = Vec::new();
        for (face_index, face) in certificate.dcel.faces.iter().enumerate() {
            if !face.bounded {
                continue;
            }
            let count = face.cycle.len();
            if count < 3 {
                continue;
            }
            let mut vertices = Vec::with_capacity(count);
            for &vertex in &face.cycle {
                let point = certificate
                    .dcel
                    .vertices
                    .get(vertex)
                    .copied()
                    .ok_or_else(|| "the face cycle names a DCEL vertex".to_string())?;
                vertices.push([point[0], point[1], 0.0]);
            }
            let ids: Vec<u64> = (0..count as u64).collect();
            let loops = vec![(0..count).collect::<Vec<usize>>()];
            let mut segments = Vec::with_capacity(count);
            for position in 0..count {
                let a = *ids
                    .get(position)
                    .ok_or_else(|| "segment start id in bounds".to_string())?;
                let b = *ids
                    .get((position + 1) % count)
                    .ok_or_else(|| "segment end id in bounds".to_string())?;
                segments.push(CellSegment::new(a, b, CellSegmentSource::FaceBoundary));
            }
            let cell = RegularLeaf::certified_with_cell(
                (left.leaf(), left.face(), 0),
                (vertices, loops, ids),
                (chart.clone(), CellSide::Minus, segments),
            )
            .ok_or_else(|| "the synthetic clipped cell is well formed".to_string())?;
            let mut trim = Vec::with_capacity(count);
            for position in 0..count {
                let from = *face
                    .cycle
                    .get(position)
                    .ok_or_else(|| "cycle from vertex in bounds".to_string())?;
                let to = *face
                    .cycle
                    .get((position + 1) % count)
                    .ok_or_else(|| "cycle to vertex in bounds".to_string())?;
                let edge = certificate
                    .dcel
                    .edges
                    .iter()
                    .position(|edge| {
                        (edge.from == from && edge.to == to) || (edge.from == to && edge.to == from)
                    })
                    .ok_or_else(|| "the face cycle is an edge sequence".to_string())?;
                let from_uv = certificate
                    .dcel
                    .vertices
                    .get(from)
                    .copied()
                    .ok_or_else(|| "from vertex uv in bounds".to_string())?;
                let to_uv = certificate
                    .dcel
                    .vertices
                    .get(to)
                    .copied()
                    .ok_or_else(|| "to vertex uv in bounds".to_string())?;
                trim.push(TrimProvenance {
                    dcel_edge: edge,
                    from,
                    to,
                    from_uv,
                    to_uv,
                });
            }
            out.push(ClippedRegularLeaf {
                cell,
                dcel_face: face_index,
                trim,
            });
        }
        Ok(out)
    }

    fn synthetic_pair(incidence: FaceIncidencePair) -> Result<PairArrangement, String> {
        let mut input = crossing_input(Vec::new());
        input.incidence = Some(incidence);
        let certificate =
            assemble(input).map_err(|err| format!("the synthetic pair assembles: {err:?}"))?;
        let regular = clipped_faces(&certificate, incidence.left())?;
        Ok(PairArrangement {
            incidence,
            budget: 8_192,
            rho_f: 0.0,
            census_complete: true,
            certificate,
            regular,
            graded: Vec::new(),
        })
    }

    #[test]
    fn a_merged_multi_pair_arrangement_accepts_and_carries_lifted_regular_leaves(
    ) -> Result<(), String> {
        let first = synthetic_pair(FaceIncidencePair::new(
            FaceRef::new(0, 0),
            FaceRef::new(1, 0),
        ))?;
        let second = synthetic_pair(FaceIncidencePair::new(
            FaceRef::new(2, 0),
            FaceRef::new(3, 0),
        ))?;
        let expected = first.regular.len() + second.regular.len();
        let merged = merge_pair_arrangements(vec![first, second])
            .map_err(|err| format!("the synthetic pairs merge into one global cover: {err:?}"))?;
        let verdict = check_merged_face_arrangement(&merged);
        assert!(verdict.accepted, "{}", verdict.summary_line());
        assert!(verdict.pairs.iter().all(|pair| pair.accepted));
        assert_eq!(merged.cover().regular().len(), expected);
        assert!(merged.cover().regular().len() > 0);
        assert_eq!(merged.cover().face_incidence().len(), 2);
        assert_eq!(merged.cover().tier(), ExhaustivenessTier::Complete);
        eprintln!("TT-6.1 merged synthetic: {}", verdict.summary_line());
        Ok(())
    }

    #[test]
    fn a_fabricated_trim_loop_fails_the_regular_leaf_provenance_check() -> Result<(), String> {
        let pair = synthetic_pair(FaceIncidencePair::new(
            FaceRef::new(0, 0),
            FaceRef::new(1, 0),
        ))?;
        let merged = merge_pair_arrangements(vec![pair])
            .map_err(|err| format!("the synthetic pair merges into one cover: {err:?}"))?;
        assert!(check_merged_face_arrangement(&merged).accepted);
        let mut fabricated = merged.clone();
        fabricated
            .pairs
            .first_mut()
            .and_then(|pair| pair.regular.first_mut())
            .and_then(|leaf| leaf.trim.first_mut())
            .ok_or_else(|| "fabricated trim entry exists".to_string())?
            .from_uv = [0.123_456, 0.654_321];
        let verdict = check_merged_face_arrangement(&fabricated);
        assert!(!verdict.accepted);
        assert!(
            verdict
                .refusals
                .iter()
                .any(|line| line.contains("fabricated")),
            "the positive control names the fabricated parameter: {}",
            verdict.summary_line()
        );
        Ok(())
    }

    #[test]
    fn a_cross_pair_regular_leaf_overlap_refuses_the_merged_cover() -> Result<(), String> {
        let first = synthetic_pair(FaceIncidencePair::new(
            FaceRef::new(0, 0),
            FaceRef::new(1, 0),
        ))?;
        let second = synthetic_pair(FaceIncidencePair::new(
            FaceRef::new(0, 0),
            FaceRef::new(1, 1),
        ))?;
        let merged = merge_pair_arrangements(vec![first, second])
            .map_err(|err| format!("the overlapping pairs still merge structurally: {err:?}"))?;
        let verdict = check_merged_face_arrangement(&merged);
        assert!(!verdict.accepted);
        assert!(
            verdict
                .refusals
                .iter()
                .any(|line| line.contains("overlapping regular leaves")),
            "the cross-pair disjointness invariant names the overlap: {}",
            verdict.summary_line()
        );
        Ok(())
    }

    #[test]
    fn a_silently_dropped_hole_refuses_stage_five() -> Result<(), String> {
        let mut input = crossing_input(vec![HoleDraft {
            preimage: 3,
            projected: [[0.6, 0.7], [0.6, 0.7]],
            cause: ResidueCause::Budget,
        }]);
        input.preimages.push(preimage(
            3,
            LeafKind::TypedU,
            [[0.6, 0.7], [0.6, 0.7], [0.5, 0.6], [0.5, 0.6]],
        ));
        let mut certificate = assemble(input)
            .map_err(|err| format!("the holed synthetic face assembles: {err:?}"))?;
        assert!(
            check_face_arrangement(&certificate).accepted,
            "the holed synthetic face is accepted before tampering"
        );
        certificate.holes.clear();
        let verdict = check_face_arrangement(&certificate);
        assert!(!verdict.accepted);
        assert!(
            verdict
                .refusals
                .iter()
                .any(|line| line.contains("hole was dropped")),
            "the stage-5 refusal names the dropped hole: {}",
            verdict.summary_line()
        );
        assert!(
            verdict
                .stage(ArrangementStage::Unresolved)
                .is_some_and(|record| !record.accepted),
            "stage 5 must refuse a silently dropped hole: {}",
            verdict.summary_line()
        );
        Ok(())
    }

    #[test]
    fn cover_gap_prunes_dense_dyadic_4d_tiling_and_detects_missing_corner() -> Result<(), String> {
        let domain = [[0.0, 1.0]; 4];
        // Build a non-uniform 4D dyadic chain of 11 disjoint boxes by bisecting
        // the corner cell down 10 levels (5/5/4/4 breakpoints -> 4*4*3*3 = 144
        // elementary grid cells) and verify exact gap detection and k-d pruning.
        let mut boxes = Vec::new();
        let mut cur = domain;
        for depth in 0..10 {
            let axis = depth % 4;
            let mut rest = cur;
            if let (Some(r_slot), Some(c_slot)) = (rest.get_mut(axis), cur.get_mut(axis)) {
                let [c0, c1] = *c_slot;
                let mid = 0.5 * (c0 + c1);
                *r_slot = [mid, c1];
                *c_slot = [c0, mid];
            }
            boxes.push(rest);
        }
        boxes.push(cur);
        assert!(
            cover_gap(domain, &boxes).is_none(),
            "complete 4D dyadic partition has no gap"
        );
        let removed = boxes.pop();
        assert!(removed.is_some());
        let gap = cover_gap(domain, &boxes)
            .ok_or_else(|| "removing the corner box creates a gap".to_string())?;
        assert!(
            gap.iter()
                .zip(cur.iter())
                .all(|(&g, &[_, hi])| g >= 0.0 && g <= hi),
            "detected gap lies inside the missing corner box: {gap:?}"
        );
        // Reorder/split check: empty or inverted boxes never cover the domain.
        assert!(cover_gap(domain, &[[[1.0, 0.0]; 4]]).is_some());
        Ok(())
    }
}
