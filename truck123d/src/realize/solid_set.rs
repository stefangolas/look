#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! The minimal multi-solid output representation (RZ-76): a `Compound` row
//! realizes as N independent certified solids.
//!
//! Each member subtree runs the full landed pipeline (R1-R9) on its own through
//! [`super::realize_csg`], so every per-member certificate is exactly the
//! standalone one (I1). Members are kept in recorded tree order (I4). The
//! inter-member relation is deliberately NOT certified here: the set carries
//! the typed [`InterMemberEvidence::Unresolved`] gap so no consumer can mistake
//! the absence of a refusal for a separation proof (I3; the separation
//! certificate belongs to TT-8).

use truck_epistemics::realize::{NodeId, Refusal};
use truck_shapeops::boolean::nary::{LeafBoundary, Realized};

use crate::bd_bridge::InterMemberEvidence;
use crate::csg::Csg;

/// One realized member of a [`SolidSet`]: its normalized subtree identity and
/// the certified solid that subtree produced.
#[derive(Clone, Debug, PartialEq)]
pub struct SolidMember {
    node: NodeId,
    realized: Realized,
}

impl SolidMember {
    fn new(node: NodeId, realized: Realized) -> Self {
        Self { node, realized }
    }

    /// The member subtree's content-addressed identity.
    pub const fn node(&self) -> NodeId {
        self.node
    }

    /// The member's certified realization (bit-identical to realizing the
    /// member subtree standalone).
    pub const fn realized(&self) -> &Realized {
        &self.realized
    }
}

/// The output of a `Compound` row: N independent certified solids in recorded
/// member order plus the explicit inter-member evidence state.
#[derive(Clone, Debug, PartialEq)]
pub struct SolidSet {
    members: Vec<SolidMember>,
    inter_member_evidence: InterMemberEvidence,
}

impl SolidSet {
    fn new(members: Vec<SolidMember>) -> Self {
        Self {
            members,
            inter_member_evidence: InterMemberEvidence::Unresolved,
        }
    }

    /// The realized members, in recorded tree order.
    pub fn members(&self) -> &[SolidMember] {
        &self.members
    }

    /// The number of independent solids in the set.
    pub fn len(&self) -> usize {
        self.members.len()
    }

    /// Whether the set carries no realized member (an empty recorded group).
    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    /// The named inter-member evidence state. It is always
    /// [`InterMemberEvidence::Unresolved`]: separation is TT-8's, never this
    /// representation's implicit claim.
    pub const fn inter_member_evidence(&self) -> InterMemberEvidence {
        self.inter_member_evidence
    }

    /// The set's identity digest. A singleton set answers its one member's
    /// witness unchanged (I2, single-solid rows behave as before); a
    /// multi-member set folds the member witnesses in recorded order, so two
    /// runs are bitwise identical (I4).
    pub fn witness(&self) -> u64 {
        match self.members.as_slice() {
            [] => 0,
            [member] => member.realized.witness(),
            members => {
                let mut witness = 0xcbf2_9ce4_8422_2325u64;
                for member in members {
                    witness ^= member.realized.witness();
                    witness = witness.wrapping_mul(0x0000_0100_0000_01b3u64);
                }
                witness
            }
        }
    }

    /// The assembled boundary of a singleton set; a multi-member set has no
    /// single boundary, so it answers `None` rather than fusing the members.
    pub fn assembled(&self) -> Option<&LeafBoundary> {
        match self.members.as_slice() {
            [member] => member.realized.assembled(),
            [] | [_, _, ..] => None,
        }
    }
}

