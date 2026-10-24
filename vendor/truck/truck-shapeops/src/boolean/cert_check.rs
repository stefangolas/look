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

use super::nary::{
    CertifiedTraceChain, ChainCell, Contacts, GraphCell, LeafKind, PairOutcome,
    ParameterizedRootWitness,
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
/// elementary-cell walk is coordinate-compressed in four dimensions, so it is
/// exact for the finite stored boxes (no sampling tolerance).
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
    }
    let lengths = [
        coords[0].len() - 1,
        coords[1].len() - 1,
        coords[2].len() - 1,
        coords[3].len() - 1,
    ];
    for i0 in 0..lengths[0] {
        for i1 in 0..lengths[1] {
            for i2 in 0..lengths[2] {
                for i3 in 0..lengths[3] {
                    let indices = [i0, i1, i2, i3];
                    let mut midpoint = [0.0; 4];
                    for axis in 0..4 {
                        let index = indices[axis];
                        let lo = coords[axis][index];
                        let hi = coords[axis][index + 1];
                        midpoint[axis] = 0.5 * (lo + hi);
                    }
                    let covered = boxes.iter().any(|box_| {
                        (0..4).all(|axis| {
                            box_[axis][0] <= midpoint[axis] && midpoint[axis] <= box_[axis][1]
                        })
                    });
                    if !covered {
                        return Some(midpoint);
                    }
                }
            }
        }
    }
    None
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::wildcard_enum_match_arm
)]
mod tests {
    use super::*;
    use crate::boolean::nary::{
        BoundaryIncidence, ExcludedLeaf, ExhaustivenessTier, FacePairContact, FaceRef,
        IntersectionCover, RegularChart, SampleChain, SingularLeaf, TraceFailure,
        UniformKrawczykData, UniquenessWitness,
    };

    fn witness() -> UniquenessWitness {
        UniquenessWitness::certified([0.0, 0.0, 0.0], [1.0; 3], 0.0)
            .expect("a finite witness is certified")
    }

