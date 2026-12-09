#![deny(dead_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]
// `Result<_, Refusal>` is the frozen §6 outcome shape; `Refusal` is a rich
// evidence record by design, so the large-error lint is allowed here rather
// than boxing (which would change every stage signature). Same disposition as
// truck-epistemics::realize.
#![allow(clippy::result_large_err)]

//! The CSG realization composed entry (`loop/assembly/realize.yaml`).
//!
//! [`realize_csg`] is the ONE composed function that chains R1..R8 over a
//! normalized [`Csg`] and returns the single typed [`Refusal`] on any failure
//! (E-R4). [`realize_tree`] is the door entry: it runs R0 (normalization) and
//! then composes. Every stage is an honest `NotBuilt` stub in RZ-12, so the
//! first `NotBuilt` on a real row is `R0-normalize` (ORCHESTRATOR §9.4).
//!
//! The memo is keyed by the normalized subtree's content [`NodeId`] (G8's
//! module owns it); `STAGES` is the link list G1 pins against the map.

pub mod leaf;
mod materialize;
pub mod query;
mod solid_set;

pub use query::{
    EdgeHandleRow, EdgeQueryRow, FaceQueryRow, RealizedFacts, realized_member_facts,
    realized_to_glb_mesh, solid_set_edges, solid_set_faces, solid_set_facts, write_solid_set_glb,
};
pub use solid_set::{SolidMember, SolidSet};

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use truck_epistemics::realize::{
    Cause, CauseInfo, ClaimVerdict, Evidence, NodeId, Proposition, Reason, RefusalKind, Violation,
    stage_run,
};
use truck_epistemics::{P2Grade, P2GradeRequirement, Policy};
use truck_shapeops::boolean::boolfn::{BoolFn, Expr};

use crate::bd_bridge::TreeNode;
use crate::csg::{self, Csg, NodeId as CsgNodeId};
use crate::observe;

pub use truck_shapeops::boolean::nary::Realized;
// The typed inter-member evidence state the facts schema and a `SolidSet`
// share (RZ-76). Re-exported here so the type is nameable from the public
// realize surface even though its carrier lives beside the facts schema.
pub use crate::bd_bridge::InterMemberEvidence;
// The §6 refusal vocabulary the composed entry returns, re-exported so the
// seam is nameable from the crate's integration tests (G3) without naming
// the bottom-of-graph crate directly.
pub use truck_epistemics::realize::{Backing, Refusal, Stage};

/// The realization stages, in `realize.yaml` link order (G1). The serialized
/// name of each [`Stage`] is its map link id.
pub const STAGES: [Stage; 10] = [
    Stage::R0,
    Stage::R1,
    Stage::R2,
    Stage::R3,
    Stage::R4,
    Stage::R5,
    Stage::R6,
    Stage::R7,
    Stage::R8,
    Stage::R9,
];

/// The honest `NotBuilt` cause naming the map link that owns an input class
/// (E-R3's fallback until RZ-10b lands the §6.3 `NotBuilt { link }` kind).
pub(crate) fn not_built(link: &'static str) -> Cause {
    Cause::Local {
        backing: Backing::NotBuilt,
        kind: RefusalKind::Budget,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(link.to_string()),
            ..Evidence::default()
        },
        partial: None,
    }
}

#[inline]
pub(crate) fn stage_timing_enabled() -> bool {
    std::env::var_os("LOOK_STAGE_TIMING").is_some_and(|v| v == "1")
}

/// Zero-overhead wall timer when `LOOK_STAGE_TIMING` is unset; emits
/// `TIMING <label> <secs>s <detail>` via `witness::stage_time` when set to `1`.
pub(crate) struct StageTimer {
    label: &'static str,
    started: Option<std::time::Instant>,
}

impl StageTimer {
    #[inline]
    pub(crate) fn start(label: &'static str) -> Self {
        Self {
            label,
            started: stage_timing_enabled().then(std::time::Instant::now),
        }
    }

    #[inline]
    pub(crate) fn finish(self, detail: &str) {
        if let Some(started) = self.started {
            truck_shapeops::boolean::witness::stage_time(self.label, started, detail);
        }
    }

    #[inline]
    pub(crate) fn finish_with(self, detail: impl FnOnce() -> String) {
        if let Some(started) = self.started {
            let text = detail();
            truck_shapeops::boolean::witness::stage_time(self.label, started, &text);
        }
    }
}

/// Demand-driven R7/R8 observation stages: validates boundary presence and
/// `O(faces)` `< 3` loop-length meshability without paying eager polygon-flux
/// or ear-clipping passes unless stage checkers (`LOOK_TRACE=1` / `cfg(test)`)
/// force the underlying `Facts` / `Mesh`.
fn observe_stages(node: &NodeId, realized: &Realized) -> Result<(), Refusal> {
    let r7_timer = StageTimer::start("R7.facts");
    let _facts = stage(Stage::R7, node, || {
        observe::facts::observe_facts_demand(realized)
    })?;
    r7_timer.finish("");

    let r8_timer = StageTimer::start("R8.mesh");
    let _mesh = stage(Stage::R8, node, || {
        observe::mesh::observe_mesh_demand(realized)
    })?;
    r8_timer.finish("");

    Ok(())
}

/// The door entry: normalize (R0), then compose; the first `NotBuilt` is `R0-normalize`.
///
/// A `Compound` row realizes as N independent certified members (RZ-76) in
/// recorded order; a non-compound row is the singleton set, so single-solid
/// rows are unchanged.
///
/// V6 (RZ-45) is opt-in (`LOOK_V6_CHECK=1`): the funnel interval MUST contain `Facts.volume`.
pub fn realize_tree(tree: &TreeNode) -> Result<SolidSet, Refusal> {
    truck_epistemics::realize::reset_stage_trace();
    let fold_timer = StageTimer::start("R0.fold_circle_lofts");
    let folded = fold_circle_lofts(tree);
    fold_timer.finish("");
    let tree = folded.as_ref().unwrap_or(tree);
    let mut set = if let Some(result) = realize_mirrored(tree) {
        result?
    } else if let Some(set) = realize_in_local_frame(tree) {
        set?
    } else {
        realize_tree_direct(tree)?
    };
    let mut metadata = Vec::new();
    collect_tree_metadata(tree, None, &mut metadata);
    if metadata.len() == set.len() {
        set.attach_member_metadata(&metadata);
    }
    Ok(set)
}

/// Resolves the primary operand color along a construction spine (`Part`,
/// `Boolean.a`, `Fillet.base`, `BlendRewrite.base`, `ShellRewrite.base`).
fn spine_color(tree: &TreeNode) -> Option<crate::glb_emit::SrgbColor> {
    use crate::bd_bridge::parse_client_color_opt;
    match tree {
        TreeNode::Part { part } => part.color.as_deref().and_then(parse_client_color_opt),
        TreeNode::Group { group, color, .. } => color
            .as_deref()
            .and_then(parse_client_color_opt)
            .or_else(|| group.iter().find_map(spine_color)),
        TreeNode::Boolean { boolean, .. } => boolean
            .color
            .as_deref()
            .and_then(parse_client_color_opt)
            .or_else(|| spine_color(&boolean.a))
            .or_else(|| spine_color(&boolean.b)),
        TreeNode::Fillet { fillet } => spine_color(&fillet.base),
        TreeNode::BlendRewrite { blend_rewrite } => blend_rewrite
            .color
            .as_deref()
            .and_then(parse_client_color_opt)
            .or_else(|| spine_color(&blend_rewrite.base)),
        TreeNode::ShellRewrite { shell_rewrite } => shell_rewrite
            .color
            .as_deref()
            .and_then(parse_client_color_opt)
            .or_else(|| spine_color(&shell_rewrite.base)),
        TreeNode::SkipMarker { .. } => None,
    }
}

/// Collects `(label, color)` per realized member in depth-first `Group`
/// flattening order, matching [`SolidSet::members`] 1-to-1.
fn collect_tree_metadata(
    tree: &TreeNode,
    inherited_color: Option<crate::glb_emit::SrgbColor>,
    out: &mut Vec<(Option<String>, Option<crate::glb_emit::SrgbColor>)>,
) {
    use crate::bd_bridge::parse_client_color_opt;
    match tree {
        TreeNode::Group { group, color, .. } => {
            let group_color = color
                .as_deref()
                .and_then(parse_client_color_opt)
                .or(inherited_color);
            for child in group {
                collect_tree_metadata(child, group_color, out);
            }
        }
        TreeNode::Part { part } => {
            let color = part
                .color
                .as_deref()
                .and_then(parse_client_color_opt)
                .or(inherited_color);
            out.push((part.label.clone(), color));
        }
        TreeNode::Boolean { boolean, .. } => {
            let color = boolean
                .color
                .as_deref()
                .and_then(parse_client_color_opt)
                .or_else(|| spine_color(&boolean.a))
                .or_else(|| spine_color(&boolean.b))
                .or(inherited_color);
            out.push((boolean.label.clone(), color));
        }
        TreeNode::Fillet { fillet } => {
            let color = spine_color(&fillet.base).or(inherited_color);
            out.push((None, color));
        }
        TreeNode::BlendRewrite { blend_rewrite } => {
            let color = blend_rewrite
                .color
                .as_deref()
                .and_then(parse_client_color_opt)
                .or_else(|| spine_color(&blend_rewrite.base))
                .or(inherited_color);
            out.push((blend_rewrite.label.clone(), color));
        }
        TreeNode::ShellRewrite { shell_rewrite } => {
            let color = shell_rewrite
                .color
                .as_deref()
                .and_then(parse_client_color_opt)
                .or_else(|| spine_color(&shell_rewrite.base))
                .or(inherited_color);
            out.push((shell_rewrite.label.clone(), color));
        }
        TreeNode::SkipMarker { .. } => {
            out.push((None, inherited_color));
        }
    }
}

/// The axis of a placement that is a pure reflection about a coordinate plane
/// through the origin (no translation, rotation, rz or scale).
fn pure_mirror_axis(placement: &crate::bd_bridge::Placement) -> Option<usize> {
    if placement.x != 0.0
        || placement.y != 0.0
        || placement.z != 0.0
        || placement.rz != 0.0
        || placement.rotation.is_some()
        || placement
            .scale
            .is_some_and(|scale| scale != [1.0, 1.0, 1.0])
    {
        return None;
    }
    match placement.mirror.as_deref() {
        Some("x") => Some(0),
        Some("y") => Some(1),
        Some("z") => Some(2),
        _ => None,
    }
}

/// A boolean recorded with a pure reflection is realized unreflected and the
/// realized result reflected (negating one coordinate is exact): the same
/// solid as reflecting every leaf, without running R2-R6 on mirrored faces
/// whose loops and parameter orientation are reversed. A group realizes such
/// members this way, and its other members standalone (each member is
/// bit-identical to its standalone realization). `None`: the tree has no such
/// member, or a reflected result is not admitted; the direct path runs.
fn realize_mirrored(tree: &TreeNode) -> Option<Result<SolidSet, Refusal>> {
    match tree {
        TreeNode::Boolean {
            boolean,
            placement: Some(placement),
        } => {
            let axis = pure_mirror_axis(placement)?;
            let inner = TreeNode::Boolean {
                boolean: boolean.clone(),
                placement: None,
            };
            let set = match realize_tree_direct(&inner) {
                Ok(set) => set,
                Err(refusal) => return Some(Err(refusal)),
            };
            let node = csg::normalize_tree(tree)
                .map(|csg| node_of_csg(&csg))
                .unwrap_or_else(|_| node_of_tree());
            let mirror_timer = StageTimer::start("R6.mirror_transform");
            let reflected = solid_set::mirrored(set, axis, node)?;
            mirror_timer.finish("");
            truck_shapeops::boolean::witness::event("realize", "mirror_after_realize"); // @witness(realize.mirror_after_realize)
            Some(Ok(reflected))
        }
        TreeNode::Group {
            group,
            label,
            color,
        } => {
            fn unwrap_group<'a>(
                nodes: &'a [TreeNode],
                unwrapped: &mut Vec<TreeNode>,
                specs: &mut Vec<(Option<(usize, NodeId)>, &'a TreeNode)>,
                has_mirror: &mut bool,
            ) {
                for member in nodes {
                    match member {
                        TreeNode::Group { group: sub, .. } => {
                            unwrap_group(sub, unwrapped, specs, has_mirror);
                        }
                        TreeNode::Boolean {
                            boolean,
                            placement: Some(placement),
                        } => {
                            if let Some(axis) = pure_mirror_axis(placement) {
                                *has_mirror = true;
                                let orig_node = csg::normalize_tree(member)
                                    .map(|c| node_of_csg(&c))
                                    .unwrap_or_else(|_| node_of_tree());
                                unwrapped.push(TreeNode::Boolean {
                                    boolean: boolean.clone(),
                                    placement: None,
                                });
                                specs.push((Some((axis, orig_node)), member));
                            } else {
                                unwrapped.push(member.clone());
                                specs.push((None, member));
                            }
                        }
                        _ => {
                            unwrapped.push(member.clone());
                            specs.push((None, member));
                        }
                    }
                }
            }
            let mut unwrapped = Vec::with_capacity(group.len());
            let mut specs = Vec::with_capacity(group.len());
            let mut has_mirror = false;
            unwrap_group(group, &mut unwrapped, &mut specs, &mut has_mirror);
            if !has_mirror {
                return None;
            }
            let unwrapped_group = TreeNode::Group {
                group: unwrapped,
                label: label.clone(),
                color: color.clone(),
            };
            let set = match realize_tree_direct(&unwrapped_group) {
                Ok(set) => set,
                Err(refusal) => return Some(Err(refusal)),
            };
            if set.members().len() != specs.len() {
                return None;
            }
            let mut out = Vec::with_capacity(specs.len());
            for (member, (mirror_spec, orig_tree)) in set.members().iter().zip(specs) {
                match mirror_spec {
                    Some((axis, orig_node)) => {
                        let mirror_timer = StageTimer::start("R6.mirror_transform");
                        let mirrored =
                            solid_set::mirrored_member(member.realized(), axis, orig_node);
                        mirror_timer.finish("");
                        if let Some(reflected) = mirrored {
                            truck_shapeops::boolean::witness::event(
                                "realize",
                                "mirror_after_realize",
                            ); // @witness(realize.mirror_after_realize)
                            out.push(reflected);
                        } else {
                            match realize_tree_direct(orig_tree) {
                                Ok(fallback) => out.extend(fallback.members().iter().cloned()),
                                Err(refusal) => return Some(Err(refusal)),
                            }
                        }
                    }
                    None => out.push(member.clone()),
                }
            }
            Some(Ok(solid_set::from_members(out)))
        }
        _ => None,
    }
}

/// Rewrites every coaxial circle loft placed by parts, booleans and groups as
/// its exact revolution. This stays a tree rewrite because the local frame's
/// shift reads the rewritten translation. `None` when nothing is rewritten.
fn fold_circle_lofts(tree: &TreeNode) -> Option<TreeNode> {
    fn fold(node: &TreeNode, changed: &mut bool) -> TreeNode {
        match node {
            TreeNode::Part { part } => match coaxial_circle_loft(part) {
                Some(rewritten) => {
                    *changed = true;
                    rewritten
                }
                None => node.clone(),
            },
            TreeNode::Boolean { boolean, placement } => {
                let mut boolean = boolean.clone();
                boolean.a = Box::new(fold(&boolean.a, changed));
                boolean.b = Box::new(fold(&boolean.b, changed));
                TreeNode::Boolean {
                    boolean,
                    placement: placement.clone(),
                }
            }
            TreeNode::Group {
                group,
                label,
                color,
            } => TreeNode::Group {
                group: group.iter().map(|m| fold(m, changed)).collect(),
                label: label.clone(),
                color: color.clone(),
            },
            other => other.clone(),
        }
    }
    let mut changed = false;
    let out = fold(tree, &mut changed);
    changed.then_some(out)
}

