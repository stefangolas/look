//! CT-202-GRAPH-CORE — the certified interaction graph for multi-solid folds.
//!
//! Build-spec Wave 2 (P19, Theorem 8B of `docs/CONTACT_ATLAS_SPEC.md`). The
//! union fold over `m` operands becomes a sparse decomposition: an interaction
//! graph `G_int = ({0,..,m-1}, E)` with an edge `(i, j)` iff broad phase cannot
//! certify `A_i ∩ A_j = ∅`. An absent edge is a *proof* of pairwise
//! disjointness — not merely a failure to observe an overlap. The connected
//! components are computed by union-find and each component is evaluated as an
//! independent sub-fold; a singleton component requires no Boolean work.
//!
//! This module is pure bookkeeping over the CT-000 contracts and axis-aligned
//! control-hull boxes. It performs no geometry: the conservative may-overlap
//! test is control-hull box separation, and CT-200's BVH accelerates it later
//! without ever weakening it. Fold integration is CT-220.
//!
//! Frozen contracts (packet CT-202-GRAPH-CORE):
//!
//! 1. **Edge semantics**: an absent edge ⇒ certified pairwise disjointness.
//!    Presence of an edge proves nothing. Separation is decided by the
//!    conservative may-overlap test [`may_overlap`].
//! 2. **Operation-specific decomposition, frozen**: union → per-component
//!    sub-folds ([`Decomposition::Union`]); intersection → more than one
//!    certified-disjoint component ⇒ the total intersection is EMPTY
//!    ([`Decomposition::IntersectionEmpty`]); difference `A \ (union B_i)` ⇒
//!    subtractor components certified disjoint from `A` are discarded
//!    ([`Decomposition::Difference::discarded`]). Arbitrary Boolean DAGs do
//!    NOT decompose — [`InteractionGraph::decompose_expr`] refuses them.
//! 3. **Determinism**: components are numbered by their smallest member id;
//!    union-find uses union-by-min; the decomposition output is a canonical
//!    list. Edge and component order are fixed by construction.
//! 4. **Finiteness**: `O(m + |E| α(m))` after the may-overlap relation.

/// An axis-aligned control-hull box.
///
/// The box is the conservative world-space enclosure of one operand's control
/// hull. It is a plain value: the graph never mutates it and never refines it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullBox {
    /// The lower corner.
    pub lo: [f64; 3],
    /// The upper corner.
    pub hi: [f64; 3],
}

impl HullBox {
    /// Builds a hull box, asserting `lo <= hi` per axis in debug builds.
    pub fn new(lo: [f64; 3], hi: [f64; 3]) -> Self {
        debug_assert!(
            lo.iter().zip(hi.iter()).all(|(low, high)| low <= high),
            "hull box corners out of order"
        );
        HullBox { lo, hi }
    }

    /// The box's extent on `axis`.
    pub fn extent(&self, axis: usize) -> f64 {
        self.hi[axis] - self.lo[axis]
    }
}

/// The conservative may-overlap test: `true` unless some axis separates the
/// boxes.
///
/// A strict separation on any axis (`a.hi[k] < b.lo[k]` or `b.hi[k] < a.lo[k]`)
/// is a proof of disjointness and yields `false`. Everything else — genuine
/// overlap, mere face/edge/vertex contact, or a non-finite coordinate whose
/// comparisons are all `false` — is conservatively reported as may-overlap.
/// This is exactly the edge contract: only certified disjointness removes an
/// edge.
pub fn may_overlap(a: &HullBox, b: &HullBox) -> bool {
    !(0..3).any(|axis| a.hi[axis] < b.lo[axis] || b.hi[axis] < a.lo[axis])
}

/// The flat operation a fold performs over operands `0..m`.
///
/// The interface is deliberately flat: a single operation over a flat operand
/// list. There is no variant that can name a nested Boolean DAG, because
/// Theorem 8B is operation-specific and a DAG does not split additively by
/// connected components.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoldOp {
    /// Union of every operand; components are independent sub-folds.
    Union,
    /// Intersection of every operand; more than one component is empty.
    Intersection,
    /// Difference `A \ (union of B_i)`: operand `0` is the base `A`, operands
    /// `1..m` are the subtractors.
    Difference,
}

