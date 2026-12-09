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
use crate::glb_emit::SrgbColor;

/// One realized member of a [`SolidSet`]: its normalized subtree identity,
/// the certified solid that subtree produced, and optional client display
/// metadata (`label`, `color`) propagated constitutively from the authoring tree.
#[derive(Clone, Debug, PartialEq)]
pub struct SolidMember {
    node: NodeId,
    realized: Realized,
    label: Option<String>,
    color: Option<SrgbColor>,
}

impl SolidMember {
    fn new(node: NodeId, realized: Realized) -> Self {
        Self {
            node,
            realized,
            label: None,
            color: None,
        }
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

    /// Optional client-authored label propagated from the construction tree.
    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    /// Optional client-authored sRGB color propagated from the construction tree.
    pub const fn color(&self) -> Option<SrgbColor> {
        self.color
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

    /// Attaches constitutive client display metadata (`label`, `color`) to
    /// each realized member in recorded tree order. Pure display metadata:
    /// never influences geometry, classification, or witnesses.
    pub(crate) fn attach_member_metadata(
        &mut self,
        metadata: &[(Option<String>, Option<SrgbColor>)],
    ) {
        for (member, (label, color)) in self.members.iter_mut().zip(metadata.iter()) {
            if let Some(l) = label {
                member.label = Some(l.clone());
            }
            if let Some(c) = color {
                member.color = Some(*c);
            }
        }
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
            // Detect exact coordinate-plane mirror and pure-translation clones
            // among pending members: realize each representative once on worker
            // threads, then derive its clones by exact boundary transformation.
            let (reps, clones) = find_symmetry_clones(&flat, &pending);
            let mut alone: std::collections::BTreeMap<usize, Result<SolidSet, Refusal>> =
                member_map(&reps, |&index| realize(flat[index]))
                    .into_iter()
                    .zip(&reps)
                    .map(|(result, &index)| (index, result))
                    .collect();
            let mut fallback_clones: Vec<usize> = Vec::new();
            for (member_idx, rep_idx, op) in clones {
                let derived = alone.get(&rep_idx).and_then(|res| {
                    let set = res.as_ref().ok()?;
                    if set.members().len() != 1 {
                        return None;
                    }
                    let rep_realized = set.members()[0].realized();
                    let transformed = transform_realized(rep_realized, op)?;
                    Some(SolidSet::new(vec![SolidMember::new(
                        super::node_of_csg(flat[member_idx]),
                        transformed,
                    )]))
                });
                match derived {
                    Some(set) => {
                        alone.insert(member_idx, Ok(set));
                    }
                    None => fallback_clones.push(member_idx),
                }
            }
            if !fallback_clones.is_empty() {
                for (result, &index) in member_map(&fallback_clones, |&index| realize(flat[index]))
                    .into_iter()
                    .zip(&fallback_clones)
                {
                    alone.insert(index, result);
                }
            }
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
    let mat_ctx = super::materialize::current_ctx();
    // The construction policy is thread-local: each worker decides under the
    // caller's policy, not the default.
    let policy = truck_epistemics::Policy::default_construction();
    let mut indexed: Vec<(usize, R)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads.min(items.len()))
            .map(|_| {
                let (next, f, mat_ctx, policy) = (&next, &f, mat_ctx.clone(), policy.clone());
                std::thread::Builder::new()
                    .stack_size(64 * 1024 * 1024)
                    .spawn_scoped(scope, move || {
                        truck_epistemics::with_construction_policy(policy, || {
                            super::materialize::with_ctx(mat_ctx, || {
                                let mut out = Vec::new();
                                loop {
                                    let index =
                                        next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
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

/// The reflection of every member about the coordinate plane through the
/// origin normal to `axis`: each vertex's `axis` coordinate negated (exact in
/// floating point) and every face loop reversed, so the result is the exact
/// mirror image of the realized members. `None` when a member carries no
/// assembled boundary or the reflected boundary is not admitted.
pub(crate) fn mirrored(set: SolidSet, axis: usize, node: NodeId) -> Option<SolidSet> {
    let mut members = Vec::with_capacity(set.members.len());
    for member in set.members {
        let realized = transform_realized(&member.realized, SymmetryOp::mirror(axis))?;
        members.push(SolidMember {
            node,
            realized,
            ..member
        });
    }
    Some(SolidSet::new(members))
}

/// Every member moved by `shift`, with its exact facts. `None` when a member
/// carries no assembled boundary.
pub(crate) fn translated(set: SolidSet, shift: [f64; 3]) -> Option<SolidSet> {
    let mut members = Vec::with_capacity(set.members.len());
    for member in set.members {
        let realized = transform_realized(&member.realized, SymmetryOp::translate(shift))?;
        members.push(SolidMember { realized, ..member });
    }
    Some(SolidSet::new(members))
}

/// Reflects a single realized solid about the coordinate plane normal to `axis`
/// and wraps it as a [`SolidMember`] with `node`.
pub(crate) fn mirrored_member(
    realized: &Realized,
    axis: usize,
    node: NodeId,
) -> Option<SolidMember> {
    let transformed = transform_realized(realized, SymmetryOp::mirror(axis))?;
    Some(SolidMember::new(node, transformed))
}

/// Builds a [`SolidSet`] from an already-ordered list of [`SolidMember`]s.
pub(crate) fn from_members(members: Vec<SolidMember>) -> SolidSet {
    SolidSet::new(members)
}

/// Orthogonal rigid/improper isometry `p' = mat * p + trans` (`det(mat) = ±1`).
/// Preserves an axis-signed fast path (`axis_signed = Some(signs)`) so identity,
/// pure translations, coordinate-plane mirrors, and 180-degree axis rotations
/// execute bit-identically, while also supporting arbitrary 3D rotations.
#[derive(Clone, Copy, Debug)]
struct SymmetryOp {
    mat: [[f64; 3]; 3],
    trans: [f64; 3],
    axis_signed: Option<[f64; 3]>,
    improper: bool,
}

impl SymmetryOp {
    const fn identity() -> Self {
        Self {
            mat: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            trans: [0.0, 0.0, 0.0],
            axis_signed: Some([1.0, 1.0, 1.0]),
            improper: false,
        }
    }

    fn from_signs(signs: [f64; 3], trans: [f64; 3]) -> Self {
        Self {
            mat: [
                [signs[0], 0.0, 0.0],
                [0.0, signs[1], 0.0],
                [0.0, 0.0, signs[2]],
            ],
            trans,
            axis_signed: Some(signs),
            improper: signs[0] * signs[1] * signs[2] < 0.0,
        }
    }

    fn rigid(mat: [[f64; 3]; 3], trans: [f64; 3], improper: bool) -> Self {
        Self {
            mat,
            trans,
            axis_signed: None,
            improper,
        }
    }

    fn mirror(axis: usize) -> Self {
        let mut signs = [1.0, 1.0, 1.0];
        signs[axis] = -1.0;
        Self::from_signs(signs, [0.0, 0.0, 0.0])
    }

    const fn translate(d: [f64; 3]) -> Self {
        Self {
            mat: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            trans: d,
            axis_signed: Some([1.0, 1.0, 1.0]),
            improper: false,
        }
    }

    fn is_identity(self) -> bool {
        self.axis_signed == Some([1.0, 1.0, 1.0]) && self.trans == [0.0, 0.0, 0.0]
    }

    fn is_improper(self) -> bool {
        self.improper
    }

    fn is_pure_translation(self) -> bool {
        self.axis_signed == Some([1.0, 1.0, 1.0])
    }

    fn is_axis_signed(self) -> bool {
        self.axis_signed.is_some()
    }

    fn pure_mirror_axis(self) -> Option<usize> {
        if self.trans != [0.0, 0.0, 0.0] {
            return None;
        }
        match self.axis_signed? {
            [-1.0, 1.0, 1.0] => Some(0),
            [1.0, -1.0, 1.0] => Some(1),
            [1.0, 1.0, -1.0] => Some(2),
            _ => None,
        }
    }
}

fn transform_point(p: [f64; 3], op: SymmetryOp) -> [f64; 3] {
    if let Some(signs) = op.axis_signed {
        let mut out = [0.0; 3];
        for k in 0..3 {
            out[k] = if op.trans[k] == 0.0 {
                if signs[k] > 0.0 { p[k] } else { -p[k] }
            } else if signs[k] > 0.0 {
                p[k] + op.trans[k]
            } else {
                -p[k] + op.trans[k]
            };
        }
        return out;
    }
    [
        op.mat[0][0] * p[0] + op.mat[0][1] * p[1] + op.mat[0][2] * p[2] + op.trans[0],
        op.mat[1][0] * p[0] + op.mat[1][1] * p[1] + op.mat[1][2] * p[2] + op.trans[1],
        op.mat[2][0] * p[0] + op.mat[2][1] * p[1] + op.mat[2][2] * p[2] + op.trans[2],
    ]
}

/// A face's carrier projection moved by `op`: a planar frame's origin and
/// axes are transformed, its axes swapped under a reflection so the frame
/// keeps the face's orientation; a span in carrier uv is unchanged.
fn transform_projection(
    proj: truck_shapeops::boolean::nary::CarrierProjection,
    op: SymmetryOp,
) -> truck_shapeops::boolean::nary::CarrierProjection {
    use truck_shapeops::boolean::nary::CarrierProjection;
    match proj {
        CarrierProjection::PlanarFrame { origin, e1, e2 } => {
            let o = transform_point(origin, op);
            let (mut e1, mut e2) = (transform_dir(e1, op), transform_dir(e2, op));
            if op.is_improper() {
                std::mem::swap(&mut e1, &mut e2);
            }
            CarrierProjection::PlanarFrame { origin: o, e1, e2 }
        }
        span => span,
    }
}

fn transform_dir(v: [f64; 3], op: SymmetryOp) -> [f64; 3] {
    if let Some(signs) = op.axis_signed {
        return [signs[0] * v[0], signs[1] * v[1], signs[2] * v[2]];
    }
    [
        op.mat[0][0] * v[0] + op.mat[0][1] * v[1] + op.mat[0][2] * v[2],
        op.mat[1][0] * v[0] + op.mat[1][1] * v[1] + op.mat[1][2] * v[2],
        op.mat[2][0] * v[0] + op.mat[2][1] * v[1] + op.mat[2][2] * v[2],
    ]
}

fn transform_net(
    net: &truck_shapeops::boolean::nary::RationalNet,
    op: SymmetryOp,
) -> Option<truck_shapeops::boolean::nary::RationalNet> {
    let mapped = net.map_points(|p| transform_point(p, op))?;
    if op.is_improper() {
        mapped.reversed_loop(false)
    } else {
        Some(mapped)
    }
}

fn transform_face_carrier(
    carrier: &truck_shapeops::boolean::result_table::FaceCarrier,
    op: SymmetryOp,
) -> Option<truck_shapeops::boolean::result_table::FaceCarrier> {
    use truck_shapeops::boolean::result_table::FaceCarrier;
    Some(match carrier {
        FaceCarrier::Plane {
            origin,
            normal,
            u_axis,
            v_axis,
        } => {
            let (mut u, mut v) = (transform_dir(*u_axis, op), transform_dir(*v_axis, op));
            if op.is_improper() {
                std::mem::swap(&mut u, &mut v);
            }
            FaceCarrier::Plane {
                origin: transform_point(*origin, op),
                normal: transform_dir(*normal, op),
                u_axis: u,
                v_axis: v,
            }
        }
        FaceCarrier::Cylinder {
            origin,
            axis,
            radius,
            outward_radial,
            net,
        } => FaceCarrier::Cylinder {
            origin: transform_point(*origin, op),
            axis: transform_dir(*axis, op),
            radius: *radius,
            outward_radial: *outward_radial,
            net: match net {
                Some(n) => Some(transform_net(n, op)?),
                None => None,
            },
        },
        FaceCarrier::Cone {
            apex,
            axis,
            half_angle,
            outward_radial,
            net,
        } => FaceCarrier::Cone {
            apex: transform_point(*apex, op),
            axis: transform_dir(*axis, op),
            half_angle: *half_angle,
            outward_radial: *outward_radial,
            net: match net {
                Some(n) => Some(transform_net(n, op)?),
                None => None,
            },
        },
        FaceCarrier::Sphere {
            center,
            radius,
            outward_radial,
            net,
        } => FaceCarrier::Sphere {
            center: transform_point(*center, op),
            radius: *radius,
            outward_radial: *outward_radial,
            net: match net {
                Some(n) => Some(transform_net(n, op)?),
                None => None,
            },
        },
        FaceCarrier::Torus {
            center,
            axis,
            major_radius,
            minor_radius,
            outward_radial,
            net,
        } => FaceCarrier::Torus {
            center: transform_point(*center, op),
            axis: transform_dir(*axis, op),
            major_radius: *major_radius,
            minor_radius: *minor_radius,
            outward_radial: *outward_radial,
            net: match net {
                Some(n) => Some(transform_net(n, op)?),
                None => None,
            },
        },
        FaceCarrier::Rational { net } => FaceCarrier::Rational {
            net: transform_net(net, op)?,
        },
        FaceCarrier::Faceted => FaceCarrier::Faceted,
    })
}

fn transform_ready_result_table(
    table: &truck_shapeops::boolean::result_table::ResultTable,
    op: SymmetryOp,
) -> Option<truck_shapeops::boolean::result_table::ResultTable> {
    use std::collections::BTreeSet;
    use truck_shapeops::boolean::result_table::FacePatchSpec;

    let new_vertices: Vec<[f64; 3]> = table
        .vertices()
        .iter()
        .map(|v| transform_point(v.point, op))
        .collect();
    let improper = op.is_improper();
    let mut removed = BTreeSet::new();
    let mut new_faces = Vec::with_capacity(table.faces().len());
    for (fi, face) in table.faces().iter().enumerate() {
        removed.insert(fi);
        let carrier = transform_face_carrier(&face.carrier, op)?;
        let outer = if improper {
            face.outer.iter().rev().copied().collect()
        } else {
            face.outer.clone()
        };
        let holes = if improper {
            face.holes
                .iter()
                .map(|h| h.iter().rev().copied().collect())
                .collect()
        } else {
            face.holes.clone()
        };
        new_faces.push(FacePatchSpec {
            id: face.id,
            group_id: face.group_id,
            carrier,
            outer,
            holes,
            provenance: face.provenance,
        });
    }
    table.replace_faces(new_vertices, &removed, new_faces).ok()
}

fn symmetry_mix(op: SymmetryOp) -> u64 {
    if let Some(axis) = op.pure_mirror_axis() {
        0x9e37_79b9_7f4a_7c15_u64.wrapping_mul(axis as u64 + 1)
    } else if op.is_pure_translation() {
        let mut h = 0x517c_c1b7_2722_0a95_u64;
        for c in op.trans {
            h ^= c.to_bits();
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    } else if let Some(signs) = op.axis_signed {
        let mut h = 0x6c62_272e_07bb_0142_u64;
        for s in signs {
            h ^= s.to_bits();
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        for c in op.trans {
            h ^= c.to_bits();
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    } else {
        let mut h = 0x7b5a_1d29_4f0c_83e7_u64;
        for row in op.mat {
            for c in row {
                h ^= c.to_bits();
                h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        for c in op.trans {
            h ^= c.to_bits();
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }
}

fn transform_realized(realized: &Realized, op: SymmetryOp) -> Option<Realized> {
    if op.is_identity() {
        return Some(realized.clone());
    }
    let mix = symmetry_mix(op);
    let source_hints = realized.source_hints();
    // Ready ResultTables (e.g. BlendRewrite / ShellRewrite) may hold analytic
    // carriers with `net: None` (such as ShellRewrite cylinders/spheres/cones/tori);
    // transforming the ResultTable directly preserves every carrier without
    // falling back to `FaceCarrier::Faceted`.
    if source_hints.is_none()
        && let Some(ready_table) = realized.result_table()
        && let Some(transformed_table) = transform_ready_result_table(ready_table, op)
    {
        let prov: Vec<truck_shapeops::boolean::nary::FaceProvenance> = transformed_table
            .faces()
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                f.provenance.map(|p| {
                    truck_shapeops::boolean::nary::FaceProvenance::new(
                        i as u32,
                        p.source_leaf(),
                        p.source_face(),
                    )
                })
            })
            .collect();
        let boundary = transformed_table.boundary().clone();
        return Some(
            Realized::from_assembly(realized.witness() ^ mix, boundary, prov)
                .with_result_table(transformed_table)
                .with_construction_grade(realized.construction_grade())
                .with_residuals(realized.residuals().to_vec()),
        );
    }
    let boundary = realized.assembled()?;
    let vertices: Vec<[f64; 3]> = boundary
        .vertices()
        .iter()
        .map(|&v| transform_point(v, op))
        .collect();
    let improper = op.is_improper();
    // The result table of a transformed solid is built from the source's
    // per-face hints (exact nets and planar frames that the assembled faces
    // do not carry themselves), moved by the same transform, so the
    // transformed solid keeps exact facts.
    let table = if source_hints.is_some() {
        None
    } else {
        realized.result_table()
    };
    let has_table = source_hints.is_some() || table.is_some();
    let mut hints = Vec::with_capacity(boundary.faces().len());
    let mut faces = Vec::with_capacity(boundary.faces().len());
    for (fi, face) in boundary.faces().iter().enumerate() {
        let (net, proj, leaf_witness) = match source_hints.and_then(|h| h.get(fi)) {
            Some(hint) => (hint.net.as_ref(), hint.proj, hint.leaf_witness),
            None => (
                match face.net() {
                    Some(_) => None,
                    None => table
                        .and_then(|t| t.faces().get(fi))
                        .and_then(|f| f.carrier.rational_net()),
                },
                None,
                0,
            ),
        };
        let net = match net {
            Some(net) => Some(transform_net(net, op)?),
            None => None,
        };
        hints.push(truck_shapeops::boolean::result_table::SourceFaceHint {
            leaf_witness,
            net,
            proj: proj.map(|proj| transform_projection(proj, op)),
        });
        let loop_ = face.loop_();
        let carriers = face.carriers();
        let net = match face.net() {
            Some(net) => Some(transform_net(net, op)?),
            None => None,
        };
        if improper {
            let reversed: Vec<usize> = loop_.iter().rev().copied().collect();
            let reversed_carriers = super::leaf::reversed_edge_labels(carriers);
            let mut holes = Vec::with_capacity(face.holes().len());
            let mut hole_carriers = Vec::with_capacity(face.hole_carriers().len());
            for (hole, hc) in face.holes().iter().zip(face.hole_carriers().iter()) {
                holes.push(hole.iter().rev().copied().collect());
                hole_carriers.push(super::leaf::reversed_edge_labels(hc));
            }
            let hole_uvs: Vec<Vec<[f64; 2]>> = face
                .hole_uvs()
                .iter()
                .map(|huv| huv.iter().rev().copied().collect())
                .collect();
            faces.push(truck_shapeops::boolean::nary::LeafFaceInput {
                loop_: reversed,
                carriers: reversed_carriers,
                holes,
                hole_carriers,
                net,
                outer_uv: face.outer_uv().iter().rev().copied().collect(),
                hole_uvs,
                carrier_id: face.carrier_id(),
                span_uv_domain: face
                    .span_uv_domain()
                    .map(|proj| transform_projection(proj, op)),
            });
        } else {
            faces.push(truck_shapeops::boolean::nary::LeafFaceInput {
                loop_: loop_.to_vec(),
                carriers: carriers.to_vec(),
                holes: face.holes().to_vec(),
                hole_carriers: face.hole_carriers().to_vec(),
                net,
                outer_uv: face.outer_uv().to_vec(),
                hole_uvs: face.hole_uvs().to_vec(),
                carrier_id: face.carrier_id(),
                span_uv_domain: face
                    .span_uv_domain()
                    .map(|proj| transform_projection(proj, op)),
            });
        }
    }
    let transformed = LeafBoundary::from_face_inputs(vertices, faces)?;
    let placed = Realized::from_assembly(
        realized.witness() ^ mix,
        transformed,
        realized.provenance().to_vec(),
    )
    .with_construction_grade(realized.construction_grade())
    .with_residuals(realized.residuals().to_vec());
    Some(if has_table {
        placed.with_lazy_result_table(hints)
    } else {
        placed
    })
}

fn boundary_bbox(boundary: &LeafBoundary) -> Option<[[f64; 3]; 2]> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for &p in boundary.vertices() {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    lo[0].is_finite().then_some([lo, hi])
}

fn leaves_bbox(leaves: &[truck_shapeops::boolean::nary::LeafSolid]) -> Option<[[f64; 3]; 2]> {
    let mut out: Option<[[f64; 3]; 2]> = None;
    for leaf in leaves {
        let [lo, hi] = boundary_bbox(leaf.boundary())?;
        out = Some(match out {
            None => [lo, hi],
            Some([a, b]) => [
                [a[0].min(lo[0]), a[1].min(lo[1]), a[2].min(lo[2])],
                [b[0].max(hi[0]), b[1].max(hi[1]), b[2].max(hi[2])],
            ],
        });
    }
    out
}

fn transform_bbox(bb: [[f64; 3]; 2], op: SymmetryOp) -> [[f64; 3]; 2] {
    if let Some(signs) = op.axis_signed {
        let mut lo = [0.0; 3];
        let mut hi = [0.0; 3];
        for k in 0..3 {
            if signs[k] > 0.0 {
                lo[k] = bb[0][k] + op.trans[k];
                hi[k] = bb[1][k] + op.trans[k];
            } else {
                lo[k] = -bb[1][k] + op.trans[k];
                hi[k] = -bb[0][k] + op.trans[k];
            }
        }
        return [lo, hi];
    }
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for ix in 0..2 {
        for iy in 0..2 {
            for iz in 0..2 {
                let p = transform_point([bb[ix][0], bb[iy][1], bb[iz][2]], op);
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        }
    }
    [lo, hi]
}

fn bbox_extents_close(a: [[f64; 3]; 2], b: [[f64; 3]; 2]) -> bool {
    let scale = 1.0
        + a.iter()
            .chain(b.iter())
            .flatten()
            .fold(0.0_f64, |acc, v| acc.max(v.abs()));
    let tol = 2.0e-9 * scale;
    (0..3).all(|k| ((a[1][k] - a[0][k]) - (b[1][k] - b[0][k])).abs() <= tol)
}

fn bbox_close(a: [[f64; 3]; 2], b: [[f64; 3]; 2]) -> bool {
    let scale = 1.0
        + a.iter()
            .chain(b.iter())
            .flatten()
            .fold(0.0_f64, |acc, v| acc.max(v.abs()));
    let tol = 1.0e-9 * scale;
    (0..3).all(|k| (a[0][k] - b[0][k]).abs() <= tol && (a[1][k] - b[1][k]).abs() <= tol)
}

fn canonical_cycle(loop_: &[usize]) -> (Vec<usize>, usize) {
    let mut best = 0usize;
    for i in 1..loop_.len() {
        if loop_[i] < loop_[best] {
            best = i;
        }
    }
    let mut rotated = Vec::with_capacity(loop_.len());
    rotated.extend_from_slice(&loop_[best..]);
    rotated.extend_from_slice(&loop_[..best]);
    (rotated, best)
}

fn is_planar_net(net: &truck_shapeops::boolean::nary::RationalNet) -> bool {
    let pts = net.points();
    let wts = net.weights();
    if pts.len() < 3 || pts.len() != wts.len() {
        return false;
    }
    if wts.iter().any(|&w| !(w > 0.0 && w.is_finite())) {
        return false;
    }
    let origin = pts[0];
    let scale = pts
        .iter()
        .map(|p| p[0].abs().max(p[1].abs()).max(p[2].abs()))
        .fold(1.0_f64, f64::max);
    let mut normal: Option<[f64; 3]> = None;
    'outer: for (i, a) in pts.iter().enumerate().skip(1) {
        for b in pts.iter().skip(i + 1) {
            let u = [a[0] - origin[0], a[1] - origin[1], a[2] - origin[2]];
            let v = [b[0] - origin[0], b[1] - origin[1], b[2] - origin[2]];
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if len > 1.0e-9 * scale * scale {
                normal = Some([n[0] / len, n[1] / len, n[2] / len]);
                break 'outer;
            }
        }
    }
    let Some(n) = normal else {
        return false;
    };
    pts.iter().all(|p| {
        ((p[0] - origin[0]) * n[0] + (p[1] - origin[1]) * n[1] + (p[2] - origin[2]) * n[2]).abs()
            <= 1.0e-9 * scale
    })
}

fn face_is_planar(net: Option<&truck_shapeops::boolean::nary::RationalNet>) -> bool {
    match net {
        None => true,
        Some(net) => is_planar_net(net),
    }
}

fn loop_unit_normal(vertices: &[[f64; 3]], loop_: &[usize]) -> Option<[f64; 3]> {
    if loop_.len() < 3 {
        return None;
    }
    let mut n = [0.0; 3];
    for i in 0..loop_.len() {
        let a = vertices[loop_[i]];
        let b = vertices[loop_[(i + 1) % loop_.len()]];
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    (len > 0.0).then_some([n[0] / len, n[1] / len, n[2] / len])
}

/// Cancels opposing directed edges shared by coplanar faces (internal
/// triangulation diagonals on a flat cap), returning the surviving outer/hole
/// boundary edges `(u, v, carrier, unit_normal)` sorted by `(u, v)`.
fn cancel_coplanar_diagonals(
    faces: &[(
        Vec<usize>,
        Vec<truck_shapeops::boolean::nary::CarrierClass>,
        [f64; 3],
    )],
) -> Vec<(
    usize,
    usize,
    truck_shapeops::boolean::nary::CarrierClass,
    [f64; 3],
)> {
    let mut by_pair: std::collections::HashMap<
        (usize, usize),
        Vec<(
            usize,
            usize,
            truck_shapeops::boolean::nary::CarrierClass,
            [f64; 3],
        )>,
    > = std::collections::HashMap::new();
    for (loop_, carriers, normal) in faces {
        let m = loop_.len();
        for i in 0..m {
            let u = loop_[i];
            let v = loop_[(i + 1) % m];
            let key = if u <= v { (u, v) } else { (v, u) };
            by_pair
                .entry(key)
                .or_default()
                .push((u, v, carriers[i], *normal));
        }
    }
    let mut surviving = Vec::new();
    for (_, list) in by_pair {
        let mut canceled = vec![false; list.len()];
        for i in 0..list.len() {
            if canceled[i] {
                continue;
            }
            let (u1, v1, _, n1) = list[i];
            for j in (i + 1)..list.len() {
                if canceled[j] {
                    continue;
                }
                let (u2, v2, _, n2) = list[j];
                if u1 == v2 && v1 == u2 {
                    let dot = n1[0] * n2[0] + n1[1] * n2[1] + n1[2] * n2[2];
                    if dot >= 1.0 - 1.0e-6 {
                        canceled[i] = true;
                        canceled[j] = true;
                        break;
                    }
                }
            }
        }
        for (idx, item) in list.into_iter().enumerate() {
            if !canceled[idx] {
                surviving.push(item);
            }
        }
    }
    surviving.sort_by_key(|&(u, v, _, _)| (u, v));
    surviving
}

fn net_matches(
    na: &truck_shapeops::boolean::nary::RationalNet,
    nb: &truck_shapeops::boolean::nary::RationalNet,
    op: SymmetryOp,
    tol: f64,
) -> bool {
    // Two planar nets on matching vertex loops define the exact same plane
    // regardless of their local bounding-box basis or triangle-corner choice.
    if is_planar_net(na) && is_planar_net(nb) {
        return true;
    }
    if na.degrees() != nb.degrees() {
        return false;
    }
    let (du, dv) = na.degrees();
    let ku_a = na.knots_u();
    let kv_a = na.knots_v();
    let ku_b = nb.knots_u();
    let kv_b = nb.knots_v();
    if ku_a.len() != ku_b.len() || kv_a.len() != kv_b.len() {
        return false;
    }
    let cu = ku_a.len().saturating_sub(du + 1);
    let cv = kv_a.len().saturating_sub(dv + 1);
    if cu == 0 || cv == 0 {
        return false;
    }
    let pa = na.points();
    let pb = nb.points();
    let wa = na.weights();
    let wb = nb.weights();
    let knots_match = |ka: &[f64], kb: &[f64], rev: bool| -> bool {
        if !rev {
            ka.iter().zip(kb).all(|(x, y)| (x - y).abs() <= 1.0e-12)
        } else {
            let lo = ka[0];
            let hi = ka[ka.len() - 1];
            ka.iter()
                .rev()
                .zip(kb)
                .all(|(x, y)| ((lo + hi - x) - y).abs() <= 1.0e-12)
        }
    };
    let orientations: &[(bool, bool)] = if op.is_pure_translation() {
        &[(false, false)]
    } else {
        &[(false, false), (true, false), (false, true), (true, true)]
    };
    'orient: for &(rev_u, rev_v) in orientations {
        if !knots_match(ku_a, ku_b, rev_u) || !knots_match(kv_a, kv_b, rev_v) {
            continue;
        }
        for j in 0..cv {
            let jb = if rev_v { cv - 1 - j } else { j };
            for i in 0..cu {
                let ib = if rev_u { cu - 1 - i } else { i };
                let ia = i + cu * j;
                let idxb = ib + cu * jb;
                if (wa[ia] - wb[idxb]).abs() > 1.0e-11 * (1.0 + wa[ia].abs()) {
                    continue 'orient;
                }
                let tp = transform_point(pa[ia], op);
                let qb = pb[idxb];
                if (tp[0] - qb[0]).abs() > tol
                    || (tp[1] - qb[1]).abs() > tol
                    || (tp[2] - qb[2]).abs() > tol
                {
                    continue 'orient;
                }
            }
        }
        return true;
    }
    false
}

fn boundary_matches(a: &LeafBoundary, b: &LeafBoundary, op: SymmetryOp) -> bool {
    if a.vertices().len() != b.vertices().len() {
        return false;
    }
    let (Some(bba), Some(bbb)) = (boundary_bbox(a), boundary_bbox(b)) else {
        return false;
    };
    if op.is_axis_signed() && !bbox_close(transform_bbox(bba, op), bbb) {
        return false;
    }
    let scale = 1.0
        + bba
            .iter()
            .chain(bbb.iter())
            .flatten()
            .fold(0.0_f64, |acc, v| acc.max(v.abs()));
    let tol = 1.0e-9 * scale;
    let cell = (1.0e-6 * scale).max(1.0e-6);
    let cell_of = |p: [f64; 3]| -> [i64; 3] {
        [
            (p[0] / cell).floor() as i64,
            (p[1] / cell).floor() as i64,
            (p[2] / cell).floor() as i64,
        ]
    };
    let mut grid: std::collections::HashMap<[i64; 3], Vec<usize>> =
        std::collections::HashMap::with_capacity(b.vertices().len());
    for (idx, &p) in b.vertices().iter().enumerate() {
        grid.entry(cell_of(p)).or_default().push(idx);
    }
    let mut vmap = vec![usize::MAX; a.vertices().len()];
    let mut used = vec![false; b.vertices().len()];
    for (ia, &pa) in a.vertices().iter().enumerate() {
        let tp = transform_point(pa, op);
        let [cx, cy, cz] = cell_of(tp);
        let mut found: Option<(usize, f64)> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(bucket) = grid.get(&[cx + dx, cy + dy, cz + dz]) else {
                        continue;
                    };
                    for &ib in bucket {
                        if used[ib] {
                            continue;
                        }
                        let pb = b.vertices()[ib];
                        let d = (tp[0] - pb[0])
                            .abs()
                            .max((tp[1] - pb[1]).abs())
                            .max((tp[2] - pb[2]).abs());
                        if d <= tol && found.is_none_or(|(_, best)| d < best) {
                            found = Some((ib, d));
                        }
                    }
                }
            }
        }
        let Some((ib, _)) = found else {
            if std::env::var_os("LOOK_SYMMETRY_DIAG").is_some() {
                let mut best = f64::INFINITY;
                for &pb in b.vertices() {
                    let d = (tp[0] - pb[0])
                        .abs()
                        .max((tp[1] - pb[1]).abs())
                        .max((tp[2] - pb[2]).abs());
                    if d < best {
                        best = d;
                    }
                }
                eprintln!(
                    "SYMDIAG_BOUNDARY vert mismatch ia={ia} n={} best_d={best:.3e} tol={tol:.3e}",
                    a.vertices().len()
                );
            }
            return false;
        };
        vmap[ia] = ib;
        used[ib] = true;
    }
    let mut b_faces: std::collections::HashMap<Vec<usize>, Vec<(usize, usize)>> =
        std::collections::HashMap::with_capacity(b.faces().len());
    for (fi, face) in b.faces().iter().enumerate() {
        let (canon, rot) = canonical_cycle(face.loop_());
        b_faces.entry(canon).or_default().push((fi, rot));
    }
    let mut b_used = vec![false; b.faces().len()];
    let mut a_unmatched_planar: Vec<(
        Vec<usize>,
        Vec<truck_shapeops::boolean::nary::CarrierClass>,
        [f64; 3],
    )> = Vec::new();
    let improper = op.is_improper();
    for fa in a.faces() {
        if !fa.holes().is_empty() {
            return false;
        }
        let count = fa.loop_().len();
        let (mapped, carriers): (Vec<usize>, Vec<truck_shapeops::boolean::nary::CarrierClass>) =
            if improper {
                (
                    fa.loop_().iter().rev().map(|&v| vmap[v]).collect(),
                    super::leaf::reversed_edge_labels(fa.carriers()),
                )
            } else {
                (
                    fa.loop_().iter().map(|&v| vmap[v]).collect(),
                    fa.carriers().to_vec(),
                )
            };
        let (canon, rot_a) = canonical_cycle(&mapped);
        let mut matched = None;
        if let Some(cands) = b_faces.get(&canon) {
            for &(fi, rot_b) in cands {
                if b_used[fi] {
                    continue;
                }
                let fb = &b.faces()[fi];
                if !fb.holes().is_empty() {
                    continue;
                }
                let carriers_ok = (0..count)
                    .all(|k| carriers[(rot_a + k) % count] == fb.carriers()[(rot_b + k) % count]);
                if !carriers_ok {
                    continue;
                }
                let net_ok = match (fa.net(), fb.net()) {
                    (None, None) => true,
                    (Some(na), Some(nb)) => net_matches(na, nb, op, tol),
                    (Some(n), None) | (None, Some(n)) => is_planar_net(n),
                };
                if net_ok {
                    matched = Some(fi);
                    break;
                }
            }
        }
        match matched {
            Some(fi) => b_used[fi] = true,
            None => {
                if !face_is_planar(fa.net()) {
                    if std::env::var_os("LOOK_SYMMETRY_DIAG").is_some() {
                        let cands_n = b_faces.get(&canon).map_or(0, Vec::len);
                        eprintln!(
                            "SYMDIAG_BOUNDARY curved face mismatch loop_len={} cands={cands_n} deg={:?}",
                            count,
                            fa.net().map(|n| n.degrees())
                        );
                    }
                    return false;
                }
                let Some(normal) = loop_unit_normal(b.vertices(), &mapped) else {
                    return false;
                };
                a_unmatched_planar.push((mapped, carriers, normal));
            }
        }
    }
    let mut b_unmatched_planar: Vec<(
        Vec<usize>,
        Vec<truck_shapeops::boolean::nary::CarrierClass>,
        [f64; 3],
    )> = Vec::new();
    for (fi, fb) in b.faces().iter().enumerate() {
        if b_used[fi] {
            continue;
        }
        if !face_is_planar(fb.net()) {
            return false;
        }
        let Some(normal) = loop_unit_normal(b.vertices(), fb.loop_()) else {
            return false;
        };
        b_unmatched_planar.push((fb.loop_().to_vec(), fb.carriers().to_vec(), normal));
    }
    if a_unmatched_planar.is_empty() && b_unmatched_planar.is_empty() {
        return true;
    }
    if a_unmatched_planar.is_empty() || b_unmatched_planar.is_empty() {
        return false;
    }
    // Unmatched planar faces (e.g. ear-clipped flat caps whose internal
    // diagonals broke ties differently across a reflection) must reduce to the
    // exact same outer/hole boundary edges and plane normals once coplanar
    // internal diagonals are canceled.
    let a_edges = cancel_coplanar_diagonals(&a_unmatched_planar);
    let b_edges = cancel_coplanar_diagonals(&b_unmatched_planar);
    if a_edges.len() != b_edges.len() {
        if std::env::var_os("LOOK_SYMMETRY_DIAG").is_some() {
            eprintln!(
                "SYMDIAG_BOUNDARY planar edge count mismatch a={} b={}",
                a_edges.len(),
                b_edges.len()
            );
        }
        return false;
    }
    let ok = a_edges.iter().zip(b_edges.iter()).all(|(ea, eb)| {
        ea.0 == eb.0
            && ea.1 == eb.1
            && ea.2 == eb.2
            && (ea.3[0] * eb.3[0] + ea.3[1] * eb.3[1] + ea.3[2] * eb.3[2]) >= 1.0 - 1.0e-6
    });
    if !ok && std::env::var_os("LOOK_SYMMETRY_DIAG").is_some() {
        eprintln!(
            "SYMDIAG_BOUNDARY planar edges differed ({} edges)",
            a_edges.len()
        );
    }
    ok
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum CanonExpr {
    Var(u32),
    Not(Box<CanonExpr>),
    And(Vec<CanonExpr>),
    Or(Vec<CanonExpr>),
}

fn canonicalize_expr(
    expr: &truck_shapeops::boolean::boolfn::Expr,
    perm: Option<&[usize]>,
) -> CanonExpr {
    use truck_shapeops::boolean::boolfn::Expr;
    match expr {
        Expr::Var(i) => {
            let mapped = perm
                .and_then(|p| p.get(*i as usize).copied())
                .unwrap_or(*i as usize);
            CanonExpr::Var(mapped as u32)
        }
        Expr::Not(inner) => CanonExpr::Not(Box::new(canonicalize_expr(inner, perm))),
        Expr::And(args) => {
            let mut flat = Vec::new();
            for arg in args {
                match canonicalize_expr(arg, perm) {
                    CanonExpr::And(sub) => flat.extend(sub),
                    other => flat.push(other),
                }
            }
            flat.sort();
            CanonExpr::And(flat)
        }
        Expr::Or(args) => {
            let mut flat = Vec::new();
            for arg in args {
                match canonicalize_expr(arg, perm) {
                    CanonExpr::Or(sub) => flat.extend(sub),
                    other => flat.push(other),
                }
            }
            flat.sort();
            CanonExpr::Or(flat)
        }
    }
}

fn find_leaf_perm(
    a: &[truck_shapeops::boolean::nary::LeafSolid],
    a_bboxes: &[[[f64; 3]; 2]],
    a_verts: &[usize],
    b: &[truck_shapeops::boolean::nary::LeafSolid],
    b_bboxes: &[[[f64; 3]; 2]],
    b_verts: &[usize],
    op: SymmetryOp,
    self_sym: &mut std::collections::HashMap<(u64, usize), bool>,
) -> Option<Vec<usize>> {
    if a.len() != b.len() {
        return None;
    }
    let mirror_axis = op.pure_mirror_axis();
    let mut used = vec![false; b.len()];
    let mut perm = vec![0usize; a.len()];
    for (ia, la) in a.iter().enumerate() {
        let tbb = transform_bbox(a_bboxes[ia], op);
        let va = a_verts[ia];
        let mut found = None;
        for (ib, lb) in b.iter().enumerate() {
            if used[ib]
                || b_verts[ib] != va
                || (op.is_axis_signed() && !bbox_close(tbb, b_bboxes[ib]))
            {
                continue;
            }
            let ok = match mirror_axis {
                Some(axis) if la.witness() == lb.witness() => *self_sym
                    .entry((la.witness(), axis))
                    .or_insert_with(|| boundary_matches(la.boundary(), lb.boundary(), op)),
                _ => boundary_matches(la.boundary(), lb.boundary(), op),
            };
            if ok {
                found = Some(ib);
                break;
            }
        }
        let ib = found?;
        used[ib] = true;
        perm[ia] = ib;
    }
    Some(perm)
}

fn first_leaf(csg: &Csg) -> Option<(&crate::csg::Recipe, &crate::csg::Placement)> {
    match csg {
        Csg::Leaf { recipe, place, .. } => Some((recipe, place)),
        Csg::Op { args, .. } => args.iter().find_map(first_leaf),
        Csg::Compound { members, .. } => members.iter().find_map(first_leaf),
    }
}

/// Proposes an orthogonal rigid/improper isometry mapping `rep` to `cur` when
/// their first leaves share the exact same recipe and rigid placement frames.
fn propose_rigid_op(rep: &Csg, cur: &Csg) -> Option<SymmetryOp> {
    let (ra, pa) = first_leaf(rep)?;
    let (rb, pb) = first_leaf(cur)?;
    if ra != rb {
        return None;
    }
    let a = pa.matrix().rows();
    let b = pb.matrix().rows();
    // Verify both linear 3x3 blocks are orthogonal (R^T * R == I).
    let is_orth = |m: &[[f64; 4]; 4]| -> bool {
        for i in 0..3 {
            for j in 0..3 {
                let d = m[0][i] * m[0][j] + m[1][i] * m[1][j] + m[2][i] * m[2][j];
                let expect = if i == j { 1.0 } else { 0.0 };
                if (d - expect).abs() > 1.0e-7 {
                    return false;
                }
            }
        }
        true
    };
    if !is_orth(&a) || !is_orth(&b) {
        return None;
    }
    // M = B * A^{-1}, where A^{-1} = [A_R^T | -A_R^T * A_t].
    let mut mat = [[0.0f64; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            mat[i][j] = b[i][0] * a[j][0] + b[i][1] * a[j][1] + b[i][2] * a[j][2];
        }
    }
    let mut trans = [0.0f64; 3];
    for i in 0..3 {
        trans[i] = b[i][3] - (mat[i][0] * a[0][3] + mat[i][1] * a[1][3] + mat[i][2] * a[2][3]);
    }
    let det = mat[0][0] * (mat[1][1] * mat[2][2] - mat[1][2] * mat[2][1])
        - mat[0][1] * (mat[1][0] * mat[2][2] - mat[1][2] * mat[2][0])
        + mat[0][2] * (mat[1][0] * mat[2][1] - mat[1][1] * mat[2][0]);
    if (det.abs() - 1.0).abs() > 1.0e-6 {
        return None;
    }
    Some(SymmetryOp::rigid(mat, trans, det < 0.0))
}

fn find_symmetry_clones(
    flat: &[&Csg],
    pending: &[usize],
) -> (Vec<usize>, Vec<(usize, usize, SymmetryOp)>) {
    if std::env::var_os("LOOK_NO_SYMMETRY").is_some() || pending.len() < 2 {
        return (pending.to_vec(), Vec::new());
    }
    struct Info {
        member_idx: usize,
        node: NodeId,
        leaves: Vec<truck_shapeops::boolean::nary::LeafSolid>,
        leaf_bboxes: Vec<[[f64; 3]; 2]>,
        leaf_verts: Vec<usize>,
        f: truck_shapeops::boolean::boolfn::BoolFn,
        canon_f: CanonExpr,
        bbox: [[f64; 3]; 2],
        total_verts: usize,
    }
    let mut infos: Vec<Option<Info>> = Vec::with_capacity(pending.len());
    for &idx in pending {
        // Single-leaf members do no Boolean work; only clone Boolean ops.
        if !matches!(flat[idx], Csg::Op { .. }) {
            infos.push(None);
            continue;
        }
        let node = super::node_of_csg(flat[idx]);
        let info = super::collect_effective(flat[idx]).and_then(|(leaves, f)| {
            if leaves.len() < 2 {
                return None;
            }
            let mut leaf_bboxes = Vec::with_capacity(leaves.len());
            let mut leaf_verts = Vec::with_capacity(leaves.len());
            for l in &leaves {
                leaf_bboxes.push(boundary_bbox(l.boundary())?);
                leaf_verts.push(l.boundary().vertices().len());
            }
            let bbox = leaves_bbox(&leaves)?;
            let total_verts = leaf_verts.iter().sum();
            let canon_f = canonicalize_expr(f.expr(), None);
            Some(Info {
                member_idx: idx,
                node,
                leaves,
                leaf_bboxes,
                leaf_verts,
                f,
                canon_f,
                bbox,
                total_verts,
            })
        });
        infos.push(info);
    }
    let mut reps: Vec<usize> = Vec::new();
    let mut rep_positions: Vec<usize> = Vec::new();
    let mut by_node: std::collections::HashMap<NodeId, usize> = std::collections::HashMap::new();
    let mut clones: Vec<(usize, usize, SymmetryOp)> = Vec::new();
    let mut self_sym: std::collections::HashMap<(u64, usize), bool> =
        std::collections::HashMap::new();
    let mut identical_count = 0usize;
    let mut mirror_count = 0usize;
    let mut translate_count = 0usize;
    let mut rigid_count = 0usize;
    for (pos, info_opt) in infos.iter().enumerate() {
        let member_idx = pending[pos];
        let Some(cur) = info_opt else {
            reps.push(member_idx);
            continue;
        };
        if let Some(&rep_member) = by_node.get(&cur.node) {
            identical_count += 1;
            clones.push((member_idx, rep_member, SymmetryOp::identity()));
            continue;
        }
        let mut matched: Option<(usize, SymmetryOp)> = None;
        for &rpos in &rep_positions {
            let Some(rep) = infos[rpos].as_ref() else {
                continue;
            };
            if rep.leaves.len() != cur.leaves.len() || rep.total_verts != cur.total_verts {
                continue;
            }
            let mut candidates: Vec<SymmetryOp> = Vec::with_capacity(12);
            if bbox_extents_close(rep.bbox, cur.bbox) {
                let scale = 1.0
                    + rep
                        .bbox
                        .iter()
                        .chain(cur.bbox.iter())
                        .flatten()
                        .fold(0.0_f64, |acc, v| acc.max(v.abs()));
                // Check pure coordinate-plane mirrors (Y, X, Z), then pure
                // translation, then general axis-signed isometries (including
                // 180-degree rotations about axes parallel to X/Y/Z and shifted
                // mirrors).
                for axis in [1usize, 0, 2] {
                    candidates.push(SymmetryOp::mirror(axis));
                }
                candidates.push(SymmetryOp::translate([
                    cur.bbox[0][0] - rep.bbox[0][0],
                    cur.bbox[0][1] - rep.bbox[0][1],
                    cur.bbox[0][2] - rep.bbox[0][2],
                ]));
                // Proper 180-degree rotations first, then remaining improper
                // shifted reflections / point inversion.
                const SIGN_PATTERNS: [[f64; 3]; 7] = [
                    [1.0, -1.0, -1.0],
                    [-1.0, 1.0, -1.0],
                    [-1.0, -1.0, 1.0],
                    [1.0, -1.0, 1.0],
                    [-1.0, 1.0, 1.0],
                    [1.0, 1.0, -1.0],
                    [-1.0, -1.0, -1.0],
                ];
                for signs in SIGN_PATTERNS {
                    let mut trans = [0.0; 3];
                    for k in 0..3 {
                        let t = if signs[k] > 0.0 {
                            cur.bbox[0][k] - rep.bbox[0][k]
                        } else {
                            cur.bbox[0][k] + rep.bbox[1][k]
                        };
                        trans[k] = if t.abs() <= 1.0e-12 * scale { 0.0 } else { t };
                    }
                    let op = SymmetryOp::from_signs(signs, trans);
                    if op.pure_mirror_axis().is_some() {
                        continue;
                    }
                    candidates.push(op);
                }
            }
            // General 3D rigid-rotation candidate derived from the first leaf's
            // placement delta when the member is a rotated copy of `rep` (e.g.
            // radial bolt/vane/engine patterns).
            if let Some(rigid_op) = propose_rigid_op(flat[rep.member_idx], flat[cur.member_idx]) {
                candidates.push(rigid_op);
            }
            for op in candidates {
                if op.is_axis_signed() && !bbox_close(transform_bbox(rep.bbox, op), cur.bbox) {
                    continue;
                }
                if let Some(perm) = find_leaf_perm(
                    &rep.leaves,
                    &rep.leaf_bboxes,
                    &rep.leaf_verts,
                    &cur.leaves,
                    &cur.leaf_bboxes,
                    &cur.leaf_verts,
                    op,
                    &mut self_sym,
                ) {
                    if canonicalize_expr(rep.f.expr(), Some(&perm)) == cur.canon_f {
                        matched = Some((rep.member_idx, op));
                        break;
                    }
                }
            }
            if matched.is_some() {
                break;
            }
        }
        match matched {
            Some((rep_idx, op)) => {
                if op.is_identity() {
                    identical_count += 1;
                } else if op.pure_mirror_axis().is_some() {
                    mirror_count += 1;
                } else if op.is_pure_translation() {
                    translate_count += 1;
                } else {
                    rigid_count += 1;
                }
                clones.push((member_idx, rep_idx, op));
            }
            None => {
                reps.push(member_idx);
                rep_positions.push(pos);
                by_node.insert(cur.node, member_idx);
            }
        }
    }
    if !clones.is_empty() {
        eprintln!(
            "SYMMETRY reused {} of {} members ({identical_count} identical, {mirror_count} mirrored, {translate_count} translated, {rigid_count} signed-rigid)",
            clones.len(),
            pending.len()
        );
    }
    (reps, clones)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bd_bridge::{PartSpec, SolidSpec, TreeNode};
    use crate::csg;
    use crate::realize::{Stage, realize_solid_set, realize_tree};

    #[test]
    fn member_workers_decide_under_the_callers_policy() {
        let policy = truck_epistemics::Policy::with_budget(0.003).expect("a valid budget");
        let items: Vec<usize> = (0..16).collect();
        let seen = truck_epistemics::with_construction_policy(policy, || {
            member_map(&items, |_| {
                (
                    truck_epistemics::Policy::default_construction().tau_in,
                    std::thread::current().id(),
                )
            })
        });
        let caller = std::thread::current().id();
        assert!(
            seen.iter().any(|(_, id)| *id != caller),
            "the items ran on worker threads"
        );
        for (tau_in, _) in seen {
            assert_eq!(tau_in, 0.003);
        }
    }

    #[test]
    fn a_mirrored_member_keeps_its_exact_facts() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("cylinder_tangent_plane_cut.tree.json");
        let tree: TreeNode =
            serde_json::from_str(&std::fs::read_to_string(&path).expect("fixture")).expect("tree");
        let set = realize_tree(&tree).expect("the fixture constructs");
        let realized = set.members()[0].realized();
        let original = crate::realize::realized_member_facts(realized);
        assert!(realized.result_table().is_some());
        assert!(original.edges > 0);
        for axis in 0..3 {
            let mirrored = transform_realized(realized, SymmetryOp::mirror(axis))
                .expect("the mirror transforms");
            assert!(
                mirrored.result_table().is_some(),
                "axis {axis}: mirrored member must retain ResultTable"
            );
            let facts = crate::realize::realized_member_facts(&mirrored);
            assert!(
                facts.exact_available,
                "axis {axis}: mirrored member must keep exact_available=true (no F2 fallback)"
            );
            assert_eq!(facts.edges, original.edges, "axis {axis}");
            assert!(
                (facts.volume - original.volume).abs() <= 1.0e-9 * original.volume,
                "axis {axis}: mirrored {} vs original {}",
                facts.volume,
                original.volume
            );
            assert!(
                (facts.area - original.area).abs() <= 1.0e-9 * original.area,
                "axis {axis}: mirrored area {} vs original {}",
                facts.area,
                original.area
            );
        }
    }

    #[test]
    fn mirrored_and_symmetry_cloned_group_preserves_exact_result_table() {
        let cyl = TreeNode::Part {
            part: PartSpec {
                scale: None,
                solid: SolidSpec::Cylinder {
                    radius: 3.0,
                    height: 6.0,
                    axis: "z".to_string(),
                },
                x: 10.0,
                y: 0.0,
                z: 0.0,
                rz: 0.0,
                rotation: None,
                mirror: None,
                label: None,
                color: None,
            },
        };
        let cutter = TreeNode::Part {
            part: PartSpec {
                scale: None,
                solid: SolidSpec::Box {
                    length: 2.0,
                    width: 2.0,
                    height: 8.0,
                },
                x: 10.0,
                y: 0.0,
                z: 0.0,
                rz: 0.0,
                rotation: None,
                mirror: None,
                label: None,
                color: None,
            },
        };
        let member_a = TreeNode::Boolean {
            boolean: crate::bd_bridge::BooleanNode {
                mode: crate::facade::ModeValue::Subtract,
                a: Box::new(cyl.clone()),
                b: Box::new(cutter.clone()),
                label: None,
                color: None,
            },
            placement: None,
        };
        // Mirrored copy across X = 0 (exercises find_symmetry_clones mirror path)
        // and translated copy (exercises find_symmetry_clones translate path).
        let member_mirrored = TreeNode::Boolean {
            boolean: crate::bd_bridge::BooleanNode {
                mode: crate::facade::ModeValue::Subtract,
                a: Box::new(cyl),
                b: Box::new(cutter),
                label: None,
                color: None,
            },
            placement: Some(crate::bd_bridge::Placement {
                x: 0.0,
                y: 0.0,
                z: 0.0,
                rz: 0.0,
                rotation: None,
                mirror: Some("x".to_string()),
                scale: None,
            }),
        };
        let compound = group(vec![member_a, member_mirrored]);
        let set = realize_tree(&compound).expect("mirrored symmetry compound realizes");
        assert_eq!(set.len(), 2);
        let facts0 = crate::realize::realized_member_facts(set.members()[0].realized());
        let facts1 = crate::realize::realized_member_facts(set.members()[1].realized());
        assert!(facts0.exact_available && facts1.exact_available);
        assert!(set.members()[1].realized().result_table().is_some());
        assert!((facts0.volume - facts1.volume).abs() <= 1.0e-9 * facts0.volume);
        assert!((facts0.area - facts1.area).abs() <= 1.0e-9 * facts0.area);
    }

    #[test]
    fn ready_result_table_mirror_retains_analytic_carriers_and_exact_facts() {
        // Ready ResultTable with netless Cylinder carrier (mirrors ShellRewrite output).
        let cyl_tree = TreeNode::Part {
            part: PartSpec {
                scale: None,
                solid: SolidSpec::Cylinder {
                    radius: 4.0,
                    height: 5.0,
                    axis: "z".to_string(),
                },
                x: 10.0,
                y: 2.0,
                z: 0.0,
                rz: 0.0,
                rotation: None,
                mirror: None,
                label: None,
                color: None,
            },
        };
        let base_set = realize_tree(&cyl_tree).expect("cylinder realizes");
        let base_table = base_set.members()[0]
            .realized()
            .result_table()
            .expect("base table")
            .clone();
        let ready = Realized::from_result_table(base_table);
        let orig = crate::realize::realized_member_facts(&ready);
        let mirrored =
            transform_realized(&ready, SymmetryOp::mirror(0)).expect("ready ResultTable mirrors");
        assert!(mirrored.result_table().is_some());
        let mfacts = crate::realize::realized_member_facts(&mirrored);
        assert!(mfacts.exact_available);
        assert!((mfacts.volume - orig.volume).abs() <= 1.0e-9 * orig.volume);
        assert!((mfacts.area - orig.area).abs() <= 1.0e-9 * orig.area);
    }

    fn box_at(x: f64) -> TreeNode {
        TreeNode::Part {
            part: PartSpec {
                scale: None,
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