    fn chart(incidences: usize) -> RegularChart {
        let rows = (0..incidences)
            .filter_map(|index| {
                BoundaryIncidence::at((index % 3) as u8, if index % 2 == 0 { -1 } else { 1 })
            })
            .collect();
        RegularChart::from_parts(0, (0.5, 1.5), witness(), rows).expect("the chart admits")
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
    fn a_clean_chain_and_ledger_pass_every_family() {
        let chain = CertifiedTraceChain::from_accepted(
            vec![chart(0), chart(0)],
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

        let report = check_contacts(&contacts).expect("the landed witness is clean");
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

    fn graph_witness(axis: u8) -> ParameterizedRootWitness {
        let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let mut jacobian = [[[0.0, 0.0]; 3]; 3];
        for row in 0..3 {
            for column in 0..3 {
                jacobian[row][column] = if row == column {
                    [1.0, 1.0]
                } else {
                    [0.0, 0.0]
                };
            }
        }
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
        .expect("the uniform witness is well formed")
    }

    fn graph_cell() -> GraphCell {
        GraphCell::from_parts(0, graph_witness(0))
    }

    fn graph_proof() -> GraphProof {
        GraphProof::from_parts(graph_cell(), 0, vec![(0, -1)]).expect("the proof admits")
    }

    #[test]
    fn a_nonzero_witness_is_recomputed_and_a_tampered_bound_is_rejected() {
        let witness = NonzeroWitness::from_parts(
            NonzeroKind::Bernstein,
            box_([0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]),
            vec![(0.2, 0.4), (0.3, 0.5)],
            2.0,
            1,
            0.1,
        )
        .expect("the exclusion witness admits");
        assert_eq!(
            check_exclude(&witness).expect("the lower bound recomputes"),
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
        .expect("the malformed claim still has structure");
        let failure = check_exclude(&tampered).expect_err("a disagreeing bound is rejected");
        assert_eq!(failure.family(), CertFamily::Exclude);
        assert!(failure.detail().contains("disagrees"));
    }

    #[test]
    fn check_graph_accepts_a_uniform_cell_and_rejects_a_sample_chain_masquerade() {
        assert!(check_graph(&graph_proof()).is_ok());
        let sample = ChainCell::Sample(SampleChain::new(0));
        let failure = check_graph_cell(&sample).expect_err("a SampleChain is not a GraphCell (A1)");
        assert_eq!(failure.family(), CertFamily::Graph);
        assert!(failure.detail().contains("SampleChain"));
    }

    #[test]
    fn a_join_without_the_common_section_root_is_rejected() {
        let root = graph_witness(0);
        let first = graph_proof();
        let second = graph_proof();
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
        .expect("the join witness admits");
        assert!(check_join(&join).is_ok());

        let mut shifted = transition;
        shifted[0] = [0.5, 0.75];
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
        .expect("the structurally valid join admits");
        let failure =
            check_join(&broken).expect_err("a transition box without the root is rejected");
        assert_eq!(failure.family(), CertFamily::Join);
        assert!(failure.detail().contains("common-section root"));
    }

    #[test]
    fn a_margin_whose_stored_bound_disagrees_is_rejected() {
        let piece = MarginPiece::from_parts((0.2, 0.4), (0.3, 0.5), 0.2, 0.3);
        let separator = SeparatorWitness::from_parts(graph_proof(), graph_proof(), vec![piece])
            .expect("the separator admits");
        assert!(check_margin(&separator).is_ok());

        let tampered = MarginPiece::from_parts((0.2, 0.4), (0.3, 0.5), 0.9, 0.3);
        let separator = SeparatorWitness::from_parts(graph_proof(), graph_proof(), vec![tampered])
            .expect("the structurally valid separator admits");
        let failure = check_margin(&separator).expect_err("a disagreeing margin is rejected");
        assert_eq!(failure.family(), CertFamily::Margin);
        assert!(failure.detail().contains("disagrees"));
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
    fn a_partition_with_a_boundary_gap_is_rejected() {
        let domain = box_([0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]);
        let closed = PartitionWitness::from_parts(
            domain,
            vec![
                partition_leaf(LeafKind::Graph, 0.0, 0.5),
                partition_leaf(LeafKind::Exclude, 0.5, 1.0),
            ],
        )
        .expect("the closed cover admits");
        assert!(check_partition(&closed).is_ok());

        let gapped = PartitionWitness::from_parts(
            domain,
            vec![
                partition_leaf(LeafKind::Graph, 0.0, 0.4),
                partition_leaf(LeafKind::Exclude, 0.6, 1.0),
            ],
        )
        .expect("the structurally valid cover admits");
        let failure = check_partition(&gapped).expect_err("an almost-everywhere cover is rejected");
        assert_eq!(failure.family(), CertFamily::Partition);
        assert!(failure.detail().contains("boundary gap"));
    }

    #[test]
    fn a_typed_u_leaf_used_as_classified_is_rejected() {
        let domain = box_([0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]);
        let leaf = PartitionLeaf::from_parts(LeafKind::TypedU, domain, true, true, Vec::new());
        let partition = PartitionWitness::from_parts(domain, vec![leaf])
            .expect("the structurally valid partition admits");
        let failure = check_partition(&partition).expect_err("a TypedU leaf cannot be classified");
        assert_eq!(failure.family(), CertFamily::Partition);
        assert!(failure.detail().contains("typed-u"));
    }

    fn exclude_witness(lo: f64, hi: f64) -> NonzeroWitness {
        NonzeroWitness::from_parts(
            NonzeroKind::Bernstein,
            box_([lo, hi], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]),
            vec![(0.2, 0.4)],
            1.0,
            1,
            0.2,
        )
        .expect("the exclusion witness admits")
    }

    #[test]
    fn a_complete_zero_typed_u_partition_emits_and_checks_the_identity() {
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
        .expect("the complete cover admits");
        let certificate =
            CompletenessCertificate::from_parts(partition, vec![exclude_witness(0.4, 1.0)])
                .expect("zero TypedU emits the identity");
        assert_eq!(certificate.record().typed_u_leaves(), 0);
        assert_eq!(certificate.record().exclude_leaves(), 1);
        assert_eq!(certificate.rounding_policy(), "RN+ulp");
        assert!(check_completeness(&certificate).is_ok());
    }

    #[test]
    fn a_partition_with_a_typed_u_leaf_never_emits_completeness() {
        let domain = box_([0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]);
        let partition = PartitionWitness::from_parts(
            domain,
            vec![
                partition_leaf(LeafKind::Graph, 0.0, 0.4),
                partition_leaf(LeafKind::TypedU, 0.4, 1.0),
            ],
        )
        .expect("the partition admits");
        assert!(
            CompletenessCertificate::from_parts(partition, Vec::new()).is_none(),
            "any TypedU leaf forbids the completeness identity"
        );
    }
}
