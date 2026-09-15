//! CT-402A-CHART-COVER — T1: the certified chart cover is finite and total.
//!
//! Build-spec Wave 4, topology tranche. Normative theory:
//! `docs/CONTACT_ATLAS_SPEC.md` §8 (parametric certified graph charts), §9
//! (the finite certified contact atlas — "chart boxes cover the entire zero
//! set and the exclusion boxes cover every point not already covered by a
//! chart box"), and §19 (T1: every zero belongs to at least one certified C1
//! chart; every non-chart leaf is certified C0). The theory gap is
//! `docs/THEORY_GAPS_ADMISSION_CONTACT.md`.
//!
//! # The engine
//!
//! This module is the deterministic subdivision loop that turns the two CT-401
//! local predicates into the finite total cover:
//!
//! * the CT-401a inclusion certificate
//!   ([`certify_chart`](crate::atlas::chart_inclusion::certify_chart)) — a
//!   parameter box CONTAINS a unique contact-curve branch (C1); and
//! * the CT-401b exclusion predicate
//!   ([`exclude_box`](crate::atlas::chart_exclusion::exclude_box)) — a
//!   parameter box contains NO point of the contact curve (C0).
//!
//! The loop starts from the root parameter box supplied by the caller, seeded
//! by a certified contact-curve point (the component seed), and repeatedly
//! removes the LARGEST pending box. A box is TERMINAL iff it
//!
//! 1. **includes** — CT-401a certifies a unique branch through it (C1);
//! 2. **excludes** — CT-401b certifies it free of the contact curve (C0); or
//! 3. **reaches MIN_BOX** — its largest axis width is at or below the
//!    configured floor and neither predicate fired.
//!
//! A non-terminal box is bisected along its longest axis (ties resolve to the
//! lowest coordinate index, the [`FallbackCell::longest_axis`] house
//! convention) into two children that share the split face.
//!
//! # House subdivision convention (deterministic)
//!
//! Pending boxes are ordered by DESCENDING largest-axis width; ties break by
//! ASCENDING coordinate index of the longest axis, then by ASCENDING box id.
//! The root is box `0`; children receive consecutive ids in creation order.
//! The terminal list is emitted in ascending box-id order. With fixed
//! arithmetic and these rules the cover is bit-reproducible.
//!
//! [`FallbackCell::longest_axis`]: crate::atlas::contract::FallbackCell::longest_axis
//!
//! # Termination and the `CoverIncomplete` refusal
//!
//! Termination is by exclusion + inclusion + MIN_BOX refusal — no heuristic
//! early exit and no tolerance. Because a bisection strictly shrinks the
//! largest axis and the root is finite, every branch reaches the MIN_BOX floor
//! after finitely many splits, so the loop is finite and total.
//!
//! A MIN_BOX box that neither includes nor excludes is [`CoverTerminal::Incomplete`]
//! and is surfaced as the typed [`CoverRefusal::CoverIncomplete`]. It is
//! carried out of the loop and returned, NEVER silently dropped — a dropped
//! box is exactly the silent-unsoundness class this packet exists to forbid.
//! On a fixture with known (transversal) topology a MIN_BOX hit is an
//! escalation-worthy event; on an adversarial fixture (for example a genuine
//! tangential contact) it is the honest refusal.
//!
//! # Scope
//!
//! The cover is per-contact-curve-component-seed. Global uniqueness of the
//! reconstructed components is CT-402b (`continuation.rs`), NOT here. This
//! module is additive and inert: it changes no solver behavior and the
//! certified boolean funnel is untouched. Like the other Wave-4 leaves it is
//! deliberately not registered in the frozen CT-000 `mod.rs` (the packet's
//! `write_allow` covers only this leaf and its suite); the suite compiles it
//! through `#[path]`.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use serde::{Deserialize, Serialize};

use crate::atlas::chart_exclusion::exclude_box;
use crate::atlas::chart_inclusion::{ChartCertificate, ContactBox, ContactSystem, certify_chart};

