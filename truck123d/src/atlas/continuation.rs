//! CT-402B-CONTINUATION-CLOSURE — T2 adjacency and T3 component closure.
//!
//! Build-spec Wave 4, topology tranche. Two obligations over a finite set of
//! terminal chart boxes:
//!
//! * **T2 adjacency** — two terminal chart boxes are adjacent iff their
//!   parameter boxes overlap on a shared face and that overlap contains a
//!   certified branch point. The branch point is certified by the CT-401a
//!   Krawczyk chart certificate: the shared face is handed to
//!   [`certify_chart`](crate::atlas::chart_inclusion::certify_chart) as a chart
//!   domain, and the strict interior containment `K(B) ⊆ interior(B)` proves a
//!   unique contact branch crosses the face. A face that Krawczyk-refuses is
//!   NOT adjacent (the honest negative of pre-made judgement 1).
//! * **T3 component closure** — the adjacency graph's connected components are
//!   closed: every box adjacent to a component is in it, and the component set
//!   covers every included (certified) box.
//!
//! # The synthetic terminal chart box
//!
//! This packet is wave-mode flattened: it consumes SYNTHETIC fixtures, not
//! CT-402a's landed output. [`SyntheticChartBox`] is the local record this
//! packet owns — a parameter box `X ⊂ R^3`, a marching coordinate, and a
//! [`ChartRecord`] (the CT-401a certificate, or the refusal that certifying the
//! box produced). Production substitution and seam composition happen at
//! CT-500.
//!
//! # Refusals
//!
//! A contact that is lower-dimensional (an edge or a single point) is the
//! isolated-event case (CT-406). Point contact between boxes is refused as
//! [`AmbiguousAdjacency`] when the overlap is a certified single contact point:
//! merging components there would silently weld two branches that only touch.
//! A refused (uncertified) box that is attached to the certified cover along a
//! certified face is the same handoff — the figure-eight crossing box.
//!
//! The module is additive and inert: it changes no solver behavior and the
//! certified boolean funnel is untouched. It is deliberately not registered in
//! the frozen CT-000 `mod.rs` (the packet's `write_allow` covers only this leaf
//! and its suite); the suite compiles it through `#[path]`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::atlas::chart_inclusion::{
    ChartCertificate, ChartRefusal, ContactBox, ContactSystem, certify_chart,
};

/// A terminal chart box identifier. Deterministic and caller-assigned.
pub type BoxId = u64;

/// The certificate record of one terminal chart box.
///
/// Exactly the CT-401a outcome: the box either carries a Krawczyk chart
/// certificate or the refusal that certifying it produced. A refused box is
/// not part of the certified cover, but it is still tracked so an uncertified
/// crossing box cannot be silently dropped.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ChartRecord {
    /// The box certified: a unique contact branch crosses its parameter box.
    Certified(ChartCertificate),
    /// The box did not certify.
    Refused(ChartRefusal),
}

/// A terminal chart box: the synthetic record this packet owns.
///
/// `domain` is the parameter box `X`; `marching` is the chart's marching
/// coordinate (`0 = x`, `1 = y`, `2 = t`); `record` is the certificate outcome.
/// For a refused box the marching coordinate is not certified and is stored as
/// `0`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyntheticChartBox {
    /// The deterministic box identifier.
    pub id: BoxId,
    /// The parameter box `X`.
    pub domain: ContactBox,
    /// The marching coordinate: `0 = x`, `1 = y`, `2 = t`.
    pub marching: usize,
    /// The certificate record.
    pub record: ChartRecord,
}

impl SyntheticChartBox {
    /// Builds a box from an explicit record (the caller owns the certificate).
    pub fn new(id: BoxId, domain: ContactBox, marching: usize, record: ChartRecord) -> Self {
        SyntheticChartBox {
            id,
            domain,
            marching,
            record,
        }
    }