/// Realizes one normalized subtree as a [`SolidSet`].
///
/// A `Compound` recurses into its recorded members (nested compounds flatten
/// depth-first, preserving script order) and concatenates their sets; every
/// non-compound member runs the full landed pipeline through
/// [`super::realize_csg`]. No Boolean is ever formed across members.
pub(crate) fn realize(csg: &Csg) -> Result<SolidSet, Refusal> {
    match csg {
        Csg::Compound { members, .. } => {
            // Members that share many leaves (one solid cut by several
            // regions) can run R2-R4 once over the union of their leaves.
            let mut flat: Vec<&Csg> = Vec::new();
            flatten_members(members, &mut flat);
            // Opt-in (`LOOK_SHARED_MEMBERS=1`) until the shared pass's R4
            // classification holds on the rows that group (body refuses there
            // after minutes of fallback work, then realizes per member).
            let groups = if std::env::var_os("LOOK_SHARED_MEMBERS").is_none() {
                Vec::new()
            } else {
                shared_groups(&flat)
            };
            let mut shared: std::collections::BTreeMap<usize, Realized> =
                std::collections::BTreeMap::new();
            for group in &groups {
                let group_members: Vec<&Csg> = group.iter().map(|&i| flat[i]).collect();
                if let Some(results) = super::realize_members_shared(&group_members) {
                    for (&index, result) in group.iter().zip(results) {
                        if let Some(realized) = result {
                            shared.insert(index, realized);
                        }
                    }
                }
            }
            // The remaining members are independent: realized on worker
            // threads (`LOOK_MEMBER_THREADS`, default up to 4; 1 = serial),
            // consumed in recorded order; the first refusal in that order
            // is the answer, as in a serial walk.
            // Dispatched largest first (by leaf count), so the longest
            // member does not start last on one thread while the others
            // idle; the results are keyed by member index, so the order
            // never changes them.
            let mut pending: Vec<usize> = (0..flat.len())
                .filter(|index| !shared.contains_key(index))
                .collect();
            pending.sort_by_key(|&index| (std::cmp::Reverse(member_size(flat[index])), index));
            let mut alone: std::collections::BTreeMap<usize, Result<SolidSet, Refusal>> =
                member_map(&pending, |&index| realize(flat[index]))
                    .into_iter()
                    .zip(&pending)
                    .map(|(result, &index)| (index, result))
                    .collect();
            let mut realized = Vec::new();
            for (index, member) in flat.iter().enumerate() {
                match shared.remove(&index) {
                    Some(result) => {
                        realized.push(SolidMember::new(super::node_of_csg(member), result));
                    }
                    None => match alone.remove(&index) {
                        Some(result) => realized.extend(result?.members),
                        None => realized.extend(realize(member)?.members),
                    },
                }
            }
            Ok(SolidSet::new(realized))
        }
        Csg::Leaf { .. } | Csg::Op { .. } => {
            let realized = super::realize_csg(csg)?;
            Ok(SolidSet::new(vec![SolidMember::new(
                super::node_of_csg(csg),
                realized,
            )]))
        }
    }
}

/// Maps `f` over `items` on scoped worker threads, results in item order.
/// A member's size for scheduling: (lofted leaves, leaves). A loft carries
/// a many-face spline net, so it outweighs any count of primitives.
fn member_size(csg: &Csg) -> (usize, usize) {
    match csg {
        Csg::Leaf { recipe, .. } => {
            let lofted = matches!(
                recipe,
                crate::csg::Recipe::Solid(crate::bd_bridge::SolidSpec::Loft { .. })
            );
            (usize::from(lofted), 1)
        }
        Csg::Op { args, .. } => args
            .iter()
            .map(member_size)
            .fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1)),
        Csg::Compound { members, .. } => members
            .iter()
            .map(member_size)
            .fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1)),
    }
}

fn member_map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::env::var("LOOK_MEMBER_THREADS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or_else(|| {
            std::thread::available_parallelism()
                .map(|count| count.get())
                .unwrap_or(1)
                .min(4)
        })
        .max(1);
    if threads == 1 || items.len() < 2 {
        return items.iter().map(&f).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut indexed: Vec<(usize, R)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads.min(items.len()))
            .map(|_| {
                let (next, f) = (&next, &f);
                std::thread::Builder::new()
                    .stack_size(64 * 1024 * 1024)
                    .spawn_scoped(scope, move || {
                        let mut out = Vec::new();
                        loop {
                            let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            let Some(item) = items.get(index) else {
                                break;
                            };
                            let started = std::time::Instant::now();
                            let result = f(item);
                            if std::env::var_os("LOOK_TABLE_TIMING").is_some() {
                                eprintln!(
                                    "MEMBERTIME index={index} ms={:.1} thread={:?}",
                                    started.elapsed().as_secs_f64() * 1e3,
                                    std::thread::current().id()
                                );
                            }
                            out.push((index, result));
                        }
                        out
                    })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| match worker.map(|handle| handle.join()) {
                Ok(Ok(out)) => out,
                Ok(Err(panic)) => std::panic::resume_unwind(panic),
                Err(_) => Vec::new(),
            })
            .collect()
    });
    if indexed.len() != items.len() {
        // a worker could not be spawned: finish serially in order
        let done: std::collections::BTreeSet<usize> = indexed.iter().map(|(i, _)| *i).collect();
        for (index, item) in items.iter().enumerate() {
            if !done.contains(&index) {
                indexed.push((index, f(item)));
            }
        }
    }
    indexed.sort_by_key(|(index, _)| *index);
    indexed.into_iter().map(|(_, result)| result).collect()
}