/// A terminal chart-box identifier. Deterministic and caller-visible.
pub type BoxId = u64;

/// The cover configuration: the MIN_BOX floor.
///
/// MIN_BOX is expressed as a maximum axis width: once a box's longest axis is
/// at or below [`CoverConfig::min_width`] it can no longer be bisected on that
/// axis without falling under the floor, so an unresolved box there is
/// terminal. The floor must be positive and finite for the loop to terminate
/// on a finite root.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CoverConfig {
    /// MIN_BOX: the largest-axis width at or below which an unresolved box is
    /// terminal.
    pub min_width: f64,
}

impl CoverConfig {
    /// Builds a cover configuration with the given MIN_BOX floor.
    pub fn new(min_width: f64) -> Self {
        CoverConfig { min_width }
    }
}

/// The terminal state of one cover box.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CoverTerminal {
    /// The box certified a unique contact branch through it: a C1 chart.
    Included(ChartCertificate),
    /// The box is certified free of the contact curve: a C0 exclusion.
    Excluded,
    /// The box reached MIN_BOX without certifying either way: the honest
    /// [`CoverRefusal::CoverIncomplete`].
    Incomplete,
}

/// One terminal box of the cover: its identity, its parameter box, and its
/// terminal state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoverBox {
    /// The deterministic box identifier.
    pub id: BoxId,
    /// The parameter box `X`.
    pub domain: ContactBox,
    /// The terminal state.
    pub terminal: CoverTerminal,
}

impl CoverBox {
    /// Whether the box is a certified C1 chart.
    pub fn is_included(&self) -> bool {
        matches!(self.terminal, CoverTerminal::Included(_))
    }

    /// Whether the box is a certified C0 exclusion.
    pub fn is_excluded(&self) -> bool {
        matches!(self.terminal, CoverTerminal::Excluded)
    }

    /// Whether the box reached MIN_BOX without certifying either way.
    pub fn is_incomplete(&self) -> bool {
        matches!(self.terminal, CoverTerminal::Incomplete)
    }

    /// The Krawczyk certificate of an included box, if it is one.
    pub fn certificate(&self) -> Option<&ChartCertificate> {
        match &self.terminal {
            CoverTerminal::Included(certificate) => Some(certificate),
            _ => None,
        }
    }
}

/// The per-fixture terminal-box counts the packet reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverCounts {
    /// The number of included (C1 chart) terminal boxes.
    pub included: usize,
    /// The number of excluded (C0) terminal boxes.
    pub excluded: usize,
    /// The number of MIN_BOX `CoverIncomplete` terminal boxes.
    pub incomplete: usize,
    /// The total number of terminal boxes.
    pub terminal: usize,
}

/// The typed cover refusal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverRefusal {
    /// At least one MIN_BOX box neither includes nor excludes. The offending
    /// terminal boxes are carried so the caller can escalate them; the refusal
    /// is never a silent drop.
    CoverIncomplete {
        /// The MIN_BOX boxes that could not be certified either way.
        boxes: Vec<CoverBox>,
    },
}

impl CoverRefusal {
    /// The stable machine slug of this refusal.
    pub fn code(&self) -> &'static str {
        "cover_incomplete"
    }
}

/// The finite certified chart cover of the root parameter box.
///
/// `terminal` holds every terminal box of the subdivision, in ascending
/// box-id order. The included boxes are the C1 charts covering the contact
/// curve; the excluded boxes are the C0 zero-free leaves; any incomplete boxes
/// are the [`CoverRefusal::CoverIncomplete`] events.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartCover {
    /// The certified contact-curve component seed the cover is built from.
    pub seed: [f64; 3],
    /// The root parameter box that was covered.
    pub root: ContactBox,
    /// The MIN_BOX floor the cover was built with.
    pub min_width: f64,
    /// The terminal boxes, ascending by box id.
    pub terminal: Vec<CoverBox>,
}