    /// Certifies a box around `seed` over `domain` with CT-401a, recording the
    /// certificate or the refusal. The marching coordinate is the certificate's
    /// when certification succeeds.
    pub fn certify(
        system: &impl ContactSystem,
        id: BoxId,
        seed: [f64; 3],
        domain: ContactBox,
    ) -> Self {
        match certify_chart(system, seed, domain) {
            Ok(certificate) => SyntheticChartBox {
                id,
                domain,
                marching: certificate.marching,
                record: ChartRecord::Certified(certificate),
            },
            Err(refusal) => SyntheticChartBox {
                id,
                domain,
                marching: 0,
                record: ChartRecord::Refused(refusal),
            },
        }
    }

    /// Whether this box is part of the certified cover.
    pub fn is_certified(&self) -> bool {
        matches!(self.record, ChartRecord::Certified(_))
    }
}

/// A certified adjacency: the shared face and the Krawczyk certificate that
/// proves a unique contact branch crosses it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdjacencyEdge {
    /// The lower box id of the pair (canonical tie-break).
    pub left: BoxId,
    /// The higher box id of the pair.
    pub right: BoxId,
    /// The shared face (degenerate on its normal axis).
    pub face: ContactBox,
    /// The Krawczyk certificate over the face.
    pub certificate: ChartCertificate,
}

/// A certified lower-dimensional contact between two boxes: the isolated-event
/// case (CT-406). `point` is the contact point.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AmbiguousAdjacency {
    /// The lower box id of the pair.
    pub left: BoxId,
    /// The higher box id of the pair.
    pub right: BoxId,
    /// The certified contact point.
    pub point: [f64; 3],
}

/// The result of one pairwise adjacency test.
#[derive(Debug, Clone, PartialEq)]
pub enum AdjacencyOutcome {
    /// The boxes do not overlap.
    Disjoint,
    /// The boxes overlap, but not along a certified shared face: no edge.
    NotAdjacent,
    /// The boxes share a face with a certified branch point: an edge.
    Adjacent(AdjacencyEdge),
    /// The boxes touch at a certified single point (the isolated-event case).
    Ambiguous(AmbiguousAdjacency),
}

/// One connected component of the adjacency graph.
///
/// `representative` is the minimum member id (pre-made judgement 3), so the
/// component identity is canonical and the component list is deterministic.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Component {
    /// The minimum box id in the component.
    pub representative: BoxId,
    /// The member box ids, ascending.
    pub members: Vec<BoxId>,
}

/// The closed continuation closure: the certified adjacency edges and the
/// union-find components of the included boxes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContinuationClosure {
    /// The connected components, sorted by representative.
    pub components: Vec<Component>,
    /// The certified adjacency edges, in canonical pair order.
    pub edges: Vec<AdjacencyEdge>,
}

impl ContinuationClosure {
    /// The component containing `id`, if any.
    pub fn component_of(&self, id: BoxId) -> Option<&Component> {
        self.components
            .iter()
            .find(|component| component.members.contains(&id))
    }

    /// Whether the closure is closed (T3): every certified box is in exactly
    /// one component, every edge joins two members of one component, and no
    /// certified box outside a component is adjacent to a box inside it.
    pub fn is_closed(&self, system: &impl ContactSystem, boxes: &[SyntheticChartBox]) -> bool {
        let certified: Vec<&SyntheticChartBox> =
            boxes.iter().filter(|b| b.is_certified()).collect();

        // Coverage: every certified box appears in exactly one component.
        for b in &certified {
            let appearances = self
                .components
                .iter()
                .filter(|c| c.members.contains(&b.id))
                .count();
            if appearances != 1 {
                return false;
            }
        }

        // Edges stay inside one component.
        for edge in &self.edges {
            match (self.component_of(edge.left), self.component_of(edge.right)) {
                (Some(left), Some(right)) if left.representative == right.representative => {}
                _ => return false,
            }
        }

        // Closure: no cross-component certified pair is adjacent.
        for (i, a) in certified.iter().enumerate() {
            for b in certified.iter().skip(i + 1) {
                let same = self
                    .component_of(a.id)
                    .zip(self.component_of(b.id))
                    .is_some_and(|(left, right)| left.representative == right.representative);
                if same {
                    continue;
                }
                if let AdjacencyOutcome::Adjacent(_) = adjacency(system, a, b) {
                    return false;
                }
            }
        }
        true
    }
}