/// The non-compound members of a compound, depth-first in recorded order.
fn flatten_members<'a>(members: &'a [Csg], out: &mut Vec<&'a Csg>) {
    for member in members {
        match member {
            Csg::Compound { members, .. } => flatten_members(members, out),
            Csg::Leaf { .. } | Csg::Op { .. } => out.push(member),
        }
    }
}

/// Groups of members (indices into `flat`) worth one shared R2-R4 pass: two
/// members join when they share at least `SHARED_MIN` leaf digests; a group
/// whose union exceeds `SHARED_MAX_LEAVES` leaves is not formed (its pass
/// would be larger than the separate ones it replaces).
fn shared_groups(flat: &[&Csg]) -> Vec<Vec<usize>> {
    const SHARED_MIN: usize = 4;
    const SHARED_MAX_LEAVES: usize = 64;
    let digests: Vec<Option<std::collections::BTreeSet<u64>>> = flat
        .iter()
        .map(|member| match member {
            Csg::Op { .. } => super::member_digests(member).map(|d| d.into_iter().collect()),
            Csg::Leaf { .. } | Csg::Compound { .. } => None,
        })
        .collect();
    let mut parent: Vec<usize> = (0..flat.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for a in 0..flat.len() {
        for b in a + 1..flat.len() {
            let (Some(da), Some(db)) = (&digests[a], &digests[b]) else {
                continue;
            };
            if da.intersection(db).count() >= SHARED_MIN {
                let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
                if ra != rb {
                    parent[rb.max(ra)] = rb.min(ra);
                }
            }
        }
    }
    let mut groups: std::collections::BTreeMap<usize, Vec<usize>> =
        std::collections::BTreeMap::new();
    for i in 0..flat.len() {
        let r = root(&mut parent, i);
        groups.entry(r).or_default().push(i);
    }
    groups
        .into_values()
        .filter(|group| {
            group.len() >= 2 && {
                let union: std::collections::BTreeSet<u64> = group
                    .iter()
                    .filter_map(|&i| digests[i].as_ref())
                    .flatten()
                    .copied()
                    .collect();
                union.len() <= SHARED_MAX_LEAVES
            }
        })
        .collect()
}

/// The members of several sets, in order (a group realized member by member).
pub(crate) fn concat(sets: Vec<SolidSet>) -> SolidSet {
    SolidSet::new(sets.into_iter().flat_map(|set| set.members).collect())
}

/// The reflection of every member about the coordinate plane through the
/// origin normal to `axis`: each vertex's `axis` coordinate negated (exact in
/// floating point) and every face loop reversed, so the result is the exact
/// mirror image of the realized members. `None` when a member carries no
/// assembled boundary or the reflected boundary is not admitted.
pub(crate) fn mirrored(set: SolidSet, axis: usize, node: NodeId) -> Option<SolidSet> {
    let mut members = Vec::with_capacity(set.members.len());
    for member in set.members {
        let boundary = member.realized.assembled()?;
        let vertices: Vec<[f64; 3]> = boundary
            .vertices()
            .iter()
            .map(|vertex| {
                let mut vertex = *vertex;
                vertex[axis] = -vertex[axis];
                vertex
            })
            .collect();
        let faces = boundary
            .faces()
            .iter()
            .map(|face| {
                let loop_ = face.loop_();
                let carriers = face.carriers();
                let count = loop_.len();
                // Edge j of the reversed loop runs back along edge n-2-j.
                let reversed: Vec<usize> = loop_.iter().rev().copied().collect();
                let reversed_carriers = (0..count)
                    .map(|j| carriers[(count + count - 2 - j) % count])
                    .collect();
                (reversed, reversed_carriers)
            })
            .collect();
        let reflected = LeafBoundary::from_parts(vertices, faces)?;
        let realized = Realized::from_assembly(
            member.realized.witness() ^ (0x9e37_79b9_7f4a_7c15_u64.wrapping_mul(axis as u64 + 1)),
            reflected,
            member.realized.provenance().to_vec(),
        );
        members.push(SolidMember::new(node, realized));
    }
    Some(SolidSet::new(members))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bd_bridge::{PartSpec, SolidSpec, TreeNode};
    use crate::csg;
    use crate::realize::{Stage, realize_solid_set, realize_tree};

    fn box_at(x: f64) -> TreeNode {
        TreeNode::Part {
            part: PartSpec {
                solid: SolidSpec::Box {
                    length: 1.0,
                    width: 1.0,
                    height: 1.0,
                },
                x,
                y: 0.0,
                z: 0.0,
                rz: 0.0,
                rotation: None,
                mirror: None,
                label: None,
                color: None,
            },
        }
    }

    fn group(children: Vec<TreeNode>) -> TreeNode {
        TreeNode::Group {
            group: children,
            label: None,
            color: None,
        }
    }

    /// I1: every member's Realized is bit-identical to realizing that member's
    /// subtree standalone. The SolidSet path is pure plumbing.
    #[test]
    fn compound_members_are_bit_identical_to_standalone_realization() {
        let tree = group(vec![box_at(0.0), box_at(3.0)]);
        let csg = csg::normalize_tree(&tree).expect("the two-member tree normalizes");
        let members = match &csg {
            Csg::Compound { members, .. } => members,
            Csg::Leaf { .. } | Csg::Op { .. } => panic!("a group normalizes to a Compound"),
        };
        assert_eq!(
            members.len(),
            2,
            "both recorded members survive normalization"
        );

        let set = realize_solid_set(&csg).expect("both analytic members construct");
        assert_eq!(set.len(), 2, "the set carries one solid per member");
        assert_eq!(
            set.inter_member_evidence(),
            InterMemberEvidence::Unresolved,
            "the inter-member gap is always named"
        );

        for (member, standalone_csg) in set.members().iter().zip(members) {
            let standalone = crate::realize::realize_csg(standalone_csg)
                .expect("the member constructs standalone");
            assert_eq!(
                member.node(),
                crate::realize::node_of_csg(standalone_csg),
                "the member keeps its normalized subtree identity"
            );
            assert_eq!(
                member.realized(),
                &standalone,
                "the member's Realized must be the standalone one (I1)"
            );
        }
    }

    /// I2: a single-solid row is unchanged. The singleton set delegates its
    /// witness and assembled boundary to the member's Realized, and the
    /// normalized tree entry keeps the same witness.
    #[test]
    fn singleton_sets_preserve_the_single_solid_result() {
        let tree = box_at(0.0);
        let csg = csg::normalize_tree(&tree).expect("the analytic box normalizes");
        let standalone = crate::realize::realize_csg(&csg).expect("the box constructs");
        let set = realize_tree(&tree).expect("the box constructs through the tree entry");
        assert_eq!(set.len(), 1, "a leaf row is a singleton set");
        assert_eq!(
            set.witness(),
            standalone.witness(),
            "the singleton witness is the standalone witness"
        );
        assert_eq!(
            set.assembled().is_some(),
            standalone.assembled().is_some(),
            "the singleton boundary is the standalone boundary"
        );
    }

    /// I4: members are emitted in recorded tree order and two runs are bitwise
    /// identical.
    #[test]
    fn member_order_is_recorded_and_deterministic() {
        let tree = group(vec![box_at(0.0), box_at(2.0), box_at(4.0)]);
        let csg = csg::normalize_tree(&tree).expect("the three-member tree normalizes");
        let first = realize_solid_set(&csg).expect("the members construct");
        let second = realize_solid_set(&csg).expect("the second run constructs");
        assert_eq!(first, second, "two runs are bitwise identical (I4)");

        let recorded: Vec<[u8; 32]> = match &csg {
            Csg::Compound { members, .. } => members
                .iter()
                .map(|member| *crate::realize::node_of_csg(member).bytes())
                .collect(),
            Csg::Leaf { .. } | Csg::Op { .. } => panic!("a group normalizes to a Compound"),
        };
        let emitted: Vec<[u8; 32]> = first
            .members()
            .iter()
            .map(|member| *member.node().bytes())
            .collect();
        assert_eq!(
            emitted, recorded,
            "members are emitted in recorded tree order (I4)"
        );
    }

    /// L4: track_rod_left is past the R0 Compound refusal. Whatever its real
    /// frontier is now is the finding; a new downstream refusal is success.
    #[test]
    fn track_rod_left_is_past_the_r0_compound_refusal() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("corpus")
            .join("ttc")
            .join("trees")
            .join("f1")
            .join("fixtures")
            .join("track_rod_left.json");
        let text = std::fs::read_to_string(&path).expect("the track_rod_left fixture is readable");
        let tree: TreeNode =
            serde_json::from_str(&text).expect("the recorded track_rod_left tree parses");
        match realize_tree(&tree) {
            Ok(set) => {
                assert_eq!(set.len(), 5, "the recorded top group has five members");
                assert!(
                    !set.is_empty(),
                    "a successful set carries at least one realized solid"
                );
                eprintln!("track_rod_left frontier: realized {} members", set.len());
            }
            Err(refusal) => {
                assert_ne!(
                    refusal.stage(),
                    Stage::R0,
                    "the Compound row must be past R0 (the R0 mask is off)"
                );
                eprintln!(
                    "track_rod_left frontier: {} ({})",
                    refusal.stage().id(),
                    refusal
                        .evidence()
                        .residual
                        .as_deref()
                        .unwrap_or("<no residual>")
                );
            }
        }
    }
}
