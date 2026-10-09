//! The S6 coverage frontier (BC-SHIM-1C).
//!
//! A complete material arrangement owns a hierarchy whose regions cover the
//! interaction domains. Each region is either certified excluded, carries a
//! complete supported solution model, or is pending. Splitting replaces a
//! region by a verified covering partition.
//!
//! **Theorem S6.1's hypothesis (no pending leaves) is what R2's coverage
//! hypothesis consumes.** [`CoverageFrontier::is_complete`] returns exactly
//! that hypothesis: the frontier has no `Pending` leaves, so every root point
//! lies in a leaf with a complete terminal description.
#![deny(clippy::unwrap_used)]

use serde::{Deserialize, Serialize};

use crate::LocationBox;

/// A reference to a certificate in the evidence ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CertificateRef(pub u64);

/// A reference to a complete supported solution model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ModelRef(pub u64);

/// A region's coverage state (S6): certified excluded, solved, or pending.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegionState {
    /// Certified to contain no solution, with its certificate.
    Excluded(CertificateRef),
    /// Carries a complete supported solution model.
    Solved(ModelRef),
    /// Not yet accounted for.
    Pending,
}

/// One owned region of the frontier: an id and its interaction-domain box.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Region {
    /// A stable region id (unique within a frontier).
    pub id: u64,
    /// The interaction domain the region owns (parameter or world box).
    pub domain: LocationBox,
    /// The region's coverage state.
    pub state: RegionState,
}

/// A partition was rejected while being verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoverageError {
    /// The partition has no covering children.
    EmptyPartition,
    /// The caller's union check rejected the children for the parent.
    PartitionDoesNotCover(u64),
    /// No pending region with the given id exists.
    UnknownRegion(u64),
}

/// A verified covering partition of one region (S6).
///
/// The union check — that the children cover the parent — is the constructor's
/// obligation, represented by the closure the caller supplies to
/// [`CoveringPartition::verify`]. There is no way to build a partition without
/// passing one.
#[derive(Debug, Clone, PartialEq)]
pub struct CoveringPartition {
    children: Vec<Region>,
}

impl CoveringPartition {
    /// Verify a covering partition of `parent` from `children`.
    ///
    /// `union_check` is the caller's obligation to confirm the union of the
    /// children covers `parent` (and, when it needs it, that they are disjoint
    /// up to overlap equivalences). It is called exactly once with the parent
    /// and the children.
    ///
    /// # Errors
    /// [`CoverageError::EmptyPartition`] when `children` is empty;
    /// [`CoverageError::PartitionDoesNotCover`] when `union_check` returns
    /// false.
    pub fn verify(
        parent: &Region,
        children: Vec<Region>,
        union_check: impl FnOnce(&Region, &[Region]) -> bool,
    ) -> Result<Self, CoverageError> {
        if children.is_empty() {
            return Err(CoverageError::EmptyPartition);
        }
        if union_check(parent, &children) {
            Ok(Self { children })
        } else {
            Err(CoverageError::PartitionDoesNotCover(parent.id))
        }
    }

    /// The verified covering children.
    #[must_use]
    pub fn children(&self) -> &[Region] {
        &self.children
    }

    /// Consume the partition and take its children.
    #[must_use]
    pub fn into_children(self) -> Vec<Region> {
        self.children
    }
}

/// The S6 coverage frontier: a hierarchy of regions, of which the leaves are
/// either pending or terminal (excluded or solved).
///
/// `is_complete()` (no pending leaves) is exactly the hypothesis of Theorem
/// S6.1, and is the coverage hypothesis R2 consumes.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CoverageFrontier {
    pending: Vec<Region>,
    terminal: Vec<Region>,
}

impl CoverageFrontier {
    /// An empty frontier.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a leaf region, routing it to the pending or terminal set by state.
    pub fn insert(&mut self, region: Region) {
        match region.state {
            RegionState::Pending => self.pending.push(region),
            RegionState::Excluded(_) | RegionState::Solved(_) => self.terminal.push(region),
        }
    }

    /// Whether the frontier is complete: it has no pending leaves.
    ///
    /// **This is Theorem S6.1's hypothesis** — a verified partition tree with
    /// complete terminal descriptions and no pending leaves accounts for every
    /// solution in its root domain. R2's coverage hypothesis consumes exactly
    /// this predicate.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.pending.is_empty()
    }

    /// The pending leaves (Theorem S6.1's remaining obligation).
    #[must_use]
    pub fn pending(&self) -> &[Region] {
        &self.pending
    }

    /// The terminal leaves (excluded or solved).
    #[must_use]
    pub fn terminal(&self) -> &[Region] {
        &self.terminal
    }

    /// Replace the pending `region` (by id) by the children of a verified
    /// covering partition.
    ///
    /// # Errors
    /// [`CoverageError::UnknownRegion`] when no pending region has that id.
    pub fn split(
        &mut self,
        region: u64,
        covering_partition: CoveringPartition,
    ) -> Result<(), CoverageError> {
        let index = self
            .pending
            .iter()
            .position(|r| r.id == region)
            .ok_or(CoverageError::UnknownRegion(region))?;
        self.pending.remove(index);
        for child in covering_partition.into_children() {
            self.insert(child);
        }
        Ok(())
    }
}