/// A loft between two circles whose planes are both normal to the line
/// through their centres is a revolution: a cylinder or a cone frustum about
/// that line. It is rewritten as that exact revolution (a lathe in the frame
/// of the circles' axis, composed with the part's placement), in place of
/// lofting sampled polygons. `None` when the part is no such loft, or carries
/// a mirror or a scale.
fn coaxial_circle_loft(part: &crate::bd_bridge::PartSpec) -> Option<TreeNode> {
    use crate::bd_bridge::{LatheEdge, ProfileEdge, RotationFrame, SolidSpec};
    if part.mirror.is_some() || part.scale.is_some() {
        return None;
    }
    let SolidSpec::Loft {
        sections, closed, ..
    } = &part.solid
    else {
        return None;
    };
    if *closed || sections.len() != 2 {
        return None;
    }
    let circle = |section: &Vec<ProfileEdge>| match section.as_slice() {
        [
            ProfileEdge::Circle {
                center,
                radius,
                normal,
            },
        ] if *radius > 0.0 => Some((*center, *radius, *normal)),
        _ => None,
    };
    let (c0, r0, n0) = circle(&sections[0])?;
    let (c1, r1, n1) = circle(&sections[1])?;
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let norm = |a: [f64; 3]| dot(a, a).sqrt();
    let d = sub(c1, c0);
    let h = norm(d);
    if !(h > 0.0) {
        return None;
    }
    let z = [d[0] / h, d[1] / h, d[2] / h];
    for n in [n0, n1] {
        let len = norm(n);
        if !(len > 0.0) || norm(cross(n, z)) > 1.0e-12 * len {
            return None;
        }
    }
    let seed = if z[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let xr = sub(
        seed,
        [
            z[0] * dot(seed, z),
            z[1] * dot(seed, z),
            z[2] * dot(seed, z),
        ],
    );
    let x = {
        let l = norm(xr);
        [xr[0] / l, xr[1] / l, xr[2] / l]
    };
    let y = cross(z, x);
    // The part's rotation R and the new frame F compose as R F; the origin
    // moves to R c0 + t.
    let rot = |v: [f64; 3]| -> [f64; 3] {
        match &part.rotation {
            Some(f) => [
                f.x_dir[0] * v[0] + f.y_dir[0] * v[1] + f.z_dir[0] * v[2],
                f.x_dir[1] * v[0] + f.y_dir[1] * v[1] + f.z_dir[1] * v[2],
                f.x_dir[2] * v[0] + f.y_dir[2] * v[1] + f.z_dir[2] * v[2],
            ],
            None => {
                let (s, c) = part.rz.to_radians().sin_cos();
                [c * v[0] - s * v[1], s * v[0] + c * v[1], v[2]]
            }
        }
    };
    let origin = rot(c0);
    let mut out = part.clone();
    out.solid = SolidSpec::Lathe {
        profile: vec![
            LatheEdge::Line {
                a: [0.0, 0.0],
                b: [r0, 0.0],
            },
            LatheEdge::Line {
                a: [r0, 0.0],
                b: [r1, h],
            },
            LatheEdge::Line {
                a: [r1, h],
                b: [0.0, h],
            },
            LatheEdge::Line {
                a: [0.0, h],
                b: [0.0, 0.0],
            },
        ],
        arc_deg: 360.0,
        start_deg: 0.0,
    };
    out.x = part.x + origin[0];
    out.y = part.y + origin[1];
    out.z = part.z + origin[2];
    out.rz = 0.0;
    out.rotation = Some(RotationFrame {
        x_dir: rot(x),
        y_dir: rot(y),
        z_dir: rot(z),
    });
    truck_shapeops::boolean::witness::event("realize", "exact_circle_loft"); // @witness(realize.exact_circle_loft)
    Some(TreeNode::Part { part: out })
}

/// Realizes a tree placed far from the origin in a frame near it, then moves
/// the result back. Rounding grows with coordinate magnitude, and so did the
/// geometric bands derived from it: the same part 3 m away merged features
/// 1e-4 mm apart. The shift is a whole number of millimetres, so each
/// translated coordinate is exact, and the result is moved back exactly.
/// Only trees of placed parts, unplaced booleans and groups qualify: a
/// reflection is about the origin, and a rewrite names its base's faces.
/// `None` when the tree does not qualify or already sits near the origin.
fn realize_in_local_frame(tree: &TreeNode) -> Option<Result<SolidSet, Refusal>> {
    fn placements(node: &TreeNode, out: &mut Vec<[f64; 3]>) -> bool {
        match node {
            TreeNode::Part { part } => {
                if part.mirror.is_some() {
                    return false;
                }
                out.push([part.x, part.y, part.z]);
                true
            }
            TreeNode::Boolean {
                boolean,
                placement: None,
            } => placements(&boolean.a, out) && placements(&boolean.b, out),
            TreeNode::Group { group, .. } => group.iter().all(|m| placements(m, out)),
            _ => false,
        }
    }
    let mut at = Vec::new();
    if !placements(tree, &mut at) || at.is_empty() {
        return None;
    }
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in &at {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let shift: [f64; 3] = std::array::from_fn(|k| (0.5 * (lo[k] + hi[k])).round());
    if !shift.iter().all(|v| v.is_finite()) || shift.iter().all(|v| v.abs() < LOCAL_FRAME_MIN) {
        return None;
    }
    fn moved(node: &TreeNode, shift: [f64; 3]) -> TreeNode {
        match node {
            TreeNode::Part { part } => {
                let mut part = part.clone();
                part.x -= shift[0];
                part.y -= shift[1];
                part.z -= shift[2];
                TreeNode::Part { part }
            }
            TreeNode::Boolean { boolean, placement } => {
                let mut boolean = boolean.clone();
                boolean.a = Box::new(moved(&boolean.a, shift));
                boolean.b = Box::new(moved(&boolean.b, shift));
                TreeNode::Boolean {
                    boolean,
                    placement: placement.clone(),
                }
            }
            TreeNode::Group {
                group,
                label,
                color,
            } => TreeNode::Group {
                group: group.iter().map(|m| moved(m, shift)).collect(),
                label: label.clone(),
                color: color.clone(),
            },
            other => other.clone(),
        }
    }
    let local = moved(tree, shift);
    let set = match realize_tree_direct(&local) {
        Ok(set) => set,
        Err(refusal) => return Some(Err(refusal)),
    };
    let frame_timer = StageTimer::start("R6.local_frame_transform");
    let back = solid_set::translated(set, shift);
    frame_timer.finish("");
    truck_shapeops::boolean::witness::event_if("realize", "local_frame", back.is_some()); // @witness(realize.local_frame)
    // A result the transform cannot carry is realized where it was placed.
    back.map(Ok)
}

/// Trees placed closer than this to the origin (mm) are realized where
/// they are (H-3: below it the coordinate term is under 1e-13 mm).
const LOCAL_FRAME_MIN: f64 = 100.0;

/// [`realize_tree`] without the mirror rewrite.
fn realize_tree_direct(tree: &TreeNode) -> Result<SolidSet, Refusal> {
    let node = node_of_tree();
    let r0_timer = StageTimer::start("R0.normalize");
    let csg = stage_run(
        Stage::R0,
        &node,
        tree,
        |tree| match csg::normalize_tree(tree) {
            Ok(csg) => Ok(csg),
            Err(nb) => Err(not_built(nb.link())),
        },
        check_normalized,
    )?;
    r0_timer.finish("");
    let mat_ctx_timer = StageTimer::start("R1.materialize_ctx");
    let mat_ctx = materialize::build_ctx(tree, &csg);
    mat_ctx_timer.finish("");
    let realized = materialize::with_ctx(mat_ctx, || realize_solid_set(&csg))?;
    if v6_enabled() {
        let report = v6_volume_check(tree)?;
        V6_LAST.with(|slot| *slot.borrow_mut() = Some(report));
    }
    Ok(realized)
}

/// The multi-solid composed entry (RZ-76): a `Compound` row realizes as N
/// independent certified members, each through [`realize_csg`]; a `Leaf`/`Op`
/// row realizes as the singleton set. No Boolean is formed across members.
pub fn realize_solid_set(csg: &Csg) -> Result<SolidSet, Refusal> {
    solid_set::realize(csg)
}

/// The V6 cross-engine volume observation of one constructed row.
#[derive(Clone, Debug, PartialEq)]
pub struct V6Report {
    /// The membership funnel's certified volume interval `[lo, hi]`, when the
    /// funnel could answer.
    pub funnel: Option<[f64; 2]>,
    /// The independent facts engine's scalar volume, when it could answer.
    pub facts_volume: Option<f64>,
    /// Whether the scalar volume lies in the certified interval.
    pub intersects: Option<bool>,
    /// Why the check could not run, when one engine refused the row.
    pub skipped: Option<String>,
}

static V6_RUNS: AtomicUsize = AtomicUsize::new(0);
std::thread_local! { static V6_LAST: std::cell::RefCell<Option<V6Report>> = const { std::cell::RefCell::new(None) }; }
#[doc(hidden)] #[rustfmt::skip] pub fn v6_runs() -> usize { V6_RUNS.load(Ordering::SeqCst) }
#[doc(hidden)] #[rustfmt::skip] pub fn last_v6_report() -> Option<V6Report> { V6_LAST.with(|s| s.borrow().clone()) }
#[rustfmt::skip] pub(crate) fn v6_enabled() -> bool { std::env::var("LOOK_V6_CHECK").ok().as_deref() == Some("1") }

/// V6: the membership funnel's certified volume interval MUST intersect
/// `Facts.volume` on a constructed row.
///
/// The funnel is [`crate::bd_bridge::certified_volume_bracket`]; facts are the
/// independent [`crate::bd_bridge::tree_facts`] measurement. A produced bracket
/// that does not contain the facts volume is a typed `ClaimRefuted` at R7: the
/// two engines disagree, which is a stop condition, never a gate to loosen.
/// A row one engine cannot answer is recorded as skipped, never fabricated into agreement.
pub fn v6_volume_check(tree: &TreeNode) -> Result<V6Report, Refusal> {
    V6_RUNS.fetch_add(1, Ordering::SeqCst);
    let funnel = match crate::bd_bridge::certified_volume_bracket(tree) {
        Ok(bracket) => bracket,
        Err(refusal) => {
            return Ok(V6Report {
                funnel: None,
                facts_volume: None,
                intersects: None,
                skipped: Some(format!("the membership funnel refused: {refusal:?}")),
            });
        }
    };
    let facts = match crate::bd_bridge::tree_facts(tree) {
        Ok(facts) => facts,
        Err(refusal) => {
            return Ok(V6Report {
                funnel: Some(funnel),
                facts_volume: None,
                intersects: None,
                skipped: Some(format!("the facts engine refused: {refusal:?}")),
            });
        }
    };
    let facts_volume = facts.volume;
    let intersects = funnel[0] <= facts_volume && facts_volume <= funnel[1];
    if !intersects {
        return Err(v6_refuse(&format!(
            "V6: the membership funnel interval [{}, {}] does not contain Facts.volume {}",
            funnel[0], funnel[1], facts_volume
        )));
    }
    Ok(V6Report {
        funnel: Some(funnel),
        facts_volume: Some(facts_volume),
        intersects: Some(true),
        skipped: None,
    })
}

/// The typed V6 disagreement: a `ClaimRefuted` at R7, naming the defect.
fn v6_refuse(detail: &str) -> Refusal {
    let node = node_of_tree();
    let cause = Cause::Local {
        backing: Backing::Disproven,
        kind: RefusalKind::ClaimRefuted,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some("V6".to_string()),
            predicate: Some(detail.to_string()),
            ..Evidence::default()
        },
        partial: None,
    };
    match stage_run(
        Stage::R7,
        &node,
        &(),
        |_| Err::<(), Cause>(cause),
        |_, _| ClaimVerdict::Proven(()),
    ) {
        Err(refusal) => refusal,
        Ok(()) => unreachable!("an Err cause always becomes the typed refusal"),
    }
}

/// The composed pipeline's first unbuilt link on the recorded mono-skin row
/// (`tests/fixtures/mono_skin.json`), derived from the pipeline itself rather
/// than transcribed (LOOP-FRONTIER-1).
///
/// [`realize_tree`] evaluates the pipeline's [`STAGES`] in map order and stops
/// at the first refusal, so probing that one door already yields the frontier;
/// this helper reads it back instead of pinning it as a string constant. The
/// returned string is the failing link id plus the cause's own residual detail
/// (e.g. `R1-leaf: Loft (RZ-22d)`), or `None` when the pipeline constructs the
/// row (no `NotBuilt` cause).
///
/// Integration suites in `tests/` link the library built without `cfg(test)`,
/// where a `pub(crate)` item is unreachable, so this is the crate's
/// `#[cfg(not(test))]` seam for a test-only probe. `#[doc(hidden)]` keeps it
/// off the public surface.
#[doc(hidden)]
#[cfg(not(test))]
pub fn first_not_built_link() -> Option<String> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("mono_skin.json");
    let text = std::fs::read_to_string(&path).expect("mono_skin.json is readable");
    let tree: TreeNode = serde_json::from_str(&text).expect("a recorded construction tree parses");
    match realize_tree(&tree) {
        Err(refusal) if refusal.backing() == Backing::NotBuilt => Some(
            refusal
                .evidence()
                .residual
                .clone()
                .unwrap_or_else(|| refusal.stage().id().to_string()),
        ),
        _ => None,
    }
}

/// GM-1: the read-only geometry-map census of one row.
///
/// Normalizes the recorded tree (R0), collects the production leaves (R1) both
/// before and after internment (T1), and hands them to the shapeops geometry
/// map. The production pipeline is never run differently: this is the same
/// `normalize_tree`/`collect_uninterned`/`intern_leaves` chain the composed
/// entry uses, read out as a deterministic JSON document. It never refuses a
/// geometry fact; only an R0/R1 producer failure stops it.
#[doc(hidden)]
pub fn geometry_map(tree: &TreeNode) -> Result<String, String> {
    let node = node_of_tree();
    let csg = csg::normalize_tree(tree)
        .map_err(|not_built| format!("R0 refused: {}", not_built.link()))?;
    let (raw_leaves, f) =
        collect_uninterned(&csg, &node).map_err(|refusal| format!("{refusal:?}"))?;
    let (leaves, _f) = intern_leaves(raw_leaves.clone(), f);
    truck_shapeops::boolean::geomap::geometry_map(&leaves, &raw_leaves)
}

/// GM-3: the read-only slit and R4 conflict measurement of one row.
///
/// This is the same R0/R1 collection chain [`geometry_map`] uses; the
/// measurement itself lives in the shapeops geometry-map module. The
/// production pipeline is never run differently and no production output is
/// consumed differently.
#[doc(hidden)]
pub fn gm3_measure(tree: &TreeNode) -> Result<String, String> {
    let node = node_of_tree();
    let csg = csg::normalize_tree(tree)
        .map_err(|not_built| format!("R0 refused: {}", not_built.link()))?;
    let (raw_leaves, f) =
        collect_uninterned(&csg, &node).map_err(|refusal| format!("{refusal:?}"))?;
    let (leaves, _f) = intern_leaves(raw_leaves.clone(), f);
    truck_shapeops::boolean::geomap::gm3_measure(&leaves, &raw_leaves)
}

