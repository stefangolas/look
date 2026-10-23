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

use super::nary::{CertifiedTraceChain, Contacts, PairOutcome};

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
}

impl CertFamily {
    /// Every family in stable reporting order.
    pub const ALL: [Self; 5] = [
        Self::Adjacency,
        Self::EnclosureSanity,
        Self::FootprintConsistency,
        Self::Maximality,
        Self::ExclusionCauses,
    ];

    /// The stable family label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Adjacency => "adjacency",
            Self::EnclosureSanity => "enclosure-sanity",
            Self::FootprintConsistency => "footprint-consistency",
            Self::Maximality => "maximality",
            Self::ExclusionCauses => "exclusion-causes",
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
        IntersectionCover, RegularChart, SingularLeaf, TraceFailure, UniquenessWitness,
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
}