/// A Boolean expression over the operands.
///
/// Only [`BooleanExpr::Flat`] is decomposable. [`BooleanExpr::Dag`] exists so
/// that an arbitrary Boolean DAG is *representable* and can be explicitly
/// refused at the interface rather than silently mis-decomposed.
#[derive(Debug, Clone, PartialEq)]
pub enum BooleanExpr {
    /// A flat fold over all operands.
    Flat(FoldOp),
    /// An arbitrary Boolean DAG (a Boolean operator with Boolean children).
    Dag {
        /// The operator at the root of the DAG.
        op: BoolOp,
        /// The child expressions.
        children: Vec<BooleanExpr>,
    },
}

/// The Boolean operators a DAG may carry. Only [`FoldOp`] folds decompose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoolOp {
    /// Union.
    Union,
    /// Intersection.
    Intersection,
    /// Difference.
    Difference,
}

/// A refusal from the interaction-graph interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphRefusal {
    /// An arbitrary Boolean DAG was offered. It does not decompose by
    /// connected components and must use only separately proved rewrite rules.
    NonDecomposableDag,
    /// A difference fold named no base operand (`m == 0`).
    MissingBase,
}

/// The canonical decomposition produced for one fold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decomposition {
    /// Union: these components are pairwise disjoint; evaluate each
    /// independently. Components of size one need no Boolean work.
    Union {
        /// The connected components, each sorted ascending, the list sorted by
        /// each component's smallest member.
        components: Vec<Vec<usize>>,
    },
    /// Intersection: every operand lies in one component; evaluate it.
    Intersection {
        /// The single component, sorted ascending.
        component: Vec<usize>,
    },
    /// Intersection: more than one certified-disjoint component exists, so the
    /// total intersection is EMPTY. The certificate is zero with a zero-width
    /// bracket, so this variant carries no volume.
    IntersectionEmpty,
    /// Difference `A \ (union B_i)`: operand `base` minus the union of
    /// `subtractors`, all of which share the base's component. `discarded`
    /// lists the subtractors certified disjoint from `A` (in other components)
    /// that were dropped without work.
    Difference {
        /// The base operand index (`0`).
        base: usize,
        /// The retained subtractors, sorted ascending.
        subtractors: Vec<usize>,
        /// The subtractors certified disjoint from the base, sorted ascending.
        discarded: Vec<usize>,
    },
}

impl Decomposition {
    /// True when the decomposition certifies an empty result.
    pub fn is_empty(&self) -> bool {
        matches!(self, Decomposition::IntersectionEmpty)
    }

    /// The number of components that require Boolean interaction work: a
    /// union/intersection component of size at least two, or one retained
    /// subtractor. Singleton union components are free.
    pub fn boolean_work(&self) -> usize {
        match self {
            Decomposition::Union { components } => {
                components.iter().filter(|c| c.len() >= 2).count()
            }
            Decomposition::Intersection { component } => usize::from(component.len() >= 2),
            Decomposition::IntersectionEmpty => 0,
            Decomposition::Difference { subtractors, .. } => subtractors.len(),
        }
    }
}

/// The certified interaction graph over `m` operands.
///
/// Built once from the operands' control-hull boxes. The may-overlap relation
/// is `O(m^2)` in this core (CT-200's BVH accelerates it later); union-find and
/// component extraction are `O(m + |E| α(m))`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InteractionGraph {
    m: usize,
    edges: Vec<(usize, usize)>,
    components: Vec<Vec<usize>>,
}