/// GM-3B: the read-only edge/surface image measurement of one row.
///
/// This is the same R0/R1 collection chain [`gm3_measure`] uses; the
/// measurement itself lives in the shapeops geometry-map module. The
/// production pipeline is never run differently and no production output is
/// consumed differently.
#[doc(hidden)]
pub fn gm3b_measure(tree: &TreeNode) -> Result<String, String> {
    let node = node_of_tree();
    let csg = csg::normalize_tree(tree)
        .map_err(|not_built| format!("R0 refused: {}", not_built.link()))?;
    let (raw_leaves, f) =
        collect_uninterned(&csg, &node).map_err(|refusal| format!("{refusal:?}"))?;
    let (leaves, _f) = intern_leaves(raw_leaves.clone(), f);
    truck_shapeops::boolean::geomap::gm3b_measure(&leaves, &raw_leaves)
}

/// GM-4: the read-only cover dump of one row.
///
/// This is the same R0/R1 collection chain [`gm3b_measure`] uses. It is an
/// island on purpose: no production path calls it.
#[doc(hidden)]
pub fn gm4_cover_dump(tree: &TreeNode) -> Result<String, String> {
    let node = node_of_tree();
    let csg = csg::normalize_tree(tree)
        .map_err(|not_built| format!("R0 refused: {}", not_built.link()))?;
    let (raw_leaves, f) =
        collect_uninterned(&csg, &node).map_err(|refusal| format!("{refusal:?}"))?;
    let (leaves, _f) = intern_leaves(raw_leaves.clone(), f);
    truck_shapeops::boolean::geomap::gm4_cover_dump(&leaves, &raw_leaves)
}

/// GM-2B: the row-generic layered geometry-map dump of one recorded row.
///
/// Unlike [`geometry_map`], this collects every leaf of a multi-member
/// `Compound` row (a group is a row too) and measures R0-R4 stage by stage; a
/// refusing stage does not suppress the earlier layers. It is an island on
/// purpose: no production path calls it.
#[doc(hidden)]
pub fn gm2b_row_dump(tree: &TreeNode) -> Result<String, String> {
    let node = node_of_tree();
    let csg = csg::normalize_tree(tree)
        .map_err(|not_built| format!("R0 refused: {}", not_built.link()))?;
    let mut raw_leaves = Vec::new();
    collect_row_uninterned(&csg, &node, &mut raw_leaves)
        .map_err(|refusal| format!("{refusal:?}"))?;
    let variables: Vec<Expr> = (0..raw_leaves.len() as u32).map(Expr::Var).collect();
    let expr = if variables.len() == 1 {
        match variables.into_iter().next() {
            Some(variable) => variable,
            None => Expr::Var(0),
        }
    } else {
        Expr::And(variables)
    };
    let (leaves, _f) = intern_leaves(raw_leaves.clone(), BoolFn::new(expr));
    Ok(truck_shapeops::boolean::geomap::gm2_row_dump(
        &leaves,
        &raw_leaves,
    ))
}

/// Collects the leaves of a row without interning, peeling every `Compound`
/// member (never forming a Boolean across members). Read-only.
fn collect_row_uninterned(
    csg: &Csg,
    node: &NodeId,
    out: &mut Vec<leaf::LeafSolid>,
) -> Result<(), Refusal> {
    match csg {
        Csg::Leaf { recipe, place, .. } => {
            let leaf = stage(Stage::R1, node, || leaf::build_leaf(recipe, place))?;
            out.push(leaf);
            Ok(())
        }
        Csg::Op { args, .. } => {
            for arg in args {
                collect_row_uninterned(arg, node, out)?;
            }
            Ok(())
        }
        Csg::Compound { members, .. } => {
            for member in members {
                collect_row_uninterned(member, node, out)?;
            }
            Ok(())
        }
    }
}

/// The ONE composed entry (map: `realize_csg`). Chains R1..R8 over a
/// normalized [`Csg`] and memoizes the outcome by content [`NodeId`] unless
/// `LOOK_NO_REALIZE_CACHE` is set.
pub(crate) fn realize_cache_enabled() -> bool {
    std::env::var_os("LOOK_NO_REALIZE_CACHE").is_none()
}

pub fn realize_csg(csg: &Csg) -> Result<Realized, Refusal> {
    let node = node_of_csg(csg);
    let cache_enabled = realize_cache_enabled();
    LAST_MEMO_HIT.with(|flag| flag.set(false));
    if cache_enabled {
        if let Some(cached) = memo_get(&node) {
            return cached;
        }
    }
    let outcome = realize_csg_uncached(csg, &node);
    if cache_enabled {
        memo_put(node, outcome.clone());
    }
    outcome
}

fn realize_csg_uncached(csg: &Csg, node: &NodeId) -> Result<Realized, Refusal> {
    // Step 3 §4 & §10: a top-level local analytic boundary rewrite operates
    // directly on the base's persistent `ResultTable` without invoking a
    // general boolean to rediscover authored contacts.
    if let Csg::Leaf {
        recipe:
            crate::csg::Recipe::BlendRewrite {
                base,
                kind,
                handles,
            },
        place,
        ..
    } = csg
    {
        if leaf::is_identity_placement(place) {
            let realized = stage(Stage::R6, node, || {
                let out = eval_blend_rewrite_stage(base, *kind, handles)?;
                let from_rt = StageTimer::start("R6.from_result_table");
                let r = Realized::from_result_table(out.value)
                    .with_construction_grade(&out.grade)
                    .with_residuals(out.residuals);
                from_rt.finish("");
                Ok(r)
            })?;
            observe_stages(node, &realized)?;
            return Ok(realized);
        }
    }
    if let Csg::Leaf {
        recipe:
            crate::csg::Recipe::ShellRewrite {
                base,
                thickness,
                opening_faces,
                mode,
            },
        place,
        ..
    } = csg
    {
        if leaf::is_identity_placement(place) {
            let realized = stage(Stage::R6, node, || {
                let out = eval_shell_rewrite_stage(base, *thickness, opening_faces, *mode)?;
                let from_rt = StageTimer::start("R6.from_result_table");
                let r = Realized::from_result_table(out.value)
                    .with_construction_grade(&out.grade)
                    .with_residuals(out.residuals);
                from_rt.finish("");
                Ok(r)
            })?;
            observe_stages(node, &realized)?;
            return Ok(realized);
        }
    }
    let mat_collect_timer = StageTimer::start("R1.materialize_collect");
    if let Some((mat_leaves, mat_f, count)) = materialize::collect_for_member(node) {
        mat_collect_timer.finish_with(|| format!("leaves={}", mat_leaves.len()));
        match realize_with_roi(&mat_leaves, &mat_f, node) {
            Ok(realized) => return Ok(realized),
            Err(refusal) => {
                eprintln!(
                    "MATERIALIZE fallback ({count} targets, {} leaves): {refusal:?}",
                    mat_leaves.len()
                );
            }
        }
    }
    let r1_timer = StageTimer::start("R1.collect");
    let (leaves, f) = collect(csg, node)?;
    r1_timer.finish_with(|| format!("leaves={}", leaves.len()));
    if std::env::var_os("LOOK_ROI_CENSUS").is_some() {
        truck_shapeops::boolean::nary::roi_census(&f, &leaves);
    }
    realize_with_roi(&leaves, &f, node)
}

fn realize_with_roi(
    leaves: &[leaf::LeafSolid],
    f: &BoolFn,
    node: &NodeId,
) -> Result<Realized, Refusal> {
    // Region of interest (default on; opt-out `LOOK_NO_ROI=1`):
    // 1. Drop whole leaves whose certified box misses an implied leaf's box
    //    (`prune_leaves`), simplifying `f` accordingly.
    // 2. Mask individual faces of surviving leaves that miss an implied leaf's
    //    box (`compute`).
    // Any refusal under pruning falls back to the full run.
    if std::env::var_os("LOOK_NO_ROI").is_none() {
        let roi_timer = StageTimer::start("R1.roi");
        let leaf_pruned = truck_shapeops::boolean::roi::prune_leaves(f, leaves);
        let (work_leaves, work_f, dropped_leaves) = match &leaf_pruned {
            Some(pruned) => (pruned.leaves.as_slice(), &pruned.f, pruned.dropped),
            None => (leaves, f, 0usize),
        };
        let mask = truck_shapeops::boolean::roi::compute(work_f, work_leaves);
        roi_timer.finish_with(|| format!("dropped={dropped_leaves}"));
        if dropped_leaves > 0 || mask.is_some() {
            let pruned_faces = mask.as_ref().map_or(0, |m| m.len());
            let total_faces: usize = leaves
                .iter()
                .map(|leaf| leaf.boundary().faces().len())
                .sum();
            let surviving_faces: usize = work_leaves
                .iter()
                .map(|leaf| leaf.boundary().faces().len())
                .sum();
            let started = std::time::Instant::now();
            let attempt =
                truck_shapeops::boolean::roi::with_mask(mask.map(std::sync::Arc::new), || {
                    realize_stages(work_leaves, work_f, node)
                });
            match attempt {
                Ok(realized) => {
                    eprintln!(
                        "ROI applied: dropped {dropped_leaves}/{} leaves, pruned {}/{} faces in {:.1} s",
                        leaves.len(),
                        (total_faces - surviving_faces) + pruned_faces,
                        total_faces,
                        started.elapsed().as_secs_f64()
                    );
                    return Ok(realized);
                }
                Err(refusal) => {
                    eprintln!(
                        "ROI fallback: dropped {dropped_leaves}/{} leaves, pruned {}/{} faces refused after {:.1} s: {refusal:?}",
                        leaves.len(),
                        (total_faces - surviving_faces) + pruned_faces,
                        total_faces,
                        started.elapsed().as_secs_f64()
                    );
                }
            }
        }
    }
    realize_stages(leaves, f, node)
}

/// Realizes `(leaves, f)` through R2-R6 and upgrades the assembled boundary to
/// a leaf-grade [`leaf::LeafSolid`] carrying exact rational nets, for use as a
/// materialized operand in a parent Boolean.
pub(crate) fn realize_as_leaf_solid(
    leaves: &[leaf::LeafSolid],
    f: &BoolFn,
    node: &NodeId,
) -> Result<Option<leaf::LeafSolid>, Refusal> {
    let run = |work_leaves: &[leaf::LeafSolid],
               work_f: &BoolFn|
     -> Result<Option<leaf::LeafSolid>, Refusal> {
        let contacts = stage(Stage::R2, node, || {
            truck_shapeops::boolean::nary::nary_contact(work_leaves)
        })?;
        let upgrade_timer = StageTimer::start("R3.upgrade_contacts");
        let upgraded = truck_shapeops::boolean::nary::upgrade_contacts(work_leaves, &contacts);
        upgrade_timer.finish("");
        if !upgraded.cover().excluded().is_empty() || !upgraded.cover().singular().is_empty() {
            return Ok(None);
        }
        let fragments = stage(Stage::R3, node, || {
            truck_shapeops::boolean::nsplit::nary_split(work_leaves, &upgraded)
        })?;
        let r4_timer = StageTimer::start("R4.nclassify");
        let signatures = stage(Stage::R4, node, || {
            truck_shapeops::boolean::nclassify::nary_classify(&fragments, work_leaves)
        })?;
        r4_timer.finish_with(|| format!("fragments={}", fragments.len()));
        let r5_timer = StageTimer::start("R5.select");
        let selected = stage_r5(node, work_f, &fragments, &signatures)?;
        r5_timer.finish("");
        let realized = stage(Stage::R6, node, || {
            assemble_with_upstream_attribution(&fragments, &signatures, || {
                truck_shapeops::boolean::nassemble::nary_assemble(&fragments, &selected)
            })
        })?;
        let to_leaf_timer = StageTimer::start("R6.to_leaf_solid");
        let leaf_solid = truck_shapeops::boolean::nassemble::realized_to_leaf_solid(
            &realized,
            &fragments,
            &selected,
            work_leaves,
        );
        to_leaf_timer.finish("");
        Ok(leaf_solid)
    };
    if std::env::var_os("LOOK_NO_ROI").is_none() {
        let leaf_pruned = truck_shapeops::boolean::roi::prune_leaves(f, leaves);
        let (work_leaves, work_f, dropped) = match &leaf_pruned {
            Some(pruned) => (pruned.leaves.as_slice(), &pruned.f, pruned.dropped),
            None => (leaves, f, 0usize),
        };
        let mask = truck_shapeops::boolean::roi::compute(work_f, work_leaves);
        if dropped > 0 || mask.is_some() {
            if let Ok(Some(solid)) =
                truck_shapeops::boolean::roi::with_mask(mask.map(std::sync::Arc::new), || {
                    run(work_leaves, work_f)
                })
            {
                return Ok(Some(solid));
            }
        }
    }
    run(leaves, f)
}

pub(crate) fn stage_refusal_not_built(node: &NodeId, link: &'static str) -> Refusal {
    match stage::<()>(Stage::R0, node, || Err(not_built(link))) {
        Err(refusal) => refusal,
        Ok(()) => unreachable!("Err always produces Refusal"),
    }
}

/// Evaluates one Step 3 analytic boundary rewrite by realizing `base` once
/// (cached by `NodeId`), resolving `handles` against its persistent
/// `ResultTable`, and publishing the rewritten revision atomically.
pub(crate) fn eval_blend_rewrite(
    base: &TreeNode,
    kind: crate::csg::BlendRewriteKind,
    handles: &[crate::bd_bridge::BlendHandleRow],
) -> Result<truck_shapeops::boolean::result_table::ResultTable, Cause> {
    eval_blend_rewrite_stage(base, kind, handles).map(|out| out.value)
}

fn eval_blend_rewrite_stage(
    base: &TreeNode,
    kind: crate::csg::BlendRewriteKind,
    handles: &[crate::bd_bridge::BlendHandleRow],
) -> Result<
    truck_shapeops::boolean::nary::StageOutput<truck_shapeops::boolean::result_table::ResultTable>,
    Cause,
> {
    let base_set = realize_tree(base).map_err(|refusal| Cause::Local {
        backing: refusal.backing(),
        kind: refusal.kind(),
        leaves: Vec::new(),
        evidence: refusal.evidence().clone(),
        partial: None,
    })?;
    if base_set.members().len() != 1 {
        return Err(Cause::Local {
            backing: Backing::NotBuilt,
            kind: RefusalKind::AssemblyNonManifold,
            leaves: Vec::new(),
            evidence: Evidence {
                residual: Some(
                    "analytic blend rewrite requires a single-solid realized base".to_string(),
                ),
                ..Evidence::default()
            },
            partial: None,
        });
    }
    let base_realized = base_set.members()[0].realized();
    let base_grade = base_realized.construction_grade().clone();
    let base_residuals = base_realized.residuals().to_vec();
    let rt_timer = StageTimer::start("R6.result_table");
    let table = base_realized.result_table().ok_or_else(|| Cause::Local {
        backing: Backing::Inconclusive,
        kind: RefusalKind::AssemblyNonManifold,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some("realized base carries no ResultTable".to_string()),
            ..Evidence::default()
        },
        partial: None,
    })?;
    rt_timer.finish("");
    let blend_kind = match kind {
        crate::csg::BlendRewriteKind::Fillet { radius } => {
            truck_shapeops::boolean::blend_rewrite::BlendKind::Fillet { radius }
        }
        crate::csg::BlendRewriteKind::Chamfer { distance } => {
            truck_shapeops::boolean::blend_rewrite::BlendKind::Chamfer { distance }
        }
        crate::csg::BlendRewriteKind::ChamferTwoDistance {
            distance1,
            distance2,
            reference_faces,
            ref_len,
        } => {
            let n = (ref_len as usize).min(reference_faces.len());
            truck_shapeops::boolean::blend_rewrite::BlendKind::ChamferTwoDistance {
                distance1,
                distance2,
                reference_faces: reference_faces[..n].to_vec(),
            }
        }
        crate::csg::BlendRewriteKind::ChamferDistanceAngle {
            distance,
            angle_deg,
            reference_faces,
            ref_len,
        } => {
            let n = (ref_len as usize).min(reference_faces.len());
            truck_shapeops::boolean::blend_rewrite::BlendKind::ChamferDistanceAngle {
                distance,
                angle_deg,
                reference_faces: reference_faces[..n].to_vec(),
            }
        }
    };
    let resolved_handles: Vec<truck_shapeops::boolean::result_table::EdgeHandle> = handles
        .iter()
        .copied()
        .map(query::row_to_edge_handle)
        .collect();
    let rewrite_timer = StageTimer::start("R6.blend_rewrite");
    let rewritten = truck_shapeops::boolean::blend_rewrite::rewrite_blend(
        table,
        &resolved_handles,
        blend_kind,
    )?;
    rewrite_timer.finish("");
    Ok(truck_shapeops::boolean::nary::StageOutput::new(
        rewritten,
        base_grade,
        base_residuals,
    ))
}