/// Tests the pairwise adjacency of two terminal chart boxes (T2).
///
/// The boxes are adjacent iff their parameter boxes overlap on a shared face
/// (exactly one degenerate axis) and the face certifies a Krawczyk branch
/// through [`certify_chart`]. A lower-dimensional overlap that is a certified
/// single contact point is [`AmbiguousAdjacency`]. A shared face that
/// Krawczyk-refuses is [`AdjacencyOutcome::NotAdjacent`].
pub fn adjacency(
    system: &impl ContactSystem,
    a: &SyntheticChartBox,
    b: &SyntheticChartBox,
) -> AdjacencyOutcome {
    let Some(overlap) = overlap_box(&a.domain, &b.domain) else {
        return AdjacencyOutcome::Disjoint;
    };
    let degenerate = degenerate_axes(&overlap);
    let (left, right) = canonical_pair(a.id, b.id);

    match degenerate.len() {
        1 => {
            // A shared face: certify the face as a chart domain. The face
            // midpoint is the seed; the Krawczyk containment — not the seed —
            // is the certificate, so a non-root seed is harmless here.
            let seed = box_center(&overlap);
            match certify_chart(system, seed, overlap) {
                Ok(certificate) => {
                    if a.is_certified() && b.is_certified() {
                        AdjacencyOutcome::Adjacent(AdjacencyEdge {
                            left,
                            right,
                            face: overlap,
                            certificate,
                        })
                    } else if a.is_certified() || b.is_certified() {
                        // An uncertified box attached to the certified cover
                        // along a certified face: the crossing box (CT-406).
                        AdjacencyOutcome::Ambiguous(AmbiguousAdjacency {
                            left,
                            right,
                            point: seed,
                        })
                    } else {
                        AdjacencyOutcome::NotAdjacent
                    }
                }
                Err(_) => AdjacencyOutcome::NotAdjacent,
            }
        }
        3 => {
            // A single point of contact: the isolated-event case. It is
            // ambiguous only when the point is a certified contact point.
            let point = [overlap[0][0], overlap[1][0], overlap[2][0]];
            if contact_at_point(system, point) {
                AdjacencyOutcome::Ambiguous(AmbiguousAdjacency { left, right, point })
            } else {
                AdjacencyOutcome::NotAdjacent
            }
        }
        // An edge contact (two degenerate axes) is not a shared face; a volume
        // overlap (none degenerate) is a cover defect, not an adjacency.
        _ => AdjacencyOutcome::NotAdjacent,
    }
}

/// Computes the closed continuation closure (T2 + T3) over the certified boxes.
///
/// Every pairwise test runs first: an ambiguous pair refuses the whole closure
/// (the CT-406 handoff), certified shared-face pairs become edges, and union-find
/// over the box ids then yields the closed components. The representative is the
/// minimum box id, so the result is deterministic.
pub fn continuation_closure(
    system: &impl ContactSystem,
    boxes: &[SyntheticChartBox],
) -> Result<ContinuationClosure, AmbiguousAdjacency> {
    let mut edges = Vec::new();
    for (i, a) in boxes.iter().enumerate() {
        for b in boxes.iter().skip(i + 1) {
            match adjacency(system, a, b) {
                AdjacencyOutcome::Adjacent(edge) => edges.push(edge),
                AdjacencyOutcome::Ambiguous(ambiguous) => return Err(ambiguous),
                AdjacencyOutcome::Disjoint | AdjacencyOutcome::NotAdjacent => {}
            }
        }
    }

    // Canonical edge order: by the pair's low id, then high id.
    edges.sort_by_key(|edge| (edge.left, edge.right));

    // Union-find over the certified box ids, min-id representative.
    let mut forest = UnionFind::new(boxes.iter().filter(|b| b.is_certified()).map(|b| b.id));
    for edge in &edges {
        forest.union(edge.left, edge.right);
    }

    let mut components: Vec<Component> = Vec::new();
    for id in forest.ids() {
        let root = forest.find(id);
        match components
            .iter_mut()
            .find(|component| component.representative == root)
        {
            Some(component) => component.members.push(id),
            None => components.push(Component {
                representative: root,
                members: vec![id],
            }),
        }
    }
    for component in &mut components {
        component.members.sort_unstable();
    }
    components.sort_by_key(|component| component.representative);

    Ok(ContinuationClosure { components, edges })
}

