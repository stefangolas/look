//! CT-000-ATLAS-CONTRACT-SHIM — the frozen Contact Atlas refusal vocabulary.
//!
//! The spec §26 refusal codes not already carried by the landed marshal
//! ([`crate::marshal`]) are frozen here as [`AtlasRefusal`]. Marshaling these
//! into the landed typed-refusal surface (`Refused` / `Unresolved`) is
//! integration work (CT-100+); this packet fixes only the names and their
//! stable machine slugs, so every later packet names the same cause.
//!
//! `TransversalityUncertified` is an alias of the landed
//! [`LandedBooleanVolumeRefusal`] code (MONO-6 / Theorem 5A): the atlas carries
//! no second source of truth for it.

use serde::{Deserialize, Serialize};

/// The Contact Atlas refusal vocabulary: the spec §26 codes not already in the
/// landed marshal. A `AtlasRefusal` is a named cause, never a bare string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AtlasRefusal {
    /// A candidate pair's coincident support could not be certified either way
    /// (the co-support oracle answered `UnknownPositiveAreaOverlap`).
    CoincidentSupportUncertified,
    /// A path requiring regular contact could not certify its rank /
    /// transversality margin. Alias of the landed
    /// `BooleanVolumeRefusal::TransversalityUncertified`.
    TransversalityUncertified,
    /// A patch's representation is outside the atlas envelope.
    UnsupportedPatchRepresentation,
    /// A required separation certificate was unavailable.
    SeparationCertificateUnavailable,
    /// The trace-topology work budget was exhausted.
    TraceTopologyBudgetExceeded,
    /// A trace chart could not be certified.
    TraceChartUncertified,
    /// A trace adjacency could not be certified.
    TraceAdjacencyUncertified,
    /// A trace did not meet the regularity floor.
    TraceRegularityInsufficient,
    /// The arrangement could not be certified.
    ArrangementUncertified,
    /// A resolved flux value could not be certified.
    ResolvedFluxUncertified,
    /// The refinement budget was exhausted.
    RefinementBudgetExceeded,
    /// The subdivision-depth limit was reached.
    DepthLimitExceeded,
}

impl AtlasRefusal {
    /// Every atlas refusal code, in declaration order.
    pub const ALL: [AtlasRefusal; 12] = [
        AtlasRefusal::CoincidentSupportUncertified,
        AtlasRefusal::TransversalityUncertified,
        AtlasRefusal::UnsupportedPatchRepresentation,
        AtlasRefusal::SeparationCertificateUnavailable,
        AtlasRefusal::TraceTopologyBudgetExceeded,
        AtlasRefusal::TraceChartUncertified,
        AtlasRefusal::TraceAdjacencyUncertified,
        AtlasRefusal::TraceRegularityInsufficient,
        AtlasRefusal::ArrangementUncertified,
        AtlasRefusal::ResolvedFluxUncertified,
        AtlasRefusal::RefinementBudgetExceeded,
        AtlasRefusal::DepthLimitExceeded,
    ];

    /// The stable machine slug of this refusal code.
    pub fn code(self) -> &'static str {
        match self {
            AtlasRefusal::CoincidentSupportUncertified => "coincident_support_uncertified",
            AtlasRefusal::TransversalityUncertified => "transversality_uncertified",
            AtlasRefusal::UnsupportedPatchRepresentation => "unsupported_patch_representation",
            AtlasRefusal::SeparationCertificateUnavailable => "separation_certificate_unavailable",
            AtlasRefusal::TraceTopologyBudgetExceeded => "trace_topology_budget_exceeded",
            AtlasRefusal::TraceChartUncertified => "trace_chart_uncertified",
            AtlasRefusal::TraceAdjacencyUncertified => "trace_adjacency_uncertified",
            AtlasRefusal::TraceRegularityInsufficient => "trace_regularity_insufficient",
            AtlasRefusal::ArrangementUncertified => "arrangement_uncertified",
            AtlasRefusal::ResolvedFluxUncertified => "resolved_flux_uncertified",
            AtlasRefusal::RefinementBudgetExceeded => "refinement_budget_exceeded",
            AtlasRefusal::DepthLimitExceeded => "depth_limit_exceeded",
        }
    }

    /// The refusal code of a stable machine slug, if the slug is known.
    pub fn from_code(code: &str) -> Option<AtlasRefusal> {
        AtlasRefusal::ALL
            .into_iter()
            .find(|refusal| refusal.code() == code)
    }

    /// Whether this refusal is a budget or depth exhaustion.
    pub fn is_budget(self) -> bool {
        matches!(
            self,
            AtlasRefusal::TraceTopologyBudgetExceeded
                | AtlasRefusal::RefinementBudgetExceeded
                | AtlasRefusal::DepthLimitExceeded
        )
    }
}

/// The landed certified-boolean transversality refusal enum, re-exported as the
/// single source of truth for the `TransversalityUncertified` code.
pub use crate::bd_bridge::membership::BooleanVolumeRefusal as LandedBooleanVolumeRefusal;