/// Evaluates an M5/M7 analytic shelling rewrite (`ShellRewrite`) by realizing
/// `base`, invoking `shell_rewrite::shell_result_table` (M5 Track D-A) and/or
/// `candidate_arrange::global_shell_solid_with_join` (M7 Track D-B).
pub(crate) fn eval_shell_rewrite(
    base: &TreeNode,
    thickness: f64,
    opening_faces: &[u64],
    mode: crate::csg::ShellRewriteMode,
) -> Result<truck_shapeops::boolean::result_table::ResultTable, Cause> {
    eval_shell_rewrite_stage(base, thickness, opening_faces, mode).map(|out| out.value)
}

fn eval_shell_rewrite_stage(
    base: &TreeNode,
    thickness: f64,
    opening_faces: &[u64],
    mode: crate::csg::ShellRewriteMode,
) -> Result<
    truck_shapeops::boolean::nary::StageOutput<truck_shapeops::boolean::result_table::ResultTable>,
    Cause,
> {
    use truck_shapeops::boolean::candidate_arrange::{
        ShellJoinStyle, ShellRegionMode, global_shell_solid_with_join,
    };
    use truck_shapeops::boolean::nary::StageOutput;
    use truck_shapeops::boolean::result_table::FaceId;
    use truck_shapeops::boolean::shell_rewrite::{
        ShellRefusal, morph_close, morph_open, shell_result_table_stage,
    };

    let base_set = realize_tree(base).map_err(|refusal| Cause::Local {
        backing: refusal.backing(),
        kind: refusal.kind(),
        leaves: Vec::new(),
        evidence: refusal.evidence().clone(),
        partial: None,
    })?;
    if base_set.members().len() != 1 {
        return Err(Cause::Local {
            backing: Backing::NotBuilt,
            kind: RefusalKind::AssemblyNonManifold,
            leaves: Vec::new(),
            evidence: Evidence {
                residual: Some(
                    "analytic shell rewrite requires a single-solid realized base".to_string(),
                ),
                ..Evidence::default()
            },
            partial: None,
        });
    }
    let base_realized = base_set.members()[0].realized();
    let mut base_grade = base_realized.construction_grade().clone();
    let mut base_residuals = base_realized.residuals().to_vec();
    let rt_timer = StageTimer::start("R6.result_table");
    let table = base_realized.result_table().ok_or_else(|| Cause::Local {
        backing: Backing::Inconclusive,
        kind: RefusalKind::AssemblyNonManifold,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some("realized base carries no ResultTable".to_string()),
            ..Evidence::default()
        },
        partial: None,
    })?;
    rt_timer.finish("");
    let openings: Vec<FaceId> = opening_faces.iter().copied().map(FaceId).collect();
    let region_mode = if thickness < 0.0 {
        ShellRegionMode::InwardHollow
    } else {
        ShellRegionMode::OutwardWall
    };
    let map_shell_err = |msg: String| Cause::Local {
        backing: Backing::NotBuilt,
        kind: RefusalKind::AssemblyNonManifold,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(msg),
            ..Evidence::default()
        },
        partial: None,
    };
    let shell_timer = StageTimer::start("R6.shell_rewrite");
    let out = match mode {
        crate::csg::ShellRewriteMode::Local => {
            let out = shell_result_table_stage(table, thickness, &openings)
                .map_err(|e| map_shell_err(format!("shell_rewrite refused: {e:?}")))?;
            base_grade.join_grade(&out.grade);
            base_residuals.extend(out.residuals);
            StageOutput::new(out.value.0, base_grade, base_residuals)
        }
        crate::csg::ShellRewriteMode::GlobalMiter => {
            if !openings.is_empty() {
                return Err(map_shell_err(
                    "global_miter shelling supports closed shells only".to_string(),
                ));
            }
            let (t, _) = global_shell_solid_with_join(
                table,
                thickness,
                region_mode,
                ShellJoinStyle::SharpMiter,
            )
            .map_err(|e| map_shell_err(format!("global_shell refused: {e:?}")))?;
            StageOutput::new(t, base_grade, base_residuals)
        }
        crate::csg::ShellRewriteMode::GlobalRound => {
            if !openings.is_empty() {
                return Err(map_shell_err(
                    "global_round shelling supports closed shells only".to_string(),
                ));
            }
            let (t, _) = global_shell_solid_with_join(
                table,
                thickness,
                region_mode,
                ShellJoinStyle::RoundedEuclidean { arc_segments: 6 },
            )
            .map_err(|e| map_shell_err(format!("global_shell refused: {e:?}")))?;
            StageOutput::new(t, base_grade, base_residuals)
        }
        crate::csg::ShellRewriteMode::MorphOpen => {
            if !openings.is_empty() {
                return Err(map_shell_err(
                    "morph_open does not accept opening faces".to_string(),
                ));
            }
            let (t, _) = morph_open(table, thickness.abs(), ShellJoinStyle::SharpMiter)
                .map_err(|e| map_shell_err(format!("morph_open refused: {e:?}")))?;
            StageOutput::new(t, base_grade, base_residuals)
        }
        crate::csg::ShellRewriteMode::MorphClose => {
            if !openings.is_empty() {
                return Err(map_shell_err(
                    "morph_close does not accept opening faces".to_string(),
                ));
            }
            let (t, _) = morph_close(table, thickness.abs(), ShellJoinStyle::SharpMiter)
                .map_err(|e| map_shell_err(format!("morph_close refused: {e:?}")))?;
            StageOutput::new(t, base_grade, base_residuals)
        }
        crate::csg::ShellRewriteMode::Auto => {
            match shell_result_table_stage(table, thickness, &openings) {
                Ok(out) => {
                    base_grade.join_grade(&out.grade);
                    base_residuals.extend(out.residuals);
                    StageOutput::new(out.value.0, base_grade, base_residuals)
                }
                Err(
                    ShellRefusal::NonLocalCollision { .. } | ShellRefusal::TopologyChange { .. },
                ) if openings.is_empty() => {
                    let (t, _) = global_shell_solid_with_join(
                        table,
                        thickness,
                        region_mode,
                        ShellJoinStyle::SharpMiter,
                    )
                    .map_err(|e| map_shell_err(format!("global_shell fallback refused: {e:?}")))?;
                    StageOutput::new(t, base_grade, base_residuals)
                }
                Err(e) => return Err(map_shell_err(format!("shell_rewrite refused: {e:?}"))),
            }
        }
    };
    shell_timer.finish("");
    Ok(out)
}

/// R2-R8 of one node over its collected leaves and function.
fn realize_stages(
    leaves: &[leaf::LeafSolid],
    f: &BoolFn,
    node: &NodeId,
) -> Result<Realized, Refusal> {
    if leaves.len() == 1
        && matches!(f.expr(), Expr::Var(0))
        && !leaves[0].boundary().has_uncarried_spline()
        && std::env::var_os("LOOK_SURVEY").is_none()
        && std::env::var_os("LOOK_FRAGMENT_DUMP").is_none()
        && std::env::var_os("LOOK_SIGNATURE_DUMP").is_none()
        && std::env::var_os("LOOK_NO_SINGLE_LEAF_FAST").is_none()
    {
        let single_timer = StageTimer::start("R6.single_leaf");
        let single = truck_shapeops::boolean::nassemble::realize_single_leaf(&leaves[0]);
        single_timer.finish("");
        if let Some(realized) = single {
            observe_stages(node, &realized)?;
            return Ok(realized);
        }
    }
    let contacts = stage(Stage::R2, node, || {
        truck_shapeops::boolean::nary::nary_contact(&leaves)
    })?;
    let fragments = stage(Stage::R3, node, || {
        let upgrade_timer = StageTimer::start("R3.upgrade_contacts");
        let upgraded = truck_shapeops::boolean::nary::upgrade_contacts(&leaves, &contacts);
        upgrade_timer.finish("");
        let fragments = truck_shapeops::boolean::nsplit::nary_split(&leaves, &upgraded)?;
        let mut certified = 0usize;
        let mut float_decided = 0usize;
        for fragment in fragments.fragments() {
            if matches!(fragment.grade(), truck_epistemics::P2Grade::Certified) {
                certified += 1;
            } else {
                float_decided += 1;
            }
        }
        eprintln!(
            "G-2 R3: fragments={} certified={} float_decided={}",
            fragments.len(),
            certified,
            float_decided
        );
        Ok(fragments)
    })?;
    let r4_timer = StageTimer::start("R4.nclassify");
    let signatures = stage(Stage::R4, node, || {
        truck_shapeops::boolean::nclassify::nary_classify(&fragments, &leaves)
    })?;
    r4_timer.finish_with(|| format!("fragments={}", fragments.len()));
    let r5_timer = StageTimer::start("R5.select");
    let selected = stage_r5(node, &f, &fragments, &signatures)?;
    r5_timer.finish("");
    truck_shapeops::boolean::nassemble::dump_fragments(&fragments, &selected);
    truck_shapeops::boolean::nassemble::dump_signatures(&signatures);
    let realized = stage(Stage::R6, node, || {
        let realized = assemble_with_upstream_attribution(&fragments, &signatures, || {
            truck_shapeops::boolean::nassemble::nary_assemble_with_leaves(
                leaves, &fragments, &selected,
            )
        })?;
        // The R3-R6 survey is read-only diagnostics with no production
        // reader; it re-runs the classification census (a third of a large
        // row's wall time), so it is built only on request.
        if std::env::var_os("LOOK_SURVEY").is_none() {
            return Ok(realized);
        }
        let survey = truck_shapeops::boolean::nassemble::realize_survey(
            &fragments,
            &leaves,
            &signatures,
            &selected,
            &realized,
        );
        Ok(realized.with_survey(survey))
    })?;
    // R7 and R8 observe the realized result on the composed path.
    observe_stages(node, &realized)?;
    Ok(realized)
}

/// Realizes several members of one group that share leaves through ONE R2-R4
/// pass over the union of their leaves, then R5-R6 per member with that
/// member's Boolean function. R2-R4 do not read the function, so a member's
/// selection is its own; its faces may also be split where another member's
/// leaves cross them (the same set, extra edges). `None` when the shared pass
/// refuses: the caller realizes the members one by one. A member whose own
/// R5/R6 refuses answers `None` in its slot (realized standalone by the
/// caller).
fn realize_members_shared(members: &[&Csg]) -> Option<Vec<Option<Realized>>> {
    let node = node_of_csg(members.first()?);
    let r1_timer = StageTimer::start("R1.collect");
    let mut leaves: Vec<(leaf::LeafSolid, csg::LeafIdentity)> = Vec::new();
    let mut exprs: Vec<Expr> = Vec::new();
    for member in members {
        let (sub, f) = collect_uninterned_identified(member, &node).ok()?;
        exprs.push(shift_member_expr(f.expr(), leaves.len()));
        leaves.extend(sub);
    }
    let (leaves, remap) = intern_identified_leaves_remap(leaves);
    let fs: Vec<BoolFn> = exprs
        .iter()
        .map(|expr| BoolFn::new(remap_expr(expr, &remap)))
        .collect();
    r1_timer.finish_with(|| format!("leaves={}", leaves.len()));
    // Leaves a and b interact when some member's function reads both: only
    // those pairs are intersected, overlaid and classified against each other.
    let mut mask = vec![vec![false; leaves.len()]; leaves.len()];
    for f in &fs {
        let mut used: Vec<usize> = Vec::new();
        collect_vars(f.expr(), &mut used);
        for &a in &used {
            for &b in &used {
                if let Some(slot) = mask.get_mut(a).and_then(|row| row.get_mut(b)) {
                    *slot = true;
                }
            }
        }
    }
    let pairs = mask.iter().flatten().filter(|&&x| x).count();
    eprintln!(
        "SHARED members={} leaves={} interacting ordered pairs={pairs} (one R2-R4 pass)",
        members.len(),
        leaves.len()
    );
    let shared = truck_shapeops::boolean::interact::with_mask(mask, || {
        let contacts = stage(Stage::R2, &node, || {
            truck_shapeops::boolean::nary::nary_contact(&leaves)
        })?;
        let fragments = stage(Stage::R3, &node, || {
            let upgrade_timer = StageTimer::start("R3.upgrade_contacts");
            let upgraded = truck_shapeops::boolean::nary::upgrade_contacts(&leaves, &contacts);
            upgrade_timer.finish("");
            truck_shapeops::boolean::nsplit::nary_split(&leaves, &upgraded)
        })?;
        let r4_timer = StageTimer::start("R4.nclassify");
        let signatures = stage(Stage::R4, &node, || {
            truck_shapeops::boolean::nclassify::nary_classify(&fragments, &leaves)
        })?;
        r4_timer.finish_with(|| format!("fragments={}", fragments.len()));
        Ok::<_, Refusal>((fragments, signatures))
    });
    let (fragments, signatures) = match shared {
        Ok(found) => found,
        Err(refusal) => {
            eprintln!("SHARED fallback: the shared pass refused: {refusal:?}");
            return None;
        }
    };
    let mut out = Vec::with_capacity(members.len());
    for (member, f) in members.iter().zip(&fs) {
        let member_node = node_of_csg(member);
        let r5_timer = StageTimer::start("R5.select");
        let selected = stage_r5(&member_node, f, &fragments, &signatures);
        r5_timer.finish("");
        let realized = selected
            .and_then(|selected| {
                stage(Stage::R6, &member_node, || {
                    assemble_with_upstream_attribution(&fragments, &signatures, || {
                        truck_shapeops::boolean::nassemble::nary_assemble_with_leaves(
                            &leaves, &fragments, &selected,
                        )
                    })
                })
            })
            .and_then(|realized| {
                observe_stages(&member_node, &realized)?;
                Ok(realized)
            });
        out.push(realized.ok());
    }
    Some(out)
}

/// The variables an expression reads.
fn collect_vars(expr: &Expr, out: &mut Vec<usize>) {
    match expr {
        Expr::Var(i) => {
            if !out.contains(&(*i as usize)) {
                out.push(*i as usize);
            }
        }
        Expr::Not(inner) => collect_vars(inner, out),
        Expr::And(items) | Expr::Or(items) => {
            for item in items {
                collect_vars(item, out);
            }
        }
    }
}

/// A member's expression with its variables moved past the leaves collected
/// before it.
fn shift_member_expr(expr: &Expr, offset: usize) -> Expr {
    match expr {
        Expr::Var(i) => Expr::Var(*i + offset as u32),
        Expr::Not(inner) => Expr::Not(Box::new(shift_member_expr(inner, offset))),
        Expr::And(items) => Expr::And(items.iter().map(|e| shift_member_expr(e, offset)).collect()),
        Expr::Or(items) => Expr::Or(items.iter().map(|e| shift_member_expr(e, offset)).collect()),
    }
}

/// [`intern_identified_leaves`] over several members' leaves at once,
/// returning the position remap instead of one remapped function.
fn intern_identified_leaves_remap(
    leaves: Vec<(leaf::LeafSolid, csg::LeafIdentity)>,
) -> (Vec<leaf::LeafSolid>, Vec<usize>) {
    dedup_by_identity(leaves)
}