// ---------------------------------------------------------------------------
// Geometry helpers.
// ---------------------------------------------------------------------------

/// The intersection box of two parameter boxes, or `None` when they are
/// disjoint. Exact endpoint comparisons; no outward rounding is needed because
/// the boxes are axis-aligned closed sets and the endpoints are the same values
/// the callers supplied.
fn overlap_box(a: &ContactBox, b: &ContactBox) -> Option<ContactBox> {
    let mut overlap = [[0.0_f64; 2]; 3];
    for axis in 0..3 {
        let lo = a[axis][0].max(b[axis][0]);
        let hi = a[axis][1].min(b[axis][1]);
        if lo > hi {
            return None;
        }
        overlap[axis] = [lo, hi];
    }
    Some(overlap)
}

/// The axes on which an overlap box is degenerate (zero width).
fn degenerate_axes(overlap: &ContactBox) -> Vec<usize> {
    (0..3)
        .filter(|&axis| overlap[axis][0] == overlap[axis][1])
        .collect()
}

/// The midpoint of a box, as a convex combination (overflow-safe).
fn box_center(domain: &ContactBox) -> [f64; 3] {
    [
        0.5 * domain[0][0] + 0.5 * domain[0][1],
        0.5 * domain[1][0] + 0.5 * domain[1][1],
        0.5 * domain[2][0] + 0.5 * domain[2][1],
    ]
}

/// Whether `point` is a certified contact point: the outward-rounded interval
/// residual over the degenerate point box encloses zero on both equations.
fn contact_at_point(system: &impl ContactSystem, point: [f64; 3]) -> bool {
    let degenerate = [
        [point[0], point[0]],
        [point[1], point[1]],
        [point[2], point[2]],
    ];
    let residual = system.residual_interval(&degenerate);
    residual[0][0] <= 0.0 && 0.0 <= residual[0][1] && residual[1][0] <= 0.0 && 0.0 <= residual[1][1]
}

/// The canonical `(low, high)` id pair.
fn canonical_pair(a: BoxId, b: BoxId) -> (BoxId, BoxId) {
    if a <= b { (a, b) } else { (b, a) }
}

// ---------------------------------------------------------------------------
// Union-find with min-id representative (pre-made judgement 3).
// ---------------------------------------------------------------------------

/// A deterministic union-find over box ids. The root of every set is its
/// minimum member, so the representative is canonical without a separate
/// tie-break pass.
struct UnionFind {
    parent: BTreeMap<BoxId, BoxId>,
}

impl UnionFind {
    /// Builds a forest of singletons over `ids`.
    fn new(ids: impl IntoIterator<Item = BoxId>) -> Self {
        let mut parent = BTreeMap::new();
        for id in ids {
            parent.insert(id, id);
        }
        UnionFind { parent }
    }

    /// The member ids, ascending.
    fn ids(&self) -> Vec<BoxId> {
        self.parent.keys().copied().collect()
    }

    /// The root of `id`'s set, with path compression.
    fn find(&mut self, id: BoxId) -> BoxId {
        let mut root = id;
        while self.parent[&root] != root {
            root = self.parent[&root];
        }
        let mut current = id;
        while self.parent[&current] != root {
            let next = self.parent[&current];
            self.parent.insert(current, root);
            current = next;
        }
        root
    }

    /// Unions the sets of `a` and `b`, keeping the minimum id as the root.
    fn union(&mut self, a: BoxId, b: BoxId) {
        let root_a = self.find(a);
        let root_b = self.find(b);
        if root_a == root_b {
            return;
        }
        let (low, high) = canonical_pair(root_a, root_b);
        self.parent.insert(high, low);
    }
}