impl ChartCover {
    /// The included (C1 chart) terminal boxes.
    pub fn included(&self) -> impl Iterator<Item = &CoverBox> {
        self.terminal.iter().filter(|b| b.is_included())
    }

    /// The excluded (C0) terminal boxes.
    pub fn excluded(&self) -> impl Iterator<Item = &CoverBox> {
        self.terminal.iter().filter(|b| b.is_excluded())
    }

    /// The MIN_BOX `CoverIncomplete` terminal boxes.
    pub fn incomplete(&self) -> impl Iterator<Item = &CoverBox> {
        self.terminal.iter().filter(|b| b.is_incomplete())
    }

    /// The terminal-box counts.
    pub fn counts(&self) -> CoverCounts {
        let mut counts = CoverCounts {
            included: 0,
            excluded: 0,
            incomplete: 0,
            terminal: self.terminal.len(),
        };
        for b in &self.terminal {
            match b.terminal {
                CoverTerminal::Included(_) => counts.included += 1,
                CoverTerminal::Excluded => counts.excluded += 1,
                CoverTerminal::Incomplete => counts.incomplete += 1,
            }
        }
        counts
    }

    /// Whether the cover is complete: every terminal box is included or
    /// excluded, with no MIN_BOX `CoverIncomplete` event.
    pub fn is_complete(&self) -> bool {
        self.terminal.iter().all(|b| !b.is_incomplete())
    }

    /// The typed refusal of this cover, or `None` when it is complete.
    pub fn refusal(&self) -> Option<CoverRefusal> {
        let boxes: Vec<CoverBox> = self.incomplete().cloned().collect();
        if boxes.is_empty() {
            None
        } else {
            Some(CoverRefusal::CoverIncomplete { boxes })
        }
    }
}

/// Builds the raw terminal partition of `root` (incomplete boxes included).
///
/// This is the deterministic subdivision loop of the packet. It never drops a
/// box: every terminal box, including a MIN_BOX box that neither includes nor
/// excludes, appears in [`ChartCover::terminal`]. Use
/// [`cover_contact_curve`] when the typed refusal is wanted.
pub fn chart_cover(
    system: &impl ContactSystem,
    seed: [f64; 3],
    root: ContactBox,
    config: CoverConfig,
) -> ChartCover {
    // The root is box 0; every later box receives the next consecutive id in
    // creation order. The id order is deterministic because the pop order is.
    let mut next_id: BoxId = 1;
    let mut pending: BinaryHeap<WorkBox> = BinaryHeap::new();
    pending.push(WorkBox {
        id: 0,
        domain: root,
    });

    let mut terminal: Vec<CoverBox> = Vec::new();
    while let Some(work) = pending.pop() {
        // A malformed root (non-finite or unordered) can neither certify nor be
        // bisected; it is the honest incomplete leaf, not a panic.
        if !valid_box(&work.domain) {
            terminal.push(CoverBox {
                id: work.id,
                domain: work.domain,
                terminal: CoverTerminal::Incomplete,
            });
            continue;
        }

        // C0 exclusion first (the cheap sign test): a zero-free box is terminal.
        if exclude_box(system, &work.domain).is_excluded() {
            terminal.push(CoverBox {
                id: work.id,
                domain: work.domain,
                terminal: CoverTerminal::Excluded,
            });
            continue;
        }

        // C1 inclusion: a Krawczyk containment certifies a unique branch. The
        // box center is the Krawczyk seed — the containment, not the seed, is
        // the certificate (the landed CT-402b convention).
        if let Ok(certificate) = certify_chart(system, box_center(&work.domain), work.domain) {
            terminal.push(CoverBox {
                id: work.id,
                domain: work.domain,
                terminal: CoverTerminal::Included(certificate),
            });
            continue;
        }

        // MIN_BOX: the box cannot be split below the floor. Neither predicate
        // fired, so it is the honest CoverIncomplete event.
        if max_width(&work.domain) <= config.min_width || !splittable(&work.domain) {
            terminal.push(CoverBox {
                id: work.id,
                domain: work.domain,
                terminal: CoverTerminal::Incomplete,
            });
            continue;
        }

        // Bisect the longest axis (ties to the lowest coordinate index).
        let axis = longest_axis(&work.domain);
        let lo = work.domain[axis][0];
        let hi = work.domain[axis][1];
        let mid = lo + (hi - lo) * 0.5;
        let mut lower = work.domain;
        lower[axis][1] = mid;
        let mut upper = work.domain;
        upper[axis][0] = mid;
        pending.push(WorkBox {
            id: next_id,
            domain: lower,
        });
        next_id += 1;
        pending.push(WorkBox {
            id: next_id,
            domain: upper,
        });
        next_id += 1;
    }

    terminal.sort_by_key(|b| b.id);
    ChartCover {
        seed,
        root,
        min_width: config.min_width,
        terminal,
    }
}