/// The leaf digests of one member (R1 builds; cached per digest).
fn member_digests(member: &Csg) -> Option<Vec<u64>> {
    let node = node_of_csg(member);
    let (leaves, _) = collect_uninterned(member, &node).ok()?;
    Some(leaves.iter().map(leaf::LeafSolid::witness).collect())
}

/// Collects a member's effective R1 `(leaves, f)` (interned, and whole-leaf
/// ROI pruned when active) for exact symmetry/translation matching before
/// subtree materialization.
pub(crate) fn collect_effective(member: &Csg) -> Option<(Vec<leaf::LeafSolid>, BoolFn)> {
    let node = node_of_csg(member);
    let (leaves, f) = collect(member, &node).ok()?;
    if std::env::var_os("LOOK_NO_ROI").is_none() {
        if let Some(pruned) = truck_shapeops::boolean::roi::prune_leaves(&f, &leaves) {
            return Some((pruned.leaves, pruned.f));
        }
    }
    Some((leaves, f))
}

/// Collects the leaves (R1) and the operator's Boolean function from a
/// normalized subtree, interning duplicate leaves by full [`csg::LeafIdentity`]
/// (Authority A2: indexed by fingerprint, confirmed by full [`csg::CanonicalLeafKey`]).
/// Every `BoolFn` variable that named a duplicate is remapped to the survivor's
/// index, so evaluation equivalence (I1) and the recorded leaf order (I2) are
/// preserved by construction. Interning ignores polarity: a leaf read both
/// positive and negated is one variable, so `A - (A & B)` evaluates as `A & !B`.
fn collect(csg: &Csg, node: &NodeId) -> Result<(Vec<leaf::LeafSolid>, BoolFn), Refusal> {
    let (leaves, f) = collect_uninterned_identified(csg, node)?;
    Ok(intern_identified_leaves(leaves, f))
}

/// Collects the leaves in recorded order without interning. Recursive calls use
/// this builder so a parent's `BoolFn` keeps indexing the full recorded leaf
/// list until [`intern_leaves`] remaps it once at the top.
fn collect_uninterned(csg: &Csg, node: &NodeId) -> Result<(Vec<leaf::LeafSolid>, BoolFn), Refusal> {
    let (leaves, f) = collect_uninterned_identified(csg, node)?;
    Ok((leaves.into_iter().map(|(leaf, _)| leaf).collect(), f))
}

fn collect_uninterned_identified(
    csg: &Csg,
    node: &NodeId,
) -> Result<(Vec<(leaf::LeafSolid, csg::LeafIdentity)>, BoolFn), Refusal> {
    match csg {
        Csg::Leaf {
            id, recipe, place, ..
        } => {
            let identity = csg::LeafIdentity::from_leaf(recipe, place);
            let leaf = stage(Stage::R1, node, || {
                materialize::get_or_build_leaf(*id, || leaf::build_leaf(recipe, place))
            })?;
            Ok((vec![(leaf, identity)], BoolFn::new(Expr::Var(0))))
        }
        Csg::Op { f, args, .. } => {
            let mut leaves = Vec::new();
            for arg in args {
                let (sub, _) = collect_uninterned_identified(arg, node)?;
                leaves.extend(sub);
            }
            Ok((leaves, f.clone()))
        }
        // RZ-76: a one-member Compound is the single-solid row and collects as
        // its member (unchanged behavior for single-solid rows). A multi-member
        // Compound has no single `Realized` answer, so this single-solid entry
        // refuses; `realize_solid_set` owns the N-member path and peels the
        // members before this walk. No Boolean is ever formed across members.
        Csg::Compound { members, .. } => match members.as_slice() {
            [member] => collect_uninterned_identified(member, node),
            [] | [_, _, ..] => stage(Stage::R0, node, || {
                Err::<(Vec<(leaf::LeafSolid, csg::LeafIdentity)>, BoolFn), Cause>(not_built(
                    "R0-normalize",
                ))
            }),
        },
    }
}

fn intern_identified_leaves(
    leaves: Vec<(leaf::LeafSolid, csg::LeafIdentity)>,
    f: BoolFn,
) -> (Vec<leaf::LeafSolid>, BoolFn) {
    let (unique, remap) = dedup_by_identity(leaves);
    (unique, BoolFn::new(remap_expr(f.expr(), &remap)))
}

fn dedup_by_identity(
    leaves: Vec<(leaf::LeafSolid, csg::LeafIdentity)>,
) -> (Vec<leaf::LeafSolid>, Vec<usize>) {
    let mut unique: Vec<leaf::LeafSolid> = Vec::with_capacity(leaves.len());
    let mut unique_ids: Vec<csg::LeafIdentity> = Vec::with_capacity(leaves.len());
    let mut buckets: HashMap<u64, Vec<usize>> = HashMap::new();
    let mut remap: Vec<usize> = Vec::with_capacity(leaves.len());
    for (leaf, identity) in leaves {
        let fp = identity.fingerprint;
        let hit = buckets.get(&fp).and_then(|indices| {
            indices
                .iter()
                .copied()
                .find(|&index| unique_ids[index] == identity && unique[index] == leaf)
        });
        match hit {
            Some(index) => remap.push(index),
            None => {
                let index = unique.len();
                buckets.entry(fp).or_default().push(index);
                remap.push(index);
                unique.push(leaf);
                unique_ids.push(identity);
            }
        }
    }
    (unique, remap)
}

/// Keeps the first `LeafSolid` of every digest and remaps the Boolean function's
/// variables onto the survivors. The first-occurrence order is the recorded
/// order, so nothing is reordered or factored (the RZ-61 OCC order-sensitivity
/// is respected by construction).
///
/// Two occurrences with one digest are one point set, so they are one Boolean
/// variable whatever polarity each is read with: `A - (A & B)` evaluates as
/// `A & !B`, and `A - A` as the empty set, by identity rather than by
/// classifying the coincident faces of two copies.
fn intern_leaves(leaves: Vec<leaf::LeafSolid>, f: BoolFn) -> (Vec<leaf::LeafSolid>, BoolFn) {
    let (unique, remap) = dedup_by_digest(leaves);
    (unique, BoolFn::new(remap_expr(f.expr(), &remap)))
}

/// The leaves with one survivor per digest, in first-occurrence order, and the
/// position of each input leaf's survivor.
fn dedup_by_digest(leaves: Vec<leaf::LeafSolid>) -> (Vec<leaf::LeafSolid>, Vec<usize>) {
    let mut unique: Vec<leaf::LeafSolid> = Vec::with_capacity(leaves.len());
    let mut seen: HashMap<u64, Vec<usize>> = HashMap::new();
    let mut remap: Vec<usize> = Vec::with_capacity(leaves.len());
    for leaf in leaves {
        let witness = leaf.witness();
        let hit = seen
            .get(&witness)
            .and_then(|indices| indices.iter().copied().find(|&idx| unique[idx] == leaf));
        match hit {
            Some(index) => remap.push(index),
            None => {
                let index = unique.len();
                seen.entry(witness).or_default().push(index);
                remap.push(index);
                unique.push(leaf);
            }
        }
    }
    (unique, remap)
}

/// Rewrites every variable in an expression through `remap` (the interning
/// substitution). An index outside the recorded leaf list is kept verbatim; the
/// normalized IR never produces one.
fn remap_expr(expr: &Expr, remap: &[usize]) -> Expr {
    match expr {
        Expr::Var(i) => {
            let index = remap.get(*i as usize).copied().unwrap_or(*i as usize);
            Expr::Var(index as u32)
        }
        Expr::Not(inner) => Expr::Not(Box::new(remap_expr(inner, remap))),
        Expr::And(args) => Expr::And(args.iter().map(|arg| remap_expr(arg, remap)).collect()),
        Expr::Or(args) => Expr::Or(args.iter().map(|arg| remap_expr(arg, remap)).collect()),
    }
}

/// Runs one stage with an independent proposition/grade/obligation checker
/// and turns any [`Cause`] into the one typed [`Refusal`] (E-R4).
fn stage<O: StageArtifact>(
    s: Stage,
    node: &NodeId,
    f: impl FnOnce() -> Result<O, Cause>,
) -> Result<O, Refusal> {
    let policy = Policy::default_construction();
    let out = stage_run(
        s,
        node,
        &policy,
        |_| f(),
        |out, pol| out.check_stage(s, pol),
    )?;
    if policy.required_p2_grade == P2GradeRequirement::CertifiedMinimum {
        if let ClaimVerdict::Inconclusive(reason) = out.check_stage(s, &policy) {
            return Err(refusal_from_verdict(
                s,
                node,
                Backing::Inconclusive,
                reason.kind,
                reason.detail,
            ));
        }
        if let ClaimVerdict::Disproven(violation) = out.check_stage(s, &policy) {
            return Err(refusal_from_verdict(
                s,
                node,
                Backing::Disproven,
                violation.kind,
                violation.detail,
            ));
        }
    }
    Ok(out)
}

fn refusal_from_verdict(
    stage: Stage,
    node: &NodeId,
    backing: Backing,
    kind: RefusalKind,
    detail: String,
) -> Refusal {
    let cause = Cause::Local {
        backing,
        kind,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(stage.id().to_string()),
            predicate: Some(detail),
            ..Evidence::default()
        },
        partial: None,
    };
    match stage_run(
        stage,
        node,
        &(),
        |_| Err::<(), Cause>(cause),
        |_, _| ClaimVerdict::Proven(()),
    ) {
        Err(refusal) => refusal,
        Ok(()) => unreachable!("Err cause always turns into Refusal"),
    }
}

fn stage_r5(
    node: &NodeId,
    f: &BoolFn,
    fragments: &truck_shapeops::boolean::nary::Fragments,
    signatures: &truck_shapeops::boolean::nary::Signatures,
) -> Result<truck_shapeops::boolean::nary::Selected, Refusal> {
    let policy = Policy::default_construction();
    stage_run(
        Stage::R5,
        node,
        &(f, fragments, signatures),
        |(f, fragments, signatures)| {
            Ok(truck_shapeops::boolean::select::nary_select(
                f, fragments, signatures,
            ))
        },
        |selected, (f, fragments, signatures)| {
            if signatures.len() == fragments.len() {
                if let Err(err) = truck_shapeops::boolean::checks::check_selected(
                    f, fragments, signatures, selected,
                ) {
                    return ClaimVerdict::Disproven(Violation {
                        kind: RefusalKind::ClaimRefuted,
                        detail: format!("R5 selection violated T2 postcondition: {err:?}"),
                    });
                }
            }
            selected.check_stage(Stage::R5, &policy)
        },
    )
}

fn assemble_with_upstream_attribution(
    fragments: &truck_shapeops::boolean::nary::Fragments,
    signatures: &truck_shapeops::boolean::nary::Signatures,
    f: impl FnOnce() -> Result<Realized, Cause>,
) -> Result<Realized, Cause> {
    let upstream_inconclusive = !signatures.construction_grade().is_certified()
        || fragments
            .iter()
            .any(|frag| !matches!(frag.grade(), P2Grade::Certified));
    f().map(|r| r.with_construction_grade(signatures.construction_grade()))
        .map_err(|cause| {
            if upstream_inconclusive
                && cause.kind() == RefusalKind::AssemblyNonManifold
                && cause.explicit_subject().is_none()
            {
                cause.with_subject(Proposition::SolidAdmissible)
            } else {
                cause
            }
        })
}

trait StageArtifact {
    fn check_stage(&self, stage: Stage, policy: &Policy) -> ClaimVerdict<(), Violation, Reason>;
}

fn check_construction_grade(
    grade: &truck_shapeops::boolean::nary::ConstructionGrade,
    policy: &Policy,
    stage: Stage,
) -> ClaimVerdict<(), Violation, Reason> {
    if !grade.max_eta().is_finite() || grade.max_eta() < 0.0 {
        return ClaimVerdict::Disproven(Violation {
            kind: RefusalKind::NonFinite,
            detail: format!(
                "{} produced invalid construction max_eta {}",
                stage.id(),
                grade.max_eta()
            ),
        });
    }
    if let P2Grade::Snapped { eta } = grade.worst() {
        if !eta.is_finite() || *eta < 0.0 {
            return ClaimVerdict::Disproven(Violation {
                kind: RefusalKind::NonFinite,
                detail: format!("{} produced non-finite snapped eta {eta}", stage.id()),
            });
        }
        if grade.max_eta() < *eta {
            return ClaimVerdict::Disproven(Violation {
                kind: RefusalKind::ClaimRefuted,
                detail: format!(
                    "{} ConstructionGrade inconsistent: snapped eta {eta} > max_eta {}",
                    stage.id(),
                    grade.max_eta()
                ),
            });
        }
    }
    if !grade.satisfies(policy.required_p2_grade) {
        return ClaimVerdict::Inconclusive(Reason {
            kind: RefusalKind::Conditioning,
            detail: format!(
                "{} grade {:?} (max_eta={:.3e}) violates {:?} policy",
                stage.id(),
                grade.worst(),
                grade.max_eta(),
                policy.required_p2_grade
            ),
        });
    }
    ClaimVerdict::Proven(())
}

fn check_cover_residuals(
    cover: &truck_shapeops::boolean::nary::IntersectionCover,
    stage: Stage,
) -> ClaimVerdict<(), Violation, Reason> {
    for (idx, cell) in cover.excluded().iter().enumerate() {
        if cell.witness().stage().is_empty() || cell.witness().detail().is_empty() {
            return ClaimVerdict::Disproven(Violation {
                kind: RefusalKind::ClaimRefuted,
                detail: format!("{} excluded cell {idx} missing witness", stage.id()),
            });
        }
    }
    for (idx, cell) in cover.singular().iter().enumerate() {
        if cell.witness().stage().is_empty() || cell.witness().detail().is_empty() {
            return ClaimVerdict::Disproven(Violation {
                kind: RefusalKind::ClaimRefuted,
                detail: format!("{} singular cell {idx} missing witness", stage.id()),
            });
        }
    }
    ClaimVerdict::Proven(())
}

impl StageArtifact for truck_shapeops::boolean::nary::Contacts {
    fn check_stage(&self, stage: Stage, _policy: &Policy) -> ClaimVerdict<(), Violation, Reason> {
        use truck_shapeops::boolean::nary::PairOutcome;
        for (pair_idx, pair) in self.pairs().iter().enumerate() {
            match pair.outcome() {
                PairOutcome::Certified(chain) => {
                    if chain.is_empty() {
                        return ClaimVerdict::Disproven(Violation {
                            kind: RefusalKind::ClaimRefuted,
                            detail: format!(
                                "R2 pair {pair_idx} marked Certified with empty charts"
                            ),
                        });
                    }
                    for (chart_idx, chart) in chain.charts().iter().enumerate() {
                        let (lo, hi) = chart.jacobian_interval();
                        let nonsingular = lo.is_finite()
                            && hi.is_finite()
                            && ((lo > 0.0 && hi > 0.0) || (lo < 0.0 && hi < 0.0));
                        if !nonsingular || !(chart.existence().contraction() < 1.0) {
                            return ClaimVerdict::Inconclusive(Reason {
                                kind: RefusalKind::Conditioning,
                                detail: format!(
                                    "R2 pair {pair_idx} chart {chart_idx} lacks certified regular witness"
                                ),
                            });
                        }
                    }
                }
                PairOutcome::Unresolved(w) | PairOutcome::Refused(w) => {
                    if w.stage().is_empty() || w.detail().is_empty() {
                        return ClaimVerdict::Disproven(Violation {
                            kind: RefusalKind::ClaimRefuted,
                            detail: format!(
                                "R2 non-certified pair {pair_idx} missing residual witness"
                            ),
                        });
                    }
                }
            }
        }
        check_cover_residuals(self.cover(), stage)
    }
}