impl InteractionGraph {
    /// Builds the interaction graph from the operands' hull boxes.
    ///
    /// Operand `i` is addressed by its position in `hulls`. An edge `(i, j)`
    /// with `i < j` is present iff [`may_overlap`] cannot certify the boxes
    /// disjoint. Edges are canonical and ascending; components are numbered by
    /// their smallest member.
    pub fn build(hulls: &[HullBox]) -> Self {
        let m = hulls.len();
        let mut find = UnionFind::new(m);
        let mut edges = Vec::new();
        for i in 0..m {
            for j in (i + 1)..m {
                if may_overlap(&hulls[i], &hulls[j]) {
                    edges.push((i, j));
                    find.union(i, j);
                }
            }
        }

        // Bucket by root. Union-by-min makes each set's root its smallest
        // member, so iterating roots ascending yields components already
        // ordered by smallest member.
        let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); m];
        for i in 0..m {
            let root = find.find(i);
            buckets[root].push(i);
        }
        let components: Vec<Vec<usize>> = buckets
            .into_iter()
            .filter(|bucket| !bucket.is_empty())
            .collect();

        InteractionGraph {
            m,
            edges,
            components,
        }
    }

    /// The operand count `m`.
    pub fn operand_count(&self) -> usize {
        self.m
    }

    /// The canonical edge list: ascending pairs `(i, j)`, `i < j`.
    pub fn edges(&self) -> &[(usize, usize)] {
        &self.edges
    }

    /// The connected components, each sorted ascending, the list sorted by
    /// each component's smallest member.
    pub fn components(&self) -> &[Vec<usize>] {
        &self.components
    }

    /// The index into [`InteractionGraph::components`] of the component that
    /// contains `operand`.
    ///
    /// # Panics
    ///
    /// Panics when `operand >= m`.
    pub fn component_of(&self, operand: usize) -> usize {
        self.components
            .iter()
            .position(|component| component.contains(&operand))
            .expect("operand index out of range")
    }

    /// The number of components that require Boolean work (size at least two).
    pub fn boolean_component_count(&self) -> usize {
        self.components
            .iter()
            .filter(|component| component.len() >= 2)
            .count()
    }

    /// Decomposes a flat fold per the frozen operation-specific rules.
    ///
    /// Returns [`GraphRefusal::MissingBase`] for a difference fold over no
    /// operands.
    pub fn decompose(&self, op: FoldOp) -> Result<Decomposition, GraphRefusal> {
        match op {
            FoldOp::Union => Ok(Decomposition::Union {
                components: self.components.clone(),
            }),
            FoldOp::Intersection => {
                // The intersection of two certified-disjoint unions is empty.
                // Zero operands is likewise the empty intersection.
                if self.m == 0 || self.components.len() > 1 {
                    Ok(Decomposition::IntersectionEmpty)
                } else {
                    Ok(Decomposition::Intersection {
                        component: self.components[0].clone(),
                    })
                }
            }
            FoldOp::Difference => {
                if self.m == 0 {
                    return Err(GraphRefusal::MissingBase);
                }
                let base_component = self.component_of(0);
                let subtractors: Vec<usize> = self.components[base_component]
                    .iter()
                    .copied()
                    .filter(|&operand| operand != 0)
                    .collect();
                // A subtractor in another component is certified disjoint from
                // the base's component, hence from A: discard it.
                let discarded: Vec<usize> = (1..self.m)
                    .filter(|&operand| self.component_of(operand) != base_component)
                    .collect();
                Ok(Decomposition::Difference {
                    base: 0,
                    subtractors,
                    discarded,
                })
            }
        }
    }

    /// Decomposes a Boolean expression, refusing an arbitrary DAG.
    pub fn decompose_expr(&self, expr: &BooleanExpr) -> Result<Decomposition, GraphRefusal> {
        match expr {
            BooleanExpr::Flat(op) => self.decompose(*op),
            BooleanExpr::Dag { .. } => Err(GraphRefusal::NonDecomposableDag),
        }
    }
}

/// A union-find with union-by-min and path compression.
///
/// Union-by-min makes the root of every set its smallest member, which is what
/// numbers the components by smallest member id (frozen contract 3).
struct UnionFind {
    parent: Vec<usize>,
}

impl UnionFind {
    fn new(n: usize) -> Self {
        UnionFind {
            parent: (0..n).collect(),
        }
    }

    fn find(&mut self, mut node: usize) -> usize {
        let mut root = node;
        while self.parent[root] != root {
            root = self.parent[root];
        }
        while self.parent[node] != root {
            let next = self.parent[node];
            self.parent[node] = root;
            node = next;
        }
        root
    }

    fn union(&mut self, a: usize, b: usize) {
        let root_a = self.find(a);
        let root_b = self.find(b);
        if root_a == root_b {
            return;
        }
        // Union-by-min: the smaller root stays the root.
        if root_a < root_b {
            self.parent[root_b] = root_a;
        } else {
            self.parent[root_a] = root_b;
        }
    }
}