/// Builds the cover and returns the typed [`CoverRefusal::CoverIncomplete`]
/// when any MIN_BOX box neither includes nor excludes.
pub fn cover_contact_curve(
    system: &impl ContactSystem,
    seed: [f64; 3],
    root: ContactBox,
    config: CoverConfig,
) -> Result<ChartCover, CoverRefusal> {
    let cover = chart_cover(system, seed, root, config);
    match cover.refusal() {
        Some(refusal) => Err(refusal),
        None => Ok(cover),
    }
}

// ---------------------------------------------------------------------------
// Deterministic subdivision bookkeeping.
// ---------------------------------------------------------------------------

/// A pending subdivision box. Ordering is the packet's house convention:
/// descending largest-axis width, then ascending longest-axis index, then
/// ascending box id. A `BinaryHeap` is a max-heap, so the greatest entry pops
/// first.
#[derive(Debug, Clone)]
struct WorkBox {
    id: BoxId,
    domain: ContactBox,
}

impl PartialEq for WorkBox {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for WorkBox {}

impl PartialOrd for WorkBox {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for WorkBox {
    fn cmp(&self, other: &Self) -> Ordering {
        max_width(&self.domain)
            .total_cmp(&max_width(&other.domain))
            .then_with(|| longest_axis(&other.domain).cmp(&longest_axis(&self.domain)))
            .then_with(|| other.id.cmp(&self.id))
    }
}

/// The largest per-axis width of a box.
fn max_width(domain: &ContactBox) -> f64 {
    let mut width = 0.0_f64;
    for axis in domain {
        width = width.max(axis[1] - axis[0]);
    }
    width
}

/// The index of the box's longest axis (ties resolve to the lowest index).
fn longest_axis(domain: &ContactBox) -> usize {
    let mut axis = 0usize;
    let mut best = f64::NEG_INFINITY;
    for (index, interval) in domain.iter().enumerate() {
        let width = interval[1] - interval[0];
        if width > best {
            best = width;
            axis = index;
        }
    }
    axis
}

/// The midpoint of a box, as a convex combination (overflow-safe).
fn box_center(domain: &ContactBox) -> [f64; 3] {
    [
        0.5 * domain[0][0] + 0.5 * domain[0][1],
        0.5 * domain[1][0] + 0.5 * domain[1][1],
        0.5 * domain[2][0] + 0.5 * domain[2][1],
    ]
}

/// Whether a box is finite and ordered on every axis.
fn valid_box(domain: &ContactBox) -> bool {
    domain
        .iter()
        .all(|axis| axis[0].is_finite() && axis[1].is_finite() && axis[0] <= axis[1])
}

/// Whether the longest axis can be bisected strictly between its endpoints.
fn splittable(domain: &ContactBox) -> bool {
    let axis = longest_axis(domain);
    let lo = domain[axis][0];
    let hi = domain[axis][1];
    let mid = lo + (hi - lo) * 0.5;
    lo < mid && mid < hi
}