impl StageArtifact for truck_shapeops::boolean::nary::Fragments {
    fn check_stage(&self, stage: Stage, policy: &Policy) -> ClaimVerdict<(), Violation, Reason> {
        for (idx, frag) in self.fragments().iter().enumerate() {
            if let Some(geom) = frag.geometry() {
                if !geom
                    .vertices()
                    .iter()
                    .all(|p| p.iter().all(|c| c.is_finite()))
                {
                    return ClaimVerdict::Disproven(Violation {
                        kind: RefusalKind::NonFinite,
                        detail: format!("R3 fragment {idx} has non-finite vertex coordinates"),
                    });
                }
                if geom.loops().is_empty()
                    || geom
                        .loops()
                        .iter()
                        .any(|lp| lp.len() < 3 || lp.iter().any(|&vi| vi >= geom.vertices().len()))
                {
                    return ClaimVerdict::Disproven(Violation {
                        kind: RefusalKind::ClaimRefuted,
                        detail: format!("R3 fragment {idx} has degenerate or out-of-range loop"),
                    });
                }
            }
            match frag.grade() {
                P2Grade::Certified => {}
                P2Grade::Snapped { eta } => {
                    if !eta.is_finite() || *eta < 0.0 {
                        return ClaimVerdict::Disproven(Violation {
                            kind: RefusalKind::NonFinite,
                            detail: format!("R3 fragment {idx} has invalid snapped eta {eta}"),
                        });
                    }
                    if policy.required_p2_grade == P2GradeRequirement::CertifiedMinimum {
                        return ClaimVerdict::Inconclusive(Reason {
                            kind: RefusalKind::Conditioning,
                            detail: format!(
                                "R3 fragment {idx} grade Snapped({eta:.3e}) violates CertifiedMinimum"
                            ),
                        });
                    }
                }
                P2Grade::FloatDecided => {
                    if policy.required_p2_grade == P2GradeRequirement::CertifiedMinimum {
                        return ClaimVerdict::Inconclusive(Reason {
                            kind: RefusalKind::Conditioning,
                            detail: format!(
                                "R3 fragment {idx} grade FloatDecided violates CertifiedMinimum"
                            ),
                        });
                    }
                }
            }
        }
        if let Some(cover) = self.cover() {
            let verdict = check_cover_residuals(cover, stage);
            if !matches!(verdict, ClaimVerdict::Proven(())) {
                return verdict;
            }
        }
        ClaimVerdict::Proven(())
    }
}

impl StageArtifact for truck_shapeops::boolean::nary::Signatures {
    fn check_stage(&self, stage: Stage, policy: &Policy) -> ClaimVerdict<(), Violation, Reason> {
        check_construction_grade(self.construction_grade(), policy, stage)
    }
}

impl StageArtifact for truck_shapeops::boolean::nary::Selected {
    fn check_stage(&self, _stage: Stage, _policy: &Policy) -> ClaimVerdict<(), Violation, Reason> {
        ClaimVerdict::Proven(())
    }
}

impl StageArtifact for Realized {
    fn check_stage(&self, stage: Stage, policy: &Policy) -> ClaimVerdict<(), Violation, Reason> {
        let grade_verdict = check_construction_grade(self.construction_grade(), policy, stage);
        if !matches!(grade_verdict, ClaimVerdict::Proven(())) {
            return grade_verdict;
        }
        if !self.residuals().is_empty()
            && policy.required_p2_grade == P2GradeRequirement::CertifiedMinimum
        {
            return ClaimVerdict::Inconclusive(Reason {
                kind: RefusalKind::Conditioning,
                detail: format!(
                    "{} carries {} unresolved residual(s) under CertifiedMinimum policy",
                    stage.id(),
                    self.residuals().len()
                ),
            });
        }
        let Some(boundary) = self.assembled() else {
            return ClaimVerdict::Disproven(Violation {
                kind: RefusalKind::AssemblyNonManifold,
                detail: "R6 realized solid carries no assembled boundary".to_string(),
            });
        };
        if boundary.faces().is_empty() {
            return ClaimVerdict::Disproven(Violation {
                kind: RefusalKind::AssemblyNonManifold,
                detail: "R6 assembled boundary has zero faces".to_string(),
            });
        }
        if !boundary
            .vertices()
            .iter()
            .all(|v| v.iter().all(|c| c.is_finite()))
        {
            return ClaimVerdict::Disproven(Violation {
                kind: RefusalKind::NonFinite,
                detail: "R6 assembled boundary contains non-finite vertex coordinates".to_string(),
            });
        }
        let n_verts = boundary.vertices().len();
        for (fi, face) in boundary.faces().iter().enumerate() {
            for lp in face.all_loops() {
                if lp.len() < 3 || lp.iter().any(|&vi| vi >= n_verts) {
                    return ClaimVerdict::Disproven(Violation {
                        kind: RefusalKind::AssemblyNonManifold,
                        detail: format!(
                            "R6 face {fi} carries degenerate or out-of-range vertex loop"
                        ),
                    });
                }
            }
        }
        ClaimVerdict::Proven(())
    }
}

fn verdict_from_cause(cause: &Cause) -> ClaimVerdict<(), Violation, Reason> {
    let ev = cause.evidence();
    let detail = ev
        .predicate
        .or(ev.residual)
        .unwrap_or_else(|| format!("{:?}", cause.kind()));
    match cause.backing() {
        Backing::Disproven => ClaimVerdict::Disproven(Violation {
            kind: cause.kind(),
            detail,
        }),
        Backing::Inconclusive | Backing::NotBuilt => ClaimVerdict::Inconclusive(Reason {
            kind: cause.kind(),
            detail,
        }),
    }
}

impl StageArtifact for observe::facts::DeferredFacts<'_> {
    fn check_stage(&self, stage: Stage, policy: &Policy) -> ClaimVerdict<(), Violation, Reason> {
        match self.force() {
            Ok(facts) => facts.check_stage(stage, policy),
            Err(cause) => verdict_from_cause(cause),
        }
    }
}

impl StageArtifact for observe::mesh::DeferredMesh<'_> {
    fn check_stage(&self, stage: Stage, policy: &Policy) -> ClaimVerdict<(), Violation, Reason> {
        match self.force() {
            Ok(mesh) => mesh.check_stage(stage, policy),
            Err(cause) => verdict_from_cause(cause),
        }
    }
}

impl StageArtifact for observe::facts::Facts {
    fn check_stage(&self, _stage: Stage, _policy: &Policy) -> ClaimVerdict<(), Violation, Reason> {
        if self.faces() == 0 {
            return ClaimVerdict::Disproven(Violation {
                kind: RefusalKind::ClaimRefuted,
                detail: "R7 measured zero faces on realized boundary".to_string(),
            });
        }
        if !self.volume().is_finite() {
            return ClaimVerdict::Disproven(Violation {
                kind: RefusalKind::NonFinite,
                detail: "R7 measured non-finite volume".to_string(),
            });
        }
        let bbox = self.bbox();
        for axis in 0..3 {
            if !(bbox[0][axis].is_finite()
                && bbox[1][axis].is_finite()
                && bbox[0][axis] <= bbox[1][axis])
            {
                return ClaimVerdict::Disproven(Violation {
                    kind: RefusalKind::ClaimRefuted,
                    detail: "R7 measured invalid bounding box".to_string(),
                });
            }
        }
        ClaimVerdict::Proven(())
    }
}

impl StageArtifact for observe::mesh::Mesh {
    fn check_stage(&self, _stage: Stage, _policy: &Policy) -> ClaimVerdict<(), Violation, Reason> {
        if self.triangles() == 0 {
            return ClaimVerdict::Disproven(Violation {
                kind: RefusalKind::ClaimRefuted,
                detail: "R8 tessellation produced zero triangles".to_string(),
            });
        }
        if !self.watertight() {
            return ClaimVerdict::Disproven(Violation {
                kind: RefusalKind::ClaimRefuted,
                detail: "R8 tessellation is not watertight".to_string(),
            });
        }
        ClaimVerdict::Proven(())
    }
}

impl StageArtifact for leaf::LeafSolid {
    fn check_stage(&self, _stage: Stage, _policy: &Policy) -> ClaimVerdict<(), Violation, Reason> {
        let boundary = self.boundary();
        if boundary.faces().is_empty() {
            return ClaimVerdict::Disproven(Violation {
                kind: RefusalKind::LeafComplexInvalid,
                detail: "R1 leaf solid has zero faces".to_string(),
            });
        }
        if !boundary
            .vertices()
            .iter()
            .all(|v| v.iter().all(|c| c.is_finite()))
        {
            return ClaimVerdict::Disproven(Violation {
                kind: RefusalKind::NonFinite,
                detail: "R1 leaf solid contains non-finite vertex coordinates".to_string(),
            });
        }
        ClaimVerdict::Proven(())
    }
}

impl StageArtifact for () {
    fn check_stage(&self, _stage: Stage, _policy: &Policy) -> ClaimVerdict<(), Violation, Reason> {
        ClaimVerdict::Proven(())
    }
}

impl StageArtifact for (Vec<(leaf::LeafSolid, csg::LeafIdentity)>, BoolFn) {
    fn check_stage(&self, _stage: Stage, _policy: &Policy) -> ClaimVerdict<(), Violation, Reason> {
        ClaimVerdict::Proven(())
    }
}

/// Integration-test seam to run [`stage`] directly on a [`Realized`] output
/// under the ambient [`Policy`] so tests can verify `stage()` is not a dummy
/// `ClaimVerdict::Proven(())` stub.
#[doc(hidden)]
pub fn verify_realized_through_stage(
    node: &NodeId,
    realized: Realized,
) -> Result<Realized, Refusal> {
    stage(Stage::R6, node, || Ok(realized))
}

/// Integration-test seam to run [`stage`] directly on [`observe::facts::Facts`]
/// or [`observe::mesh::Mesh`] checks via `realize_tree` / `stage`.
#[doc(hidden)]
pub fn verify_r6_assembly_attribution(
    node: &NodeId,
    fragments: &truck_shapeops::boolean::nary::Fragments,
    signatures: &truck_shapeops::boolean::nary::Signatures,
    cause: Cause,
) -> Result<Realized, Refusal> {
    stage(Stage::R6, node, || {
        assemble_with_upstream_attribution(fragments, signatures, || Err(cause))
    })
}

/// The R0 postcondition (T4/T1): `eval(normalize(t), p) == eval_tree(t, p)` and
/// no `Op` has an `Op` child. The probes are derived from the recorded tree's
/// leaf origins; an unsupported membership class is equal only when both sides
/// refuse with the same `NotBuilt`, never treated as fabricated agreement.
// @check check_normalized
pub fn check_normalized(out: &Csg, input: &TreeNode) -> ClaimVerdict<(), Violation, Reason> {
    if has_nested_op(out) {
        return ClaimVerdict::Disproven(Violation {
            kind: RefusalKind::ClaimRefuted,
            detail: "R0 left an Op over an Op child; the normalized form must be flat".to_string(),
        });
    }
    if let (Csg::Compound { members, .. }, TreeNode::Group { group, .. }) = (out, input) {
        if members.len() == group.len() {
            for (member, child) in members.iter().zip(group.iter()) {
                let verdict = check_normalized(member, child);
                if !matches!(verdict, ClaimVerdict::Proven(())) {
                    return verdict;
                }
            }
            return ClaimVerdict::Proven(());
        }
    }
    for point in sample_points(input) {
        let normalized = csg::eval(out, point);
        let recorded = csg::eval_tree(input, point);
        if normalized != recorded {
            return ClaimVerdict::Disproven(Violation {
                kind: RefusalKind::ClaimRefuted,
                detail: format!(
                    "R0 round trip disagrees at {point:?}: normalize={normalized:?}, \
                     tree={recorded:?}"
                ),
            });
        }
    }
    ClaimVerdict::Proven(())
}

/// Whether any `Op` node has an `Op` child. `Compound` structure is preserved by
/// N4, so its members are visited without treating the compound itself as an
/// operator child.
fn has_nested_op(csg: &Csg) -> bool {
    match csg {
        Csg::Op { args, .. } => args.iter().any(|arg| match arg {
            Csg::Op { .. } => true,
            Csg::Leaf { .. } | Csg::Compound { .. } => has_nested_op(arg),
        }),
        Csg::Compound { members, .. } => members.iter().any(has_nested_op),
        Csg::Leaf { .. } => false,
    }
}

/// Deterministic probes for the R0 round trip: each recorded leaf origin plus a
/// small fixed stencil around it. Stencils are origin-local so translated rows
/// are sampled where their leaves actually sit.
fn sample_points(tree: &TreeNode) -> Vec<[f64; 3]> {
    const STENCIL: [[f64; 3]; 7] = [
        [0.0, 0.0, 0.0],
        [0.25, 0.0, 0.0],
        [-0.25, 0.0, 0.0],
        [0.0, 0.25, 0.0],
        [0.0, -0.25, 0.0],
        [0.0, 0.0, 0.25],
        [0.0, 0.0, -0.25],
    ];
    let mut origins = Vec::new();
    collect_sample_origins(tree, &mut origins);
    if origins.is_empty() {
        return vec![[0.0, 0.0, 0.0]];
    }
    let mut samples = Vec::with_capacity(origins.len() * STENCIL.len());
    for origin in origins {
        for offset in STENCIL {
            samples.push([
                origin[0] + offset[0],
                origin[1] + offset[1],
                origin[2] + offset[2],
            ]);
        }
    }
    samples
}

/// Collects every recorded part origin, descending through booleans, fillets
/// and groups.
fn collect_sample_origins(tree: &TreeNode, out: &mut Vec<[f64; 3]>) {
    match tree {
        TreeNode::Part { part } => out.push([part.x, part.y, part.z]),
        TreeNode::Boolean { boolean, .. } => {
            collect_sample_origins(&boolean.a, out);
            collect_sample_origins(&boolean.b, out);
        }
        TreeNode::Fillet { fillet } => collect_sample_origins(&fillet.base, out),
        TreeNode::BlendRewrite { blend_rewrite } => {
            collect_sample_origins(&blend_rewrite.base, out)
        }
        TreeNode::ShellRewrite { shell_rewrite } => {
            collect_sample_origins(&shell_rewrite.base, out)
        }
        TreeNode::Group { group, .. } => {
            for child in group {
                collect_sample_origins(child, out);
            }
        }
        TreeNode::SkipMarker { .. } => {}
    }
}

/// The content [`NodeId`] of a normalized subtree (its producer filled it in).
fn node_of_csg(csg: &Csg) -> NodeId {
    let id: CsgNodeId = match csg {
        Csg::Leaf { id, .. } | Csg::Op { id, .. } | Csg::Compound { id, .. } => *id,
    };
    NodeId::new(*id.bytes())
}

/// The R0 entry has no content id yet (normalization is what mints it), so the
/// refusal carries the zero id and the owning link rides `evidence.residual`.
fn node_of_tree() -> NodeId {
    NodeId::new([0u8; 32])
}

/// What decides a realization besides the tree: the construction policy in
/// force and every `LOOK_*` switch that does more than observe. Caches of
/// realizations key on it, so a changed tolerance or switch is a miss.
pub(crate) fn decision_context() -> u64 {
    let policy = truck_epistemics::Policy::default_construction();
    let vars = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.to_string_lossy().into_owned())));
    decision_context_from_policy_and_vars(&policy, vars)
}

fn decision_context_from_policy_and_vars(
    policy: &truck_epistemics::Policy,
    vars: impl Iterator<Item = (String, String)>,
) -> u64 {
    let observe = |name: &str| {
        (name.contains("DIAG") && name != "LOOK_DIAG")
            || name.contains("TIMING")
            || name == "LOOK_MEMBER_THREADS"
            || name == "LOOK_NO_REALIZE_CACHE"
    };
    let mut switches: Vec<(String, String)> = vars
        .filter(|(k, _)| k.starts_with("LOOK_") && !observe(k))
        .collect();
    switches.sort();
    let policy = serde_json::to_string(policy).unwrap_or_default();
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    let mut eat = |bytes: &[u8]| {
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h ^= 0xff;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };
    eat(policy.as_bytes());
    for (k, v) in &switches {
        eat(k.as_bytes());
        eat(v.as_bytes());
    }
    h
}

type Memo = Mutex<HashMap<(NodeId, u64), Result<Realized, Refusal>>>;

fn memo() -> &'static Memo {
    static MEMO: OnceLock<Memo> = OnceLock::new();
    MEMO.get_or_init(|| Mutex::new(HashMap::new()))
}

std::thread_local! {
    static LAST_MEMO_HIT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn memo_get(node: &NodeId) -> Option<Result<Realized, Refusal>> {
    let key = (*node, decision_context());
    let hit = memo().lock().ok().and_then(|m| m.get(&key).cloned());
    LAST_MEMO_HIT.with(|flag| flag.set(hit.is_some()));
    hit
}

fn memo_put(node: NodeId, outcome: Result<Realized, Refusal>) {
    let key = (node, decision_context());
    if let Ok(mut m) = memo().lock() {
        m.insert(key, outcome);
    }
}

#[cfg(test)]
fn memo_contains(node: &NodeId) -> bool {
    let key = (*node, decision_context());
    memo().lock().ok().is_some_and(|m| m.contains_key(&key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bd_bridge::{BooleanNode, PartSpec, SolidSpec, TreeNode};
    use crate::facade::ModeValue;
    use truck_shapeops::boolean::boolfn::Signature;

    fn analytic_box_at(x: f64) -> TreeNode {
        TreeNode::Part {
            part: PartSpec {
                scale: None,
                solid: SolidSpec::Box {
                    length: 2.0,
                    width: 2.0,
                    height: 2.0,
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

    fn analytic_box() -> TreeNode {
        analytic_box_at(0.0)
    }

    #[test]
    fn a_cylinder_touching_a_non_convex_cap_along_its_seam_constructs() {
        // A radius-12 cylinder (z -97..-81) whose seam ruling x = -319, y = 139
        // lies on the planar cap of a prism with reflex profile corners. The
        // cylinder only touches the cap, so the intersection keeps the
        // cylinder above the prism floor z = -95 and the cut keeps the rest.
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("cylinder_tangent_reflex_cap_intersect.tree.json");
        let text = std::fs::read_to_string(&path).expect("tangent cap fixture");
        let tree: TreeNode = serde_json::from_str(&text).expect("recorded tree");
        let area = std::f64::consts::PI * 144.0;
        let inside = solid_set_facts(&realize_tree(&tree).expect("the intersection constructs"));
        assert!(
            (inside.volume - area * 14.0).abs() < 1.0e-6 * area,
            "{}",
            inside.volume
        );
        let mut cut = serde_json::to_value(&tree).expect("tree serializes");
        cut["boolean"]["mode"] = serde_json::json!("subtract");
        let cut: TreeNode = serde_json::from_value(cut).expect("subtract tree");
        let outside = solid_set_facts(&realize_tree(&cut).expect("the cut constructs"));
        assert!(
            (outside.volume - area * 2.0).abs() < 1.0e-6 * area,
            "{}",
            outside.volume
        );
    }

    #[test]
    fn cached_facts_equal_freshly_computed_facts() {
        // Two 2 mm cubes overlapping by half: 8 + 8 - 4 = 12 mm^3.
        let tree = boolean(ModeValue::Add, analytic_box(), analytic_box_at(1.0));
        let key = serde_json::to_string(&tree).expect("tree serializes");
        let fresh = solid_set_facts(&realize_tree(&tree).expect("union realizes"));
        let first = query::realize_facts_cached(&key, &tree).expect("facts");
        let again = query::realize_facts_cached(&key, &tree).expect("cached facts");
        assert_eq!(first, fresh);
        assert_eq!(again, fresh);
        assert!((fresh.volume - 12.0).abs() < 1.0e-9, "{}", fresh.volume);
    }

    fn boolean(mode: ModeValue, a: TreeNode, b: TreeNode) -> TreeNode {
        TreeNode::Boolean {
            boolean: BooleanNode {
                mode,
                a: Box::new(a),
                b: Box::new(b),
                label: None,
                color: None,
            },
            placement: None,
        }
    }

    #[test]
    fn the_composed_analytic_row_constructs_and_v6_agrees() {
        // The default-on pipeline's composed analytic row: a plain recorded
        // leaf (no door flag involved at this layer) constructs end to end and
        // the independent V6 cross-engine check agrees with Facts.
        let tree = analytic_box();
        let first = realize_tree(&tree).expect("the analytic row constructs");
        let second = realize_tree(&tree).expect("the second run constructs");
        assert_eq!(
            first.witness(),
            second.witness(),
            "the realized identity is deterministic"
        );
        let report = v6_volume_check(&tree).expect("V6 runs on the constructed row");
        assert_eq!(report.intersects, Some(true), "{report:?}");
        assert_eq!(report.skipped, None, "{report:?}");
        let funnel = report.funnel.expect("the funnel answered");
        let facts = report.facts_volume.expect("the facts engine answered");
        assert!(
            funnel[0] <= facts && facts <= funnel[1],
            "V6 intersection: {report:?}"
        );
        assert!((facts - 8.0).abs() < 1e-9, "the box volume is 8: {facts}");
        assert_eq!(first.assembled().is_some(), true);
    }

    #[test]
    fn collect_interns_identical_leaves_and_preserves_the_boolean() {
        let tree = boolean(ModeValue::Add, analytic_box(), analytic_box());
        let csg = csg::normalize_tree(&tree).expect("the duplicate box row normalizes");
        let node = node_of_tree();
        let (raw_leaves, raw_f) =
            collect_uninterned(&csg, &node).expect("both recorded leaves build");
        assert_eq!(raw_leaves.len(), 2, "the recorded row has two occurrences");
        let (leaves, f) = collect(&csg, &node).expect("interning builds the row");
        assert_eq!(leaves.len(), 1, "one LeafSolid survives per digest");
        assert_eq!(leaves[0].witness(), raw_leaves[0].witness());
        assert_eq!(leaves[0].boundary(), raw_leaves[0].boundary());
        assert_eq!(f.arity(), 1, "both variables share the survivor's index");
        for inside in [false, true] {
            let before = raw_f.eval(&Signature::from_bits(&[inside, inside]));
            let after = f.eval(&Signature::from_bits(&[inside]));
            assert_eq!(before, after, "interning preserves evaluation at {inside}");
        }

        // The classifier sees the difference: the recorded pair is the
        // COINCIDENT class, while the interned row has no coincident cell.
        let raw_contacts = truck_shapeops::boolean::contact::nary_contact(&raw_leaves)
            .expect("the duplicate box pair reaches R2");
        let raw_coincident = raw_contacts
            .cover()
            .excluded()
            .iter()
            .filter(|cell| {
                cell.witness()
                    .detail()
                    .contains("coincides with another input leaf")
            })
            .count();
        assert!(
            raw_coincident > 0,
            "the uninterned pair must be the COINCIDENT class"
        );
        let contacts = truck_shapeops::boolean::contact::nary_contact(&leaves)
            .expect("the interned row reaches R2");
        assert_eq!(
            contacts
                .cover()
                .excluded()
                .iter()
                .filter(|cell| {
                    cell.witness()
                        .detail()
                        .contains("coincides with another input leaf")
                })
                .count(),
            0,
            "the interned row has no COINCIDENT pair"
        );
    }

    #[test]
    fn mixed_polarity_duplicates_share_one_leaf() {
        // A - A reads one digest positively and negatively: one point set, so
        // one leaf and one variable.
        let tree = boolean(ModeValue::Subtract, analytic_box(), analytic_box());
        let csg = csg::normalize_tree(&tree).expect("the self-difference normalizes");
        let (leaves, f) = collect(&csg, &node_of_tree()).expect("the row collects");
        assert_eq!(leaves.len(), 1, "both occurrences are one leaf");
        assert_eq!(f.arity(), 1, "the expression reads one variable");
    }

    #[test]
    fn subtracting_a_shape_s_own_slice_equals_subtracting_the_slicer() {
        // A - (A & B) is A - B. The subtrahend's faces lie on A's own faces;
        // with one shared leaf they are decided by identity, not by
        // classifying coincident faces of two copies.
        let a = boolean(ModeValue::Subtract, analytic_box(), analytic_box_at(1.5));
        let b = analytic_box_at(-1.5);
        let peeled = boolean(
            ModeValue::Subtract,
            a.clone(),
            boolean(ModeValue::Intersect, a.clone(), b.clone()),
        );
        let direct = boolean(ModeValue::Subtract, a, b);
        let peeled = solid_set_facts(&realize_tree(&peeled).expect("A - (A & B) constructs"));
        let direct = solid_set_facts(&realize_tree(&direct).expect("A - B constructs"));
        assert!((peeled.volume - direct.volume).abs() <= 1.0e-9 * direct.volume.abs().max(1.0));
        // A = [-1, 0.5] x [-1, 1]^2, B = [-2.5, -0.5] x [-1, 1]^2: A - B is a 1x2x2 slab.
        assert!((direct.volume - 4.0).abs() < 1.0e-9, "{}", direct.volume);
    }

    #[test]
    fn the_decision_context_moves_with_the_policy_and_the_switches() {
        let base = decision_context();
        let tight = truck_epistemics::Policy::with_budget(0.003).expect("a valid budget");
        let under_policy = truck_epistemics::with_construction_policy(tight, decision_context);
        assert_ne!(base, under_policy);
        // An observation-only switch does not move it.
        // SAFETY: test-only variables no other code reads.
        unsafe { std::env::set_var("LOOK_DIAG_CONTEXT_PROBE", "1") };
        assert_eq!(decision_context(), base);
        unsafe { std::env::set_var("LOOK_CONTEXT_PROBE_SWITCH", "1") };
        let switched = decision_context();
        unsafe { std::env::remove_var("LOOK_CONTEXT_PROBE_SWITCH") };
        unsafe { std::env::remove_var("LOOK_DIAG_CONTEXT_PROBE") };
        assert_ne!(switched, base);
    }

    #[test]
    fn a_mirrored_and_scaled_boolean_keeps_its_scale() {
        let inner = boolean(ModeValue::Add, analytic_box(), analytic_box_at(1.5));
        let mut placed = inner.clone();
        if let TreeNode::Boolean { placement, .. } = &mut placed {
            *placement = Some(crate::bd_bridge::Placement {
                mirror: Some("x".to_string()),
                scale: Some([2.0, 1.0, 1.0]),
                ..Default::default()
            });
        }
        let plain = solid_set_facts(&realize_tree(&inner).expect("the union constructs"));
        let placed = solid_set_facts(&realize_tree(&placed).expect("the placed union constructs"));
        assert!(
            (placed.volume - 2.0 * plain.volume).abs() <= 1.0e-9 * plain.volume,
            "scaled {} vs unscaled {}",
            placed.volume,
            plain.volume
        );
    }

    #[test]
    fn placed_copies_of_one_rewrite_are_different_leaves() {
        // Two disjoint placements of one filleted box: interning must not
        // merge them, so the union holds both copies.
        let fixture = |name: &str| -> TreeNode {
            let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests")
                .join("fixtures")
                .join(name);
            serde_json::from_str(&std::fs::read_to_string(&path).expect("fixture")).expect("tree")
        };
        let one = solid_set_facts(
            &realize_tree(&fixture("placed_fillet_copy.tree.json")).expect("one copy constructs"),
        );
        let two = solid_set_facts(
            &realize_tree(&fixture("placed_fillet_copies_union.tree.json"))
                .expect("two copies construct"),
        );
        assert!(
            (two.volume - 2.0 * one.volume).abs() <= 1.0e-9 * one.volume,
            "two copies {} vs one copy {}",
            two.volume,
            one.volume
        );
    }

    /// RZ-74 supersedes the RZ-59 pin. RZ-61's owner decision is explicit: the
    /// duplicate is LOAD-BEARING - removing either occurrence moves the
    /// constructed solid, and factoring the shared subtraction out of the union
    /// changes the OCC reference result (order-sensitive). Interning therefore
    /// shares only the identical `LeafSolid` and keeps BOTH Boolean variable
    /// occurrences; the pair is now one leaf, so the COINCIDENT class cannot
    /// fire on it.
    #[test]
    fn the_engine_cover_core_fixture_interns_the_exact_duplicate_leaf_pair() {
        fn occurrences(csg: &Csg) -> usize {
            match csg {
                Csg::Leaf { .. } => 1,
                Csg::Op { args, .. } => args.iter().map(occurrences).sum(),
                Csg::Compound { members, .. } => members.iter().map(occurrences).sum(),
            }
        }

        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("corpus")
            .join("ttc")
            .join("trees")
            .join("f1")
            .join("fixtures")
            .join("engine_cover_core.json");
        let text = std::fs::read_to_string(&path).expect("engine core fixture");
        let tree: TreeNode = serde_json::from_str(&text).expect("recorded tree");
        let csg = csg::normalize_tree(&tree).expect("normalizes");
        assert_eq!(
            occurrences(&csg),
            21,
            "the recorded row has 21 leaf occurrences"
        );

        let node = node_of_tree();
        let (built, f) = collect(&csg, &node).expect("the interned engine-cover row collects");
        assert_eq!(
            built.len(),
            20,
            "the two sill occurrences share one interned leaf"
        );
        assert_eq!(
            f.arity(),
            20,
            "the Boolean function reads the interned leaves"
        );
        let mut witnesses: Vec<u64> = built.iter().map(|leaf| leaf.witness()).collect();
        witnesses.sort_unstable();
        witnesses.dedup();
        assert_eq!(witnesses.len(), built.len(), "one LeafSolid per digest");

        // RZ-70 stage 2: the trim composition changed the authored boundary
        // from the chord prism (8 faces / 8 vertices, digest
        // 0x4819_9b1d_1ef1_af17) to the recorded trimmed prism (143 faces /
        // 98 vertices). This is a designed representation change: the same
        // authored net plus trim curve is now the realized leaf.
        assert_eq!(built[2].witness(), 0xfe6f_9fb4_ea38_03d0);
        assert_eq!(built[2].boundary().faces().len(), 143);
        assert_eq!(built[2].boundary().vertices().len(), 98);

        // R2 no longer sees the identical pair: the interned input carries one
        // LeafSolid per digest, so there is no equal pair left to classify as
        // COINCIDENT. The full R2-R6 walk then reaches the row's next frontier
        // (the shared trace-crossed class); this pin is the CLASSIFIER
        // observation, kept fast by not walking every face pair here.
    }

    #[test]
    fn the_normalization_checker_proves_the_round_trip_and_rejects_a_wrong_normalize() {
        let tree = boolean(ModeValue::Add, analytic_box_at(-1.0), analytic_box_at(1.0));
        let csg = csg::normalize_tree(&tree).expect("the two-box row normalizes");
        assert!(matches!(
            check_normalized(&csg, &tree),
            ClaimVerdict::Proven(())
        ));

        // A deliberately wrong normalize: the union's operator is changed to an
        // intersection, so the certified sample at the left box's origin differs.
        let mut wrong = csg.clone();
        match &mut wrong {
            Csg::Op { f, .. } => {
                *f = BoolFn::new(Expr::And(vec![Expr::Var(0), Expr::Var(1)]));
            }
            Csg::Leaf { .. } | Csg::Compound { .. } => panic!("the row must normalize to one Op"),
        }
        assert!(
            matches!(
                check_normalized(&wrong, &tree),
                ClaimVerdict::Disproven(Violation { .. })
            ),
            "a wrong normalize must fail the R0 checker"
        );

        // The structural half: an Op directly over an Op child is not flat.
        let id = match &csg {
            Csg::Op { id, .. } => *id,
            Csg::Leaf { .. } | Csg::Compound { .. } => panic!("the row is one Op"),
        };
        let nested = Csg::Op {
            id,
            f: BoolFn::new(Expr::Var(0)),
            args: vec![csg],
        };
        assert!(
            matches!(
                check_normalized(&nested, &tree),
                ClaimVerdict::Disproven(Violation { .. })
            ),
            "an Op over an Op child must fail the R0 checker"
        );
    }

    #[test]
    fn placed_shelled_copies_of_one_rewrite_are_different_leaves() {
        use crate::bd_bridge::{Placement, ShellRewriteNode};
        let base_box = TreeNode::Part {
            part: PartSpec {
                scale: None,
                solid: SolidSpec::Box {
                    length: 10.0,
                    width: 8.0,
                    height: 6.0,
                },
                x: 0.0,
                y: 0.0,
                z: 0.0,
                rz: 0.0,
                rotation: None,
                mirror: None,
                label: None,
                color: None,
            },
        };
        let make_copy = |x: f64| TreeNode::ShellRewrite {
            shell_rewrite: ShellRewriteNode {
                base: Box::new(base_box.clone()),
                thickness: -1.0,
                opening_faces: Vec::new(),
                mode: Some("global_miter".to_string()),
                placement: Some(Placement {
                    x,
                    y: 0.0,
                    z: 0.0,
                    rz: 0.0,
                    rotation: None,
                    mirror: None,
                    scale: None,
                }),
                label: None,
                color: None,
            },
        };
        let single = make_copy(-30.0);
        let union = boolean(ModeValue::Add, make_copy(-30.0), make_copy(30.0));
        let one = solid_set_facts(&realize_tree(&single).expect("single shelled copy realizes"));
        let two = solid_set_facts(&realize_tree(&union).expect("disjoint shelled union realizes"));
        assert!(one.exact_available);
        assert!(two.exact_available);
        assert!(
            (two.volume - 2.0 * one.volume).abs() <= 1.0e-6 * one.volume,
            "two shelled copies {} vs 2 * {}",
            two.volume,
            one.volume
        );
    }

    #[test]
    fn dedup_by_identity_does_not_merge_colliding_fingerprints() {
        let b1 = leaf::build_leaf(
            &csg::Recipe::Solid(SolidSpec::Box {
                length: 2.0,
                width: 2.0,
                height: 2.0,
            }),
            &match csg::normalize_tree(&analytic_box_at(-5.0)).expect("normalizes") {
                Csg::Leaf { place, .. } => place,
                _ => panic!("expected leaf"),
            },
        )
        .expect("leaf 1");
        let b2 = leaf::build_leaf(
            &csg::Recipe::Solid(SolidSpec::Box {
                length: 2.0,
                width: 2.0,
                height: 2.0,
            }),
            &match csg::normalize_tree(&analytic_box_at(5.0)).expect("normalizes") {
                Csg::Leaf { place, .. } => place,
                _ => panic!("expected leaf"),
            },
        )
        .expect("leaf 2");
        let k1 = csg::CanonicalLeafKey::from_leaf(
            &csg::Recipe::Solid(SolidSpec::Box {
                length: 2.0,
                width: 2.0,
                height: 2.0,
            }),
            &match csg::normalize_tree(&analytic_box_at(-5.0)).expect("normalizes") {
                Csg::Leaf { place, .. } => place,
                _ => panic!("expected leaf"),
            },
        );
        let k2 = csg::CanonicalLeafKey::from_leaf(
            &csg::Recipe::Solid(SolidSpec::Box {
                length: 2.0,
                width: 2.0,
                height: 2.0,
            }),
            &match csg::normalize_tree(&analytic_box_at(5.0)).expect("normalizes") {
                Csg::Leaf { place, .. } => place,
                _ => panic!("expected leaf"),
            },
        );
        let id1 = csg::LeafIdentity::with_fingerprint_for_test(0x1122_3344_5566_7788, k1);
        let id2 = csg::LeafIdentity::with_fingerprint_for_test(0x1122_3344_5566_7788, k2);
        let (unique, remap) = dedup_by_identity(vec![(b1, id1), (b2, id2)]);
        assert_eq!(unique.len(), 2, "colliding fingerprints must not merge");
        assert_eq!(remap, vec![0, 1]);
    }

    #[test]
    fn decision_context_covers_survey_diag_and_surface_tol() {
        let default_policy = truck_epistemics::Policy::default_construction();
        let base = decision_context_from_policy_and_vars(&default_policy, std::iter::empty());
        let with_survey = decision_context_from_policy_and_vars(
            &default_policy,
            std::iter::once(("LOOK_SURVEY".to_string(), "1".to_string())),
        );
        let with_diag = decision_context_from_policy_and_vars(
            &default_policy,
            std::iter::once(("LOOK_DIAG".to_string(), "diag.jsonl".to_string())),
        );
        let with_probe = decision_context_from_policy_and_vars(
            &default_policy,
            std::iter::once(("LOOK_DIAG_CONTEXT_PROBE".to_string(), "1".to_string())),
        );
        let tight_policy = truck_epistemics::Policy::with_budget(0.002).expect("valid budget");
        let with_tol = decision_context_from_policy_and_vars(&tight_policy, std::iter::empty());

        assert_ne!(with_survey, base, "LOOK_SURVEY must move decision_context");
        assert_ne!(with_diag, base, "LOOK_DIAG must move decision_context");
        assert_ne!(with_survey, with_diag);
        assert_eq!(
            with_probe, base,
            "LOOK_DIAG_CONTEXT_PROBE stays observe-only"
        );
        assert_ne!(
            with_tol, base,
            "surface_tol policy must move decision_context"
        );
    }

    #[test]
    fn look_no_realize_cache_skips_memo_and_realize_cache() {
        static ENV_LOCK: Mutex<()> = Mutex::new(());
        struct EnvGuard(Option<std::ffi::OsString>);
        impl Drop for EnvGuard {
            fn drop(&mut self) {
                match self.0.take() {
                    Some(prev) => unsafe { std::env::set_var("LOOK_NO_REALIZE_CACHE", prev) },
                    None => unsafe { std::env::remove_var("LOOK_NO_REALIZE_CACHE") },
                }
            }
        }
        let _guard = ENV_LOCK.lock().expect("env lock");
        let prev = std::env::var_os("LOOK_NO_REALIZE_CACHE");
        let _restore = EnvGuard(prev);

        // Unique box dimensions so no other test shares this NodeId in MEMO.
        let unique_tree = TreeNode::Part {
            part: PartSpec {
                scale: None,
                solid: SolidSpec::Box {
                    length: 2.125,
                    width: 3.375,
                    height: 4.625,
                },
                x: 0.0,
                y: 0.0,
                z: 0.0,
                rz: 0.0,
                rotation: None,
                mirror: None,
                label: None,
                color: None,
            },
        };
        let csg = csg::normalize_tree(&unique_tree).expect("normalizes");
        let node = node_of_csg(&csg);

        unsafe { std::env::set_var("LOOK_NO_REALIZE_CACHE", "1") };
        let _first = realize_csg(&csg).expect("first realize_csg under no-cache");
        assert!(
            !LAST_MEMO_HIT.with(|flag| flag.get()),
            "LOOK_NO_REALIZE_CACHE=1 must not read MEMO"
        );
        let _second = realize_csg(&csg).expect("second realize_csg under no-cache");
        assert!(
            !LAST_MEMO_HIT.with(|flag| flag.get()),
            "LOOK_NO_REALIZE_CACHE=1 must not read MEMO on repeat call"
        );
        assert!(
            !memo_contains(&node),
            "LOOK_NO_REALIZE_CACHE=1 must not populate MEMO"
        );

        unsafe { std::env::remove_var("LOOK_NO_REALIZE_CACHE") };
        let _populate = realize_csg(&csg).expect("populates MEMO");
        assert!(
            !LAST_MEMO_HIT.with(|flag| flag.get()),
            "first enabled call must be a MEMO miss because no-cache did not populate MEMO"
        );
        assert!(memo_contains(&node), "MEMO populates when cache is enabled");
        let _hit = realize_csg(&csg).expect("hits MEMO");
        assert!(
            LAST_MEMO_HIT.with(|flag| flag.get()),
            "MEMO hits when cache is enabled"
        );

        unsafe { std::env::set_var("LOOK_NO_REALIZE_CACHE", "1") };
        let _bypassed = realize_csg(&csg).expect("bypasses populated MEMO");
        assert!(
            !LAST_MEMO_HIT.with(|flag| flag.get()),
            "LOOK_NO_REALIZE_CACHE=1 must skip populated MEMO entries"
        );
    }

    #[test]
    fn has_coincident_leaves_detects_same_geometry_with_distinct_witnesses() {
        let leaf_a = leaf::build_leaf(
            &csg::Recipe::Solid(SolidSpec::Box {
                length: 2.0,
                width: 2.0,
                height: 2.0,
            }),
            &match csg::normalize_tree(&analytic_box()).expect("normalizes") {
                Csg::Leaf { place, .. } => place,
                _ => panic!("expected leaf"),
            },
        )
        .expect("leaf_a");
        let leaf_b = leaf::LeafSolid::from_boundary(
            leaf_a.witness().wrapping_add(1),
            leaf_a.boundary().clone(),
        );
        let contacts =
            truck_shapeops::boolean::contact::nary_contact(&[leaf_a, leaf_b]).expect("R2 runs");
        let coincident = contacts
            .cover()
            .excluded()
            .iter()
            .filter(|cell| {
                cell.witness()
                    .detail()
                    .contains("coincides with another input leaf")
            })
            .count();
        assert!(
            coincident > 0,
            "distinct witnesses with identical geometry must be detected as coincident"
        );
    }

    #[test]
    fn unmeshable_face_refuses_identically_through_r8_demand_stage() {
        use observe::facts::{CertifiedBoundary, FaceEnclosure, R6Postconditions, intern};

        let post = R6Postconditions::new(true, true, true, true);
        let degenerate = intern(CertifiedBoundary::new(
            vec![FaceEnclosure::new(
                4,
                2,
                [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
                [0.0, 0.0],
            )],
            post,
        ));
        let node = node_of_tree();
        let refusal = observe_stages(&node, &degenerate)
            .expect_err("R8 demand check must refuse a <3-vertex face");
        assert_eq!(refusal.stage(), Stage::R8);
        assert_eq!(refusal.backing(), Backing::Disproven);
        assert_eq!(refusal.kind(), RefusalKind::ClaimRefuted);
        assert!(
            refusal
                .evidence()
                .predicate
                .as_deref()
                .is_some_and(|p| p.contains("fewer than three boundary vertices")),
            "unexpected predicate: {:?}",
            refusal.evidence().predicate
        );
    }

    #[test]
    fn r7_and_r8_stage_checkers_refuse_invalid_realized_without_faking_proven() {
        use observe::facts::{CertifiedBoundary, FaceEnclosure, R6Postconditions, intern};
        use truck_shapeops::boolean::nary::{CarrierClass, LeafBoundary};

        let node = node_of_tree();
        let policy = Policy::default_construction();

        // 1. Unregistered witness must refuse at R7 and R8 with NotBuilt.
        let unbuilt = Realized::from_witness(0xfeed_dead_beef_0001);
        let r7_nb = stage(Stage::R7, &node, || {
            observe::facts::observe_facts_demand(&unbuilt)
        })
        .err()
        .expect("unregistered witness must refuse at R7");
        assert_eq!(r7_nb.stage(), Stage::R7);
        assert_eq!(r7_nb.backing(), Backing::NotBuilt);

        let r8_nb = stage(Stage::R8, &node, || {
            observe::mesh::observe_mesh_demand(&unbuilt)
        })
        .err()
        .expect("unregistered witness must refuse at R8");
        assert_eq!(r8_nb.stage(), Stage::R8);
        assert_eq!(r8_nb.backing(), Backing::NotBuilt);

        // 2. Zero-face certified boundary must be disproven by both R7 and R8
        //    StageArtifact::check_stage (never hardcoded Proven(())).
        let post = R6Postconditions::new(true, true, true, true);
        let empty = intern(CertifiedBoundary::new(Vec::new(), post));
        let r7_empty = observe::facts::observe_facts_demand(&empty)
            .ok()
            .expect("empty boundary defers until check_stage");
        match r7_empty.check_stage(Stage::R7, &policy) {
            ClaimVerdict::Disproven(v) => {
                assert_eq!(v.kind, RefusalKind::ClaimRefuted);
                let refusal =
                    refusal_from_verdict(Stage::R7, &node, Backing::Disproven, v.kind, v.detail);
                assert_eq!(refusal.stage(), Stage::R7);
                assert_eq!(refusal.backing(), Backing::Disproven);
            }
            other => panic!("zero-face boundary must fail R7 check_stage, got {other:?}"),
        }

        let r8_empty = observe::mesh::observe_mesh_demand(&empty)
            .ok()
            .expect("empty boundary defers until check_stage");
        match r8_empty.check_stage(Stage::R8, &policy) {
            ClaimVerdict::Disproven(v) => {
                assert_eq!(v.kind, RefusalKind::ClaimRefuted);
                let refusal =
                    refusal_from_verdict(Stage::R8, &node, Backing::Disproven, v.kind, v.detail);
                assert_eq!(refusal.stage(), Stage::R8);
                assert_eq!(refusal.backing(), Backing::Disproven);
            }
            other => panic!("zero-face boundary must fail R8 check_stage, got {other:?}"),
        }

        // 3. Open (non-watertight) boundary passes R7 and is disproven at R8.
        let open_post = R6Postconditions::new(false, true, true, true);
        let open = intern(CertifiedBoundary::new(
            vec![FaceEnclosure::new(
                0,
                4,
                [[-1.0, -1.0, -1.0], [1.0, 1.0, 1.0]],
                [4.0, 4.0],
            )],
            open_post,
        ));
        let r7_open = observe::facts::observe_facts_demand(&open)
            .ok()
            .expect("open boundary defers");
        assert!(matches!(
            r7_open.check_stage(Stage::R7, &policy),
            ClaimVerdict::Proven(())
        ));
        let r8_open = observe::mesh::observe_mesh_demand(&open)
            .ok()
            .expect("open boundary defers until check_stage");
        assert!(
            matches!(
                r8_open.check_stage(Stage::R8, &policy),
                ClaimVerdict::Disproven(Violation {
                    kind: RefusalKind::ClaimRefuted,
                    ..
                })
            ),
            "non-watertight boundary must fail R8 check_stage"
        );

        // 4. Non-finite vertex coordinate in an assembled LeafBoundary must be
        //    disproven by R7 check_stage rather than faking Proven(()).
        let nan_boundary = LeafBoundary::from_parts(
            vec![
                [f64::NAN, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
            ],
            vec![
                (vec![0, 2, 1], vec![CarrierClass::Line; 3]),
                (vec![0, 1, 3], vec![CarrierClass::Line; 3]),
                (vec![1, 2, 3], vec![CarrierClass::Line; 3]),
                (vec![2, 0, 3], vec![CarrierClass::Line; 3]),
            ],
        )
        .expect("valid topology with NaN coord");
        let nan_realized = Realized::from_assembly(0xdead_0001, nan_boundary, Vec::new());
        let r7_nan = observe::facts::observe_facts_demand(&nan_realized)
            .ok()
            .expect("NaN boundary defers until check_stage");
        assert!(
            matches!(
                r7_nan.check_stage(Stage::R7, &policy),
                ClaimVerdict::Disproven(Violation {
                    kind: RefusalKind::NonFinite,
                    ..
                })
            ),
            "NaN vertex boundary must fail R7 check_stage"
        );
    }
}
