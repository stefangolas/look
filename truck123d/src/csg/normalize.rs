#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! R0 normalization (spec §3 rules N1–N5, T1): a recorded [`TreeNode`] into the
//! normalized [`Csg`] IR.
//!
//! - **N1** flattens same-mode `Boolean` chains into ONE [`Csg::Op`] whose
//!   arguments are the recorded leaves; a mixed-mode nesting composes the
//!   [`BoolFn`] expressions, so every `Op` subtree over `Op`/`Leaf` descendants
//!   becomes a single `Op` over its leaves. No consumer inspects nesting depth.
//! - **N2** pushes every placement and mirror down to the leaves (T1):
//!   `A(reg op(X,Y)) = reg op(AX, AY)`, so an operand's map is composed onto each
//!   descendant leaf. The fold records the orientation parity
//!   [`Placement::det_sign`]; `build_leaf` (R1) applies the flip.
//! - **N3** rewrites `Fillet{base: Part}` to [`Recipe::Filleted`]; a fillet of a
//!   non-leaf is the typed refusal `NotBuilt { link: "R0-normalize" }`.
//! - **N4** keeps `Group` as [`Csg::Compound`]. A group that is an *operand* of
//!   a Boolean is denoted per the [`GroupDenotation`] hook (D1).
//! - **N5** computes [`NodeId`] bottom-up over the canonical encoding: enum tags,
//!   strings length-prefixed, `f64` by bit pattern, and children by their
//!   content ids (a Merkle fold over the recorded leaf order).

use serde_json::Value;
use truck_shapeops::boolean::boolfn::{BoolFn, Expr};

use crate::bd_bridge::{FilletNode, PartSpec, SolidSpec, TreeNode};
use crate::facade::ModeValue;

use super::ir::MAX_BLEND_REF_FACES;
use super::{
    Affine3, AuthoredEdgeRef, BlendRewriteKind, CanonicalLeafKey, Csg, NodeId, NotBuilt, Placement,
    Recipe, ShellRewriteMode,
};

/// The `realize.yaml` link that owns the input class an R0 refusal names.
pub(crate) const NORMALIZE_LINK: &str = "R0-normalize";

/// The R0 typed refusal constructor.
pub(crate) fn not_built() -> NotBuilt {
    NotBuilt {
        link: NORMALIZE_LINK,
    }
}

fn parse_blend_ref_tail(tail: Option<&str>) -> Result<([u64; MAX_BLEND_REF_FACES], u8), NotBuilt> {
    let mut arr = [0u64; MAX_BLEND_REF_FACES];
    let Some(s) = tail else {
        return Ok((arr, 0));
    };
    let Some(list) = s.strip_prefix("ref=") else {
        return Err(not_built());
    };
    if list.is_empty() {
        return Ok((arr, 0));
    }
    let mut ids: Vec<u64> = Vec::new();
    for part in list.split(',') {
        let id = part.trim().parse::<u64>().map_err(|_| not_built())?;
        ids.push(id);
    }
    ids.sort_unstable();
    ids.dedup();
    if ids.len() > MAX_BLEND_REF_FACES {
        return Err(not_built());
    }
    for (i, &id) in ids.iter().enumerate() {
        arr[i] = id;
    }
    Ok((arr, ids.len() as u8))
}

fn parse_blend_rewrite_kind(kind: &str, size: f64) -> Result<BlendRewriteKind, NotBuilt> {
    match kind {
        "fillet" => Ok(BlendRewriteKind::Fillet { radius: size }),
        "chamfer" => Ok(BlendRewriteKind::Chamfer { distance: size }),
        _ => {
            if let Some(rest) = kind.strip_prefix("chamfer_two_distance:") {
                let (val_str, tail) = match rest.split_once(';') {
                    Some((v, t)) => (v, Some(t)),
                    None => (rest, None),
                };
                let distance2 = val_str.trim().parse::<f64>().map_err(|_| not_built())?;
                let (reference_faces, ref_len) = parse_blend_ref_tail(tail)?;
                return Ok(BlendRewriteKind::ChamferTwoDistance {
                    distance1: size,
                    distance2,
                    reference_faces,
                    ref_len,
                });
            }
            if let Some(rest) = kind.strip_prefix("chamfer_distance_angle:") {
                let (val_str, tail) = match rest.split_once(';') {
                    Some((v, t)) => (v, Some(t)),
                    None => (rest, None),
                };
                let angle_deg = val_str.trim().parse::<f64>().map_err(|_| not_built())?;
                let (reference_faces, ref_len) = parse_blend_ref_tail(tail)?;
                return Ok(BlendRewriteKind::ChamferDistanceAngle {
                    distance: size,
                    angle_deg,
                    reference_faces,
                    ref_len,
                });
            }
            Err(not_built())
        }
    }
}

/// The **D1 hook** (owner decision D1, `CSG_REALIZATION_OWNER_DECISIONS.md`):
/// how a group appearing as a Boolean *operand* is denoted.
///
/// D1 was unadjudicated at dispatch, so the default proposal (a) is shipped:
/// a group operand denotes the union of its members, and normalization rewrites
/// it transparently into the operand list. Flip this constant to `Refuse` to
/// select candidate (b) (typed refusal) once the owner records a verdict.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GroupDenotation {
    /// (a) `⟦G⟧ = ⋃ᵢ ⟦Sᵢ⟧`; a group operand expands to its members' union.
    Union,
    /// (b) a group operand is ill-typed: refuse `NotBuilt { link }`.
    Refuse,
}

/// The active D1 verdict. Unadjudicated at dispatch ⇒ (a), per the packet.
pub const GROUP_DENOTATION: GroupDenotation = GroupDenotation::Union;

/// A set-valued subtree: a list of [`Csg::Leaf`] nodes plus the Boolean function
/// over them (in recorded leaf order).
struct Flat {
    leaves: Vec<Csg>,
    f: BoolFn,
}

/// A normalized subtree that keeps the group structure (N4).
enum Norm {
    Flat(Flat),
    Compound {
        label: Option<String>,
        color: Option<String>,
        members: Vec<Norm>,
    },
}

/// N1–N5: normalize a recorded tree. Total on well-formed trees and pure.
// @theorem N1-N5,T1
pub fn normalize_tree(tree: &TreeNode) -> Result<Csg, NotBuilt> {
    let norm = norm_node(tree)?;
    let mut csg = norm_to_csg(norm);
    assign_ids(&mut csg);
    Ok(csg)
}

/// Normalizes one recorded node, preserving group structure (N4).
fn norm_node(tree: &TreeNode) -> Result<Norm, NotBuilt> {
    match tree {
        TreeNode::Part { part } => Ok(Norm::Flat(leaf_flat(part, None)?)),
        TreeNode::Fillet { fillet } => {
            let base = match &*fillet.base {
                TreeNode::Part { part } => part,
                TreeNode::Group { .. }
                | TreeNode::Boolean { .. }
                | TreeNode::Fillet { .. }
                | TreeNode::BlendRewrite { .. }
                | TreeNode::ShellRewrite { .. }
                | TreeNode::SkipMarker { .. } => return Err(not_built()),
            };
            if let Some(flat) = box_edge_fillet_flat(base, fillet)? {
                return Ok(Norm::Flat(flat));
            }
            Ok(Norm::Flat(leaf_flat(base, Some(fillet))?))
        }
        TreeNode::ShellRewrite { shell_rewrite } => {
            let mode = match shell_rewrite.mode.as_deref() {
                None | Some("auto") => ShellRewriteMode::Auto,
                Some("local") => ShellRewriteMode::Local,
                Some("global_miter") => ShellRewriteMode::GlobalMiter,
                Some("global_round") => ShellRewriteMode::GlobalRound,
                Some("morph_open") => ShellRewriteMode::MorphOpen,
                Some("morph_close") => ShellRewriteMode::MorphClose,
                Some(_) => return Err(not_built()),
            };
            let recipe = Recipe::ShellRewrite {
                base: shell_rewrite.base.clone(),
                thickness: shell_rewrite.thickness,
                opening_faces: shell_rewrite.opening_faces.clone(),
                mode,
            };
            let place = match &shell_rewrite.placement {
                Some(pl) => placement_of_bool(pl)?,
                None => Placement::new(Affine3::from_rows([
                    [1.0, 0.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0, 0.0],
                    [0.0, 0.0, 1.0, 0.0],
                    [0.0, 0.0, 0.0, 1.0],
                ])),
            };
            Ok(Norm::Flat(Flat {
                leaves: vec![Csg::Leaf {
                    id: NodeId::from_digest([0u8; 32]),
                    recipe,
                    place,
                }],
                f: BoolFn::new(Expr::Var(0)),
            }))
        }
        TreeNode::BlendRewrite { blend_rewrite } => {
            let kind = parse_blend_rewrite_kind(&blend_rewrite.kind, blend_rewrite.size)?;
            let recipe = Recipe::BlendRewrite {
                base: blend_rewrite.base.clone(),
                kind,
                handles: blend_rewrite.handles.clone(),
            };
            let place = match &blend_rewrite.placement {
                Some(pl) => placement_of_bool(pl)?,
                None => Placement::new(Affine3::from_rows([
                    [1.0, 0.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0, 0.0],
                    [0.0, 0.0, 1.0, 0.0],
                    [0.0, 0.0, 0.0, 1.0],
                ])),
            };
            Ok(Norm::Flat(Flat {
                leaves: vec![Csg::Leaf {
                    id: NodeId::from_digest([0u8; 32]),
                    recipe,
                    place,
                }],
                f: BoolFn::new(Expr::Var(0)),
            }))
        }
        TreeNode::Boolean { boolean, placement } => {
            let a = flat_of(&boolean.a)?;
            let b = flat_of(&boolean.b)?;
            let mut flat = combine(a, b, boolean.mode);
            if let Some(pl) = placement {
                push_placement(&mut flat, pl)?;
            }
            Ok(Norm::Flat(flat))
        }
        TreeNode::Group {
            group,
            label,
            color,
        } => {
            match GROUP_DENOTATION {
                GroupDenotation::Union => {}
                GroupDenotation::Refuse => return Err(not_built()),
            }
            let mut members = Vec::with_capacity(group.len());
            for child in group {
                members.push(norm_node(child)?);
            }
            Ok(Norm::Compound {
                label: label.clone(),
                color: color.clone(),
                members,
            })
        }
        TreeNode::SkipMarker { .. } => Err(not_built()),
    }
}

/// The set-valued denotation of a recorded subtree: a group expands to the union
/// of its members (the D1 default), a leaf/Boolean/refusal passes through.
fn flat_of(tree: &TreeNode) -> Result<Flat, NotBuilt> {
    Ok(norm_to_flat(norm_node(tree)?))
}

/// Collapses a normalized subtree to its set-valued leaf list + Boolean function
/// (group members union).
fn norm_to_flat(norm: Norm) -> Flat {
    match norm {
        Norm::Flat(flat) => flat,
        Norm::Compound { members, .. } => {
            let mut acc: Option<Flat> = None;
            for member in members {
                let flat = norm_to_flat(member);
                acc = Some(match acc {
                    Some(prev) => combine(prev, flat, ModeValue::Add),
                    None => flat,
                });
            }
            acc.unwrap_or_else(empty_flat)
        }
    }
}

/// The union of two set-valued subtrees with their expressions composed.
fn combine(a: Flat, b: Flat, mode: ModeValue) -> Flat {
    let offset = a.leaves.len();
    let a_expr = a.f.expr().clone();
    let b_expr = shift_expr(b.f.expr(), offset);
    let expr = match mode {
        ModeValue::Add => Expr::Or(vec![a_expr, b_expr]),
        ModeValue::Intersect => Expr::And(vec![a_expr, b_expr]),
        ModeValue::Subtract => Expr::And(vec![a_expr, Expr::Not(Box::new(b_expr))]),
    };
    let mut leaves = a.leaves;
    leaves.extend(b.leaves);
    Flat {
        leaves,
        f: BoolFn::new(expr),
    }
}

/// The empty set (`Or([]) = false`).
fn empty_flat() -> Flat {
    Flat {
        leaves: Vec::new(),
        f: BoolFn::new(Expr::Or(Vec::new())),
    }
}

/// Reindexes a Boolean expression's variables by `offset` (N1 composition).
fn shift_expr(expr: &Expr, offset: usize) -> Expr {
    match expr {
        Expr::Var(i) => Expr::Var(*i + offset as u32),
        Expr::Not(inner) => Expr::Not(Box::new(shift_expr(inner, offset))),
        Expr::And(args) => Expr::And(args.iter().map(|a| shift_expr(a, offset)).collect()),
        Expr::Or(args) => Expr::Or(args.iter().map(|a| shift_expr(a, offset)).collect()),
    }
}

/// One leaf's set-valued flat: its recipe and folded placement, a single
/// variable. An unfilleted revolution is placed in the canonical frame of its
/// axis first; a fillet's edge selectors name the authored frame, so a
/// filleted part keeps it.
fn leaf_flat(part: &PartSpec, fillet: Option<&FilletNode>) -> Result<Flat, NotBuilt> {
    let canonical = match fillet {
        None => canonical_lathe_part(part),
        Some(_) => None,
    };
    let part = canonical.as_ref().unwrap_or(part);
    let place = placement_of_part(part)?;
    let recipe = recipe_of_part(part, fillet);
    let leaf = Csg::Leaf {
        id: NodeId::from_digest([0u8; 32]),
        recipe,
        place,
    };
    Ok(Flat {
        leaves: vec![leaf],
        f: BoolFn::new(Expr::Var(0)),
    })
}

/// The same revolution in the canonical frame of its axis, so coaxial
/// revolutions share one angle lattice in world angles whatever frames they
/// were authored in. A full rotation frame is replaced by the frame whose x is
/// chosen from the axis alone; a pure `rz` turn of a partial revolution is
/// folded into its start angle. `None` when the part is no revolution, is
/// already canonical, or carries a mirror or scale.
fn canonical_lathe_part(part: &PartSpec) -> Option<PartSpec> {
    if let Some(out) = canonical_lathe_frame(part) {
        return Some(out);
    }
    if part.rz != 0.0
        && part.rotation.is_none()
        && part.mirror.is_none()
        && part.scale.is_none()
        && matches!(part.solid, SolidSpec::Lathe { arc_deg, .. } if arc_deg < 360.0)
    {
        let mut out = part.clone();
        if let SolidSpec::Lathe { start_deg, .. } = &mut out.solid {
            *start_deg += part.rz;
        }
        out.rz = 0.0;
        return Some(out);
    }
    None
}

/// A revolution placed by a full rotation frame is the same solid placed by
/// the canonical frame of its axis (x chosen from the axis alone) and turned
/// about the axis by the angle between the two frames' x directions; the turn
/// is folded into the start angle of a partial revolution. `None` when the
/// part is no framed revolution, is already canonical, or carries a mirror or
/// scale.
fn canonical_lathe_frame(part: &PartSpec) -> Option<PartSpec> {
    use crate::bd_bridge::RotationFrame;
    if part.mirror.is_some() || part.scale.is_some() {
        return None;
    }
    let frame = part.rotation.as_ref()?;
    let SolidSpec::Lathe { arc_deg, .. } = &part.solid else {
        return None;
    };
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let z = frame.z_dir;
    let seed = if z[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let xr = [
        seed[0] - z[0] * dot(seed, z),
        seed[1] - z[1] * dot(seed, z),
        seed[2] - z[2] * dot(seed, z),
    ];
    let l = dot(xr, xr).sqrt();
    if !(l > 0.0) {
        return None;
    }
    let xc = [xr[0] / l, xr[1] / l, xr[2] / l];
    let yc = cross(z, xc);
    // The frame must be right-handed about z for the turn to be a rotation.
    let handed = dot(cross(frame.x_dir, frame.y_dir), z);
    if !(handed > 0.5) {
        return None;
    }
    let theta = dot(frame.x_dir, yc)
        .atan2(dot(frame.x_dir, xc))
        .to_degrees();
    if theta.abs() <= 1.0e-12 && (dot(frame.x_dir, xc) - 1.0).abs() <= 1.0e-15 {
        return None;
    }
    let mut out = part.clone();
    if let SolidSpec::Lathe { start_deg, .. } = &mut out.solid {
        if *arc_deg < 360.0 {
            *start_deg += theta;
        }
    }
    out.rotation = Some(RotationFrame {
        x_dir: xc,
        y_dir: yc,
        z_dir: z,
    });
    out.rz = 0.0;
    Some(out)
}

/// A box fillet as exact CSG over existing leaves: the box minus, for each
/// selected edge, the prism of its 2-D corner region (the corner square of
/// side `r` minus the quarter disk tangent to both faces), extruded along the
/// edge between the two end faces. A constant-radius rolling-ball fillet of a
/// right-angled convex edge removes exactly that region. Applies when every
/// selector is an edge of the box, no two selected edges share a vertex (a
/// shared vertex needs a corner blend), and `0 < r` is less than half of
/// every box dimension perpendicular to a selected edge (no two strips on a
/// face meet). Otherwise `None`: the recorded `Filleted` leaf stands.
fn box_edge_fillet_flat(part: &PartSpec, fillet: &FilletNode) -> Result<Option<Flat>, NotBuilt> {
    let SolidSpec::Box {
        length,
        width,
        height,
    } = &part.solid
    else {
        return Ok(None);
    };
    let half = [0.5 * length, 0.5 * width, 0.5 * height];
    let r = fillet.radius;
    if !(r > 0.0) || !r.is_finite() || fillet.edges.is_empty() {
        return Ok(None);
    }
    let corner = |p: [f64; 3]| (0..3).all(|i| p[i] == half[i] || p[i] == -half[i]);
    let mut prisms = Vec::with_capacity(fillet.edges.len());
    let mut used: Vec<[f64; 3]> = Vec::new();
    for edge in &fillet.edges {
        let (a, b) = (edge.a, edge.b);
        if !corner(a) || !corner(b) {
            return Ok(None);
        }
        let differs: Vec<usize> = (0..3).filter(|&i| a[i] != b[i]).collect();
        let [axis] = differs.as_slice() else {
            return Ok(None);
        };
        let axis = *axis;
        if used.iter().any(|v| *v == a || *v == b) {
            return Ok(None);
        }
        used.push(a);
        used.push(b);
        // Start at the end with the lower coordinate so the edge runs +axis.
        let start = if a[axis] < b[axis] { a } else { b };
        let (i, j) = ((axis + 1) % 3, (axis + 2) % 3);
        if !(2.0 * r < 2.0 * half[i]) || !(2.0 * r < 2.0 * half[j]) {
            return Ok(None);
        }
        // Inward directions along the two other axes; (i, j) is cyclic after
        // `axis`, so s1 x s2 = +axis when both point the same way as e_i, e_j
        // and the order swaps otherwise.
        let mut s1 = [0.0; 3];
        s1[i] = -start[i].signum();
        let mut s2 = [0.0; 3];
        s2[j] = -start[j].signum();
        let cross = |u: [f64; 3], v: [f64; 3]| {
            [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ]
        };
        if cross(s1, s2)[axis] < 0.0 {
            std::mem::swap(&mut s1, &mut s2);
        }
        let at = |u: f64, v: f64| {
            [
                start[0] + u * s1[0] + v * s2[0],
                start[1] + u * s1[1] + v * s2[1],
                start[2] + u * s1[2] + v * s2[2],
            ]
        };
        let (p0, p1, p2, center) = (at(0.0, 0.0), at(r, 0.0), at(0.0, r), at(r, r));
        let profile = vec![
            crate::bd_bridge::ProfileEdge::Line { a: p0, b: p1 },
            crate::bd_bridge::ProfileEdge::Arc {
                center,
                radius: r,
                normal: cross(s2, s1),
                x_dir: [-s2[0], -s2[1], -s2[2]],
                start_angle: 0.0,
                end_angle: 90.0,
            },
            crate::bd_bridge::ProfileEdge::Line { a: p2, b: p0 },
        ];
        prisms.push(SolidSpec::Prism {
            profile,
            amount: 2.0 * half[axis],
            both: false,
        });
    }
    let place = placement_of_part(part)?;
    let mut leaves = vec![Csg::Leaf {
        id: NodeId::from_digest([0u8; 32]),
        recipe: Recipe::Solid(part.solid.clone()),
        place,
    }];
    let mut removed = Vec::with_capacity(prisms.len());
    for (k, prism) in prisms.into_iter().enumerate() {
        leaves.push(Csg::Leaf {
            id: NodeId::from_digest([0u8; 32]),
            recipe: Recipe::Solid(prism),
            place,
        });
        removed.push(Expr::Var(k as u32 + 1));
    }
    let expr = Expr::And(vec![Expr::Var(0), Expr::Not(Box::new(Expr::Or(removed)))]);
    Ok(Some(Flat {
        leaves,
        f: BoolFn::new(expr),
    }))
}

/// The leaf recipe: the recorded `SolidSpec`, or a `Filleted` base for a fillet
/// row (N3). The recorded edge selectors carry no authored face/edge index, so
/// their script order is the index the IR records.
pub(crate) fn recipe_of_part(part: &PartSpec, fillet: Option<&FilletNode>) -> Recipe {
    match fillet {
        None => Recipe::Solid(part.solid.clone()),
        Some(fillet) => {
            // Deduplicate identical undirected edge selectors so duplicate
            // copies of the same edge cannot inflate the edge count (e.g., to 12).
            let pt_key = |p: [f64; 3]| {
                [
                    if p[0] == 0.0 { 0.0_f64 } else { p[0] }.to_bits(),
                    if p[1] == 0.0 { 0.0_f64 } else { p[1] }.to_bits(),
                    if p[2] == 0.0 { 0.0_f64 } else { p[2] }.to_bits(),
                ]
            };
            let mut seen: std::collections::BTreeSet<([u64; 3], [u64; 3])> =
                std::collections::BTreeSet::new();
            let mut edges = Vec::with_capacity(fillet.edges.len());
            for edge in &fillet.edges {
                let (ka, kb) = (pt_key(edge.a), pt_key(edge.b));
                let key = if ka <= kb { (ka, kb) } else { (kb, ka) };
                if seen.insert(key) {
                    edges.push(AuthoredEdgeRef {
                        face: 0,
                        edge: edges.len() as u32,
                    });
                }
            }
            Recipe::Filleted {
                base: Box::new(Recipe::Solid(part.solid.clone())),
                edges,
                r: fillet.radius,
            }
        }
    }
}

/// The folded placement of a placed part (N2/T1): `translate ∘ mirror ∘ R`.
pub(crate) fn placement_of_part(part: &PartSpec) -> Result<Placement, NotBuilt> {
    let rotation = match &part.rotation {
        Some(frame) => frame_matrix(frame),
        None => z_rotation(part.rz),
    };
    let mirror = match &part.mirror {
        Some(axis) => mirror_matrix(axis)?,
        None => identity3(),
    };
    let mut linear = mul3(&mirror, &rotation);
    if let Some(scale) = part.scale {
        // `translate ∘ mirror ∘ R ∘ diag(scale)`: the factors act in the
        // part's local frame. A zero or non-finite factor has no solid.
        if scale.iter().any(|f| !f.is_finite() || *f == 0.0) {
            return Err(not_built());
        }
        let diag = [
            [scale[0], 0.0, 0.0],
            [0.0, scale[1], 0.0],
            [0.0, 0.0, scale[2]],
        ];
        linear = mul3(&linear, &diag);
    }
    Ok(Placement::new(affine(linear, [part.x, part.y, part.z])))
}

/// The folded placement of a recorded boolean row (`TreeNode::Boolean`).
pub(crate) fn placement_of_bool(
    placement: &crate::bd_bridge::Placement,
) -> Result<Placement, NotBuilt> {
    let rotation = match &placement.rotation {
        Some(frame) => frame_matrix(frame),
        None => z_rotation(placement.rz),
    };
    let mirror = match &placement.mirror {
        Some(axis) => mirror_matrix(axis)?,
        None => identity3(),
    };
    let mut linear = mul3(&mirror, &rotation);
    if let Some(scale) = placement.scale {
        if scale.iter().any(|f| !f.is_finite() || *f == 0.0) {
            return Err(not_built());
        }
        let diag = [
            [scale[0], 0.0, 0.0],
            [0.0, scale[1], 0.0],
            [0.0, 0.0, scale[2]],
        ];
        linear = mul3(&linear, &diag);
    }
    Ok(Placement::new(affine(
        linear,
        [placement.x, placement.y, placement.z],
    )))
}

/// Pushes a boolean row's placement down to every leaf of the flat (N2/T1).
fn push_placement(
    flat: &mut Flat,
    placement: &crate::bd_bridge::Placement,
) -> Result<(), NotBuilt> {
    let outer = placement_of_bool(placement)?;
    for leaf in &mut flat.leaves {
        if let Csg::Leaf { place, .. } = leaf {
            *place = Placement::new(compose(outer.matrix(), place.matrix()));
        }
    }
    Ok(())
}

/// Builds the public `Csg` from a normalized subtree, collapsing a lone leaf
/// (identity function) to a `Leaf` and every other set to one flat `Op`.
fn norm_to_csg(norm: Norm) -> Csg {
    match norm {
        Norm::Flat(mut flat) => {
            let single = flat.leaves.len() == 1 && is_var0(flat.f.expr());
            if single {
                match flat.leaves.pop() {
                    Some(leaf) => leaf,
                    None => Csg::Op {
                        id: NodeId::from_digest([0u8; 32]),
                        f: flat.f,
                        args: flat.leaves,
                    },
                }
            } else {
                Csg::Op {
                    id: NodeId::from_digest([0u8; 32]),
                    f: flat.f,
                    args: flat.leaves,
                }
            }
        }
        Norm::Compound {
            label,
            color,
            members,
        } => Csg::Compound {
            id: NodeId::from_digest([0u8; 32]),
            label,
            color,
            members: members.into_iter().map(norm_to_csg).collect(),
        },
    }
}

/// Whether an expression is exactly the leaf variable `Var(0)`.
fn is_var0(expr: &Expr) -> bool {
    matches!(expr, Expr::Var(0))
}

// ---------------------------------------------------------------------------
// N5: bottom-up content-addressed ids over the canonical encoding.
// ---------------------------------------------------------------------------

/// Assigns a content id to every node bottom-up (N5). Children are hashed by
/// their own id, so the encoding is a Merkle fold over the recorded leaf order.
fn assign_ids(csg: &mut Csg) {
    match csg {
        Csg::Leaf { id, recipe, place } => {
            let mut buf = Vec::new();
            buf.push(0u8);
            encode_recipe(recipe, &mut buf);
            encode_placement(place, &mut buf);
            *id = NodeId::from_digest(*blake3::hash(&buf).as_bytes());
        }
        Csg::Op { id, f, args } => {
            for arg in args.iter_mut() {
                assign_ids(arg);
            }
            let mut buf = Vec::new();
            buf.push(1u8);
            encode_expr(f.expr(), &mut buf);
            for arg in args.iter() {
                buf.extend_from_slice(node_id_of(arg));
            }
            *id = NodeId::from_digest(*blake3::hash(&buf).as_bytes());
        }
        Csg::Compound {
            id,
            label,
            color,
            members,
        } => {
            for member in members.iter_mut() {
                assign_ids(member);
            }
            let mut buf = Vec::new();
            buf.push(2u8);
            encode_option_string(label, &mut buf);
            encode_option_string(color, &mut buf);
            for member in members.iter() {
                buf.extend_from_slice(node_id_of(member));
            }
            *id = NodeId::from_digest(*blake3::hash(&buf).as_bytes());
        }
    }
}

/// The raw digest bytes of one node's id.
fn node_id_of(csg: &Csg) -> &[u8; 32] {
    let id = match csg {
        Csg::Leaf { id, .. } | Csg::Op { id, .. } | Csg::Compound { id, .. } => id,
    };
    id.bytes()
}

/// Canonical leaf key (Authority A2): full canonical encoding of `recipe` and
/// `place` (transform + mirror + scale + rewrite params) with `-0.0` normalized
/// to `+0.0` and client metadata (`label`/`color`) omitted.
pub(in crate::csg) fn canonical_leaf_key(recipe: &Recipe, place: &Placement) -> CanonicalLeafKey {
    let mut out = Vec::new();
    out.push(0u8);
    encode_recipe_canonical(recipe, &mut out);
    encode_placement_canonical(place, &mut out);
    CanonicalLeafKey::from_bytes(out)
}

fn canonical_f64_bits(value: f64) -> u64 {
    if value == 0.0 { 0.0_f64 } else { value }.to_bits()
}

fn encode_recipe_canonical(recipe: &Recipe, out: &mut Vec<u8>) {
    match recipe {
        Recipe::Solid(spec) => {
            out.push(0u8);
            match serde_json::to_value(spec) {
                Ok(value) => encode_value_canonical(&value, out),
                Err(error) => {
                    out.push(9u8);
                    encode_bytes(error.to_string().as_bytes(), out);
                }
            }
        }
        Recipe::Filleted { base, edges, r } => {
            out.push(1u8);
            encode_recipe_canonical(base, out);
            encode_len(edges.len(), out);
            for edge in edges {
                out.extend_from_slice(&edge.face.to_le_bytes());
                out.extend_from_slice(&edge.edge.to_le_bytes());
            }
            out.extend_from_slice(&canonical_f64_bits(*r).to_le_bytes());
        }
        Recipe::BlendRewrite {
            base,
            kind,
            handles,
        } => {
            out.push(2u8);
            match serde_json::to_value(base) {
                Ok(value) => encode_value_canonical(&value, out),
                Err(error) => {
                    out.push(9u8);
                    encode_bytes(error.to_string().as_bytes(), out);
                }
            }
            match kind {
                BlendRewriteKind::Fillet { radius } => {
                    out.push(0u8);
                    out.extend_from_slice(&canonical_f64_bits(*radius).to_le_bytes());
                }
                BlendRewriteKind::Chamfer { distance } => {
                    out.push(1u8);
                    out.extend_from_slice(&canonical_f64_bits(*distance).to_le_bytes());
                }
                BlendRewriteKind::ChamferTwoDistance {
                    distance1,
                    distance2,
                    reference_faces,
                    ref_len,
                } => {
                    out.push(2u8);
                    out.extend_from_slice(&canonical_f64_bits(*distance1).to_le_bytes());
                    out.extend_from_slice(&canonical_f64_bits(*distance2).to_le_bytes());
                    let n = (*ref_len as usize).min(reference_faces.len());
                    encode_len(n, out);
                    for &fid in &reference_faces[..n] {
                        out.extend_from_slice(&fid.to_le_bytes());
                    }
                }
                BlendRewriteKind::ChamferDistanceAngle {
                    distance,
                    angle_deg,
                    reference_faces,
                    ref_len,
                } => {
                    out.push(3u8);
                    out.extend_from_slice(&canonical_f64_bits(*distance).to_le_bytes());
                    out.extend_from_slice(&canonical_f64_bits(*angle_deg).to_le_bytes());
                    let n = (*ref_len as usize).min(reference_faces.len());
                    encode_len(n, out);
                    for &fid in &reference_faces[..n] {
                        out.extend_from_slice(&fid.to_le_bytes());
                    }
                }
            }
            encode_len(handles.len(), out);
            for h in handles {
                out.extend_from_slice(&h.face_a.to_le_bytes());
                out.extend_from_slice(&h.face_b.to_le_bytes());
                out.extend_from_slice(&h.restriction.to_le_bytes());
                out.extend_from_slice(&h.id.to_le_bytes());
            }
        }
        Recipe::ShellRewrite {
            base,
            thickness,
            opening_faces,
            mode,
        } => {
            out.push(3u8);
            match serde_json::to_value(base) {
                Ok(value) => encode_value_canonical(&value, out),
                Err(error) => {
                    out.push(9u8);
                    encode_bytes(error.to_string().as_bytes(), out);
                }
            }
            out.extend_from_slice(&canonical_f64_bits(*thickness).to_le_bytes());
            let mode_tag: u8 = match mode {
                ShellRewriteMode::Auto => 0,
                ShellRewriteMode::Local => 1,
                ShellRewriteMode::GlobalMiter => 2,
                ShellRewriteMode::GlobalRound => 3,
                ShellRewriteMode::MorphOpen => 4,
                ShellRewriteMode::MorphClose => 5,
            };
            out.push(mode_tag);
            encode_len(opening_faces.len(), out);
            for f in opening_faces {
                out.extend_from_slice(&f.to_le_bytes());
            }
        }
    }
}

fn encode_value_canonical(value: &Value, out: &mut Vec<u8>) {
    match value {
        Value::Null => out.push(0u8),
        Value::Bool(flag) => {
            out.push(1u8);
            out.push(u8::from(*flag));
        }
        Value::Number(number) => {
            out.push(2u8);
            let bits = match number.as_f64() {
                Some(v) => canonical_f64_bits(v),
                None => 0u64,
            };
            out.extend_from_slice(&bits.to_le_bytes());
        }
        Value::String(text) => {
            out.push(3u8);
            encode_bytes(text.as_bytes(), out);
        }
        Value::Array(items) => {
            out.push(4u8);
            encode_len(items.len(), out);
            for item in items {
                encode_value_canonical(item, out);
            }
        }
        Value::Object(fields) => {
            out.push(5u8);
            let mut entries: Vec<(&String, &Value)> = fields
                .iter()
                .filter(|(k, _)| k.as_str() != "label" && k.as_str() != "color")
                .collect();
            entries.sort_by(|(ka, _), (kb, _)| ka.cmp(kb));
            encode_len(entries.len(), out);
            for (key, field) in entries {
                encode_bytes(key.as_bytes(), out);
                encode_value_canonical(field, out);
            }
        }
    }
}

fn encode_placement_canonical(placement: &Placement, out: &mut Vec<u8>) {
    for row in placement.matrix().rows() {
        for &entry in row {
            out.extend_from_slice(&canonical_f64_bits(entry).to_le_bytes());
        }
    }
    out.push(placement.det_sign() as u8);
}

/// Canonical encoding of a leaf recipe: tag byte, then the recorded `SolidSpec`
/// (via its serde data model, keys sorted/recorded, `f64` by bit pattern) or the
/// recursive fillet parts.
fn encode_recipe(recipe: &Recipe, out: &mut Vec<u8>) {
    match recipe {
        Recipe::Solid(spec) => {
            out.push(0u8);
            match serde_json::to_value(spec) {
                Ok(value) => encode_value(&value, out),
                Err(error) => {
                    out.push(9u8);
                    encode_bytes(error.to_string().as_bytes(), out);
                }
            }
        }
        Recipe::Filleted { base, edges, r } => {
            out.push(1u8);
            encode_recipe(base, out);
            encode_len(edges.len(), out);
            for edge in edges {
                out.extend_from_slice(&edge.face.to_le_bytes());
                out.extend_from_slice(&edge.edge.to_le_bytes());
            }
            out.extend_from_slice(&r.to_bits().to_le_bytes());
        }
        Recipe::BlendRewrite {
            base,
            kind,
            handles,
        } => {
            out.push(2u8);
            match serde_json::to_value(base) {
                Ok(value) => encode_value(&value, out),
                Err(error) => {
                    out.push(9u8);
                    encode_bytes(error.to_string().as_bytes(), out);
                }
            }
            match kind {
                BlendRewriteKind::Fillet { radius } => {
                    out.push(0u8);
                    out.extend_from_slice(&radius.to_bits().to_le_bytes());
                }
                BlendRewriteKind::Chamfer { distance } => {
                    out.push(1u8);
                    out.extend_from_slice(&distance.to_bits().to_le_bytes());
                }
                BlendRewriteKind::ChamferTwoDistance {
                    distance1,
                    distance2,
                    reference_faces,
                    ref_len,
                } => {
                    out.push(2u8);
                    out.extend_from_slice(&distance1.to_bits().to_le_bytes());
                    out.extend_from_slice(&distance2.to_bits().to_le_bytes());
                    let n = (*ref_len as usize).min(reference_faces.len());
                    encode_len(n, out);
                    for &fid in &reference_faces[..n] {
                        out.extend_from_slice(&fid.to_le_bytes());
                    }
                }
                BlendRewriteKind::ChamferDistanceAngle {
                    distance,
                    angle_deg,
                    reference_faces,
                    ref_len,
                } => {
                    out.push(3u8);
                    out.extend_from_slice(&distance.to_bits().to_le_bytes());
                    out.extend_from_slice(&angle_deg.to_bits().to_le_bytes());
                    let n = (*ref_len as usize).min(reference_faces.len());
                    encode_len(n, out);
                    for &fid in &reference_faces[..n] {
                        out.extend_from_slice(&fid.to_le_bytes());
                    }
                }
            }
            encode_len(handles.len(), out);
            for h in handles {
                out.extend_from_slice(&h.face_a.to_le_bytes());
                out.extend_from_slice(&h.face_b.to_le_bytes());
                out.extend_from_slice(&h.restriction.to_le_bytes());
                out.extend_from_slice(&h.id.to_le_bytes());
            }
        }
        Recipe::ShellRewrite {
            base,
            thickness,
            opening_faces,
            mode,
        } => {
            out.push(3u8);
            match serde_json::to_value(base) {
                Ok(value) => encode_value(&value, out),
                Err(error) => {
                    out.push(9u8);
                    encode_bytes(error.to_string().as_bytes(), out);
                }
            }
            out.extend_from_slice(&thickness.to_bits().to_le_bytes());
            let mode_tag: u8 = match mode {
                ShellRewriteMode::Auto => 0,
                ShellRewriteMode::Local => 1,
                ShellRewriteMode::GlobalMiter => 2,
                ShellRewriteMode::GlobalRound => 3,
                ShellRewriteMode::MorphOpen => 4,
                ShellRewriteMode::MorphClose => 5,
            };
            out.push(mode_tag);
            encode_len(opening_faces.len(), out);
            for f in opening_faces {
                out.extend_from_slice(&f.to_le_bytes());
            }
        }
    }
}

/// Canonical encoding of a [`serde_json::Value`]: a tag byte per JSON kind,
/// numbers as `f64` bit patterns, strings/arrays/objects length-prefixed.
fn encode_value(value: &Value, out: &mut Vec<u8>) {
    match value {
        Value::Null => out.push(0u8),
        Value::Bool(flag) => {
            out.push(1u8);
            out.push(u8::from(*flag));
        }
        Value::Number(number) => {
            out.push(2u8);
            let bits = match number.as_f64() {
                Some(value) => value.to_bits(),
                None => 0u64,
            };
            out.extend_from_slice(&bits.to_le_bytes());
        }
        Value::String(text) => {
            out.push(3u8);
            encode_bytes(text.as_bytes(), out);
        }
        Value::Array(items) => {
            out.push(4u8);
            encode_len(items.len(), out);
            for item in items {
                encode_value(item, out);
            }
        }
        Value::Object(fields) => {
            out.push(5u8);
            encode_len(fields.len(), out);
            for (key, field) in fields {
                encode_bytes(key.as_bytes(), out);
                encode_value(field, out);
            }
        }
    }
}

/// Canonical encoding of a leaf placement: the 4x4 map (`f64` by bit pattern)
/// and the recorded orientation parity.
fn encode_placement(placement: &Placement, out: &mut Vec<u8>) {
    let rows = placement.matrix().rows();
    for row in rows {
        for entry in row {
            out.extend_from_slice(&entry.to_bits().to_le_bytes());
        }
    }
    out.push(placement.det_sign() as u8);
}

/// Canonical encoding of a Boolean expression.
fn encode_expr(expr: &Expr, out: &mut Vec<u8>) {
    match expr {
        Expr::Var(index) => {
            out.push(0u8);
            out.extend_from_slice(&index.to_le_bytes());
        }
        Expr::Not(inner) => {
            out.push(1u8);
            encode_expr(inner, out);
        }
        Expr::And(args) => {
            out.push(2u8);
            encode_len(args.len(), out);
            for arg in args {
                encode_expr(arg, out);
            }
        }
        Expr::Or(args) => {
            out.push(3u8);
            encode_len(args.len(), out);
            for arg in args {
                encode_expr(arg, out);
            }
        }
    }
}

/// Length-prefixes an optional string (`0` for `None`, `1` + bytes for `Some`).
fn encode_option_string(value: &Option<String>, out: &mut Vec<u8>) {
    match value {
        None => out.push(0u8),
        Some(text) => {
            out.push(1u8);
            encode_bytes(text.as_bytes(), out);
        }
    }
}

/// Length-prefixes a byte string.
fn encode_bytes(bytes: &[u8], out: &mut Vec<u8>) {
    encode_len(bytes.len(), out);
    out.extend_from_slice(bytes);
}

/// Writes a `usize` as a little-endian `u64` length prefix.
fn encode_len(len: usize, out: &mut Vec<u8>) {
    out.extend_from_slice(&(len as u64).to_le_bytes());
}

// ---------------------------------------------------------------------------
// Small affine algebra (N2/T1): row-major 4x4 maps, `f64` only.
// ---------------------------------------------------------------------------

type Mat3 = [[f64; 3]; 3];

/// The identity 3x3 linear part.
fn identity3() -> Mat3 {
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
}

/// A rotation about the local z axis, in degrees (`p -> R·p`).
fn z_rotation(degrees: f64) -> Mat3 {
    let radians = degrees.to_radians();
    let (sin, cos) = radians.sin_cos();
    [[cos, -sin, 0.0], [sin, cos, 0.0], [0.0, 0.0, 1.0]]
}

/// The recorded orthonormal frame as a matrix (its columns are the images of
/// the local x, y, z axes).
fn frame_matrix(frame: &crate::bd_bridge::RotationFrame) -> Mat3 {
    let x = frame.x_dir;
    let y = frame.y_dir;
    let z = frame.z_dir;
    [[x[0], y[0], z[0]], [x[1], y[1], z[1]], [x[2], y[2], z[2]]]
}

/// A coordinate-plane reflection matrix; any other recorded axis is outside the
/// N1–N5 vocabulary and refuses.
fn mirror_matrix(axis: &str) -> Result<Mat3, NotBuilt> {
    match axis {
        "x" => Ok([[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]),
        "y" => Ok([[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]]),
        "z" => Ok([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]]),
        _ => Err(not_built()),
    }
}

/// `a · b` (`b` applied first).
fn mul3(a: &Mat3, b: &Mat3) -> Mat3 {
    let mut out = [[0.0f64; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            out[i][j] = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    out
}

/// Builds the affine map `p -> L·p + t`.
fn affine(linear: Mat3, translation: [f64; 3]) -> Affine3 {
    Affine3::from_rows([
        [linear[0][0], linear[0][1], linear[0][2], translation[0]],
        [linear[1][0], linear[1][1], linear[1][2], translation[1]],
        [linear[2][0], linear[2][1], linear[2][2], translation[2]],
        [0.0, 0.0, 0.0, 1.0],
    ])
}

/// `a ∘ b` (`b` applied first), used to fold an operand's map onto a leaf (N2).
fn compose(a: &Affine3, b: &Affine3) -> Affine3 {
    let ar = a.rows();
    let br = b.rows();
    let mut rows = [[0.0f64; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            let mut sum = 0.0;
            for k in 0..4 {
                sum += ar[i][k] * br[k][j];
            }
            rows[i][j] = sum;
        }
    }
    Affine3::from_rows(rows)
}

#[cfg(test)]
mod tests {
    use super::{GROUP_DENOTATION, GroupDenotation, normalize_tree};
    use crate::bd_bridge::{BooleanNode, PartSpec, SolidSpec, TreeNode};
    use crate::csg::{Csg, NodeId, NotBuilt, Recipe};
    use crate::facade::ModeValue;

    fn part(solid: SolidSpec, x: f64) -> TreeNode {
        TreeNode::Part {
            part: PartSpec {
                scale: None,
                solid,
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

    fn sphere(radius: f64) -> SolidSpec {
        SolidSpec::Sphere { radius }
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
    fn same_mode_union_chain_flattens_to_one_op_over_leaves() {
        let tree = boolean(
            ModeValue::Add,
            boolean(
                ModeValue::Add,
                part(sphere(1.0), 0.0),
                part(sphere(1.0), 3.0),
            ),
            part(sphere(1.0), 6.0),
        );
        let csg = normalize_tree(&tree).expect("a three-leaf union normalizes");
        match csg {
            Csg::Op { f, args, .. } => {
                assert_eq!(args.len(), 3, "one Op over all three leaves");
                assert_eq!(f.arity(), 3, "the function reads three leaf variables");
                for arg in &args {
                    assert!(matches!(arg, Csg::Leaf { .. }));
                }
            }
            Csg::Leaf { .. } | Csg::Compound { .. } => panic!("a Boolean must build an Op"),
        }
    }

    #[test]
    fn subtract_composes_a_negated_second_operand() {
        let tree = boolean(
            ModeValue::Subtract,
            part(sphere(2.0), 0.0),
            part(sphere(1.0), 0.0),
        );
        let csg = normalize_tree(&tree).expect("a difference normalizes");
        match csg {
            Csg::Op { args, .. } => assert_eq!(args.len(), 2),
            Csg::Leaf { .. } | Csg::Compound { .. } => panic!("expected an Op"),
        }
    }

    #[test]
    fn fillet_of_a_part_becomes_a_filleted_recipe() {
        let row = crate::bd_bridge::FilletNode {
            base: Box::new(part(sphere(1.0), 0.0)),
            radius: 0.1,
            edges: Vec::new(),
        };
        let tree = TreeNode::Fillet { fillet: row };
        let csg = normalize_tree(&tree).expect("a fillet of a part normalizes");
        match csg {
            Csg::Leaf { recipe, .. } => {
                assert!(matches!(recipe, Recipe::Filleted { .. }));
            }
            Csg::Op { .. } | Csg::Compound { .. } => panic!("expected a leaf"),
        }
    }

    #[test]
    fn fillet_of_a_non_leaf_refuses_typed() {
        let inner = boolean(
            ModeValue::Add,
            part(sphere(1.0), 0.0),
            part(sphere(1.0), 3.0),
        );
        let row = crate::bd_bridge::FilletNode {
            base: Box::new(inner),
            radius: 0.1,
            edges: Vec::new(),
        };
        let tree = TreeNode::Fillet { fillet: row };
        assert_eq!(
            normalize_tree(&tree).err(),
            Some(NotBuilt {
                link: "R0-normalize"
            })
        );
    }

    #[test]
    fn skip_marker_refuses_typed_never_panics() {
        let tree = TreeNode::SkipMarker {
            skip_marker: "noop".to_string(),
        };
        assert_eq!(
            normalize_tree(&tree).err(),
            Some(NotBuilt {
                link: "R0-normalize"
            })
        );
    }

    #[test]
    fn node_ids_are_content_addressed_and_run_stable() {
        let tree = boolean(
            ModeValue::Add,
            part(sphere(1.0), 0.0),
            part(sphere(1.0), 3.0),
        );
        let a = normalize_tree(&tree).expect("normalizes");
        let b = normalize_tree(&tree).expect("normalizes again");
        assert_eq!(node_id(&a), node_id(&b), "the same tree hashes to one id");

        let other = normalize_tree(&boolean(
            ModeValue::Add,
            part(sphere(1.0), 0.0),
            part(sphere(2.0), 3.0),
        ))
        .expect("normalizes");
        assert_ne!(
            node_id(&a),
            node_id(&other),
            "different content, different id"
        );
        assert_ne!(node_id(&a), NodeId::from_digest([0u8; 32]));
    }

    #[test]
    fn the_group_denotation_hook_is_the_d1_default() {
        assert_eq!(GROUP_DENOTATION, GroupDenotation::Union);
    }

    fn node_id(csg: &Csg) -> NodeId {
        match csg {
            Csg::Leaf { id, .. } | Csg::Op { id, .. } | Csg::Compound { id, .. } => *id,
        }
    }

    #[test]
    fn canonical_leaf_key_distinguishes_rewrite_params_and_full_placement() {
        use crate::bd_bridge::{BlendHandleRow, BlendRewriteNode, Placement, ShellRewriteNode};
        use crate::csg::LeafIdentity;

        let base = Box::new(part(
            SolidSpec::Box {
                length: 10.0,
                width: 10.0,
                height: 10.0,
            },
            0.0,
        ));
        let handles = vec![BlendHandleRow {
            face_a: 1,
            face_b: 2,
            restriction: 0,
            id: 3,
        }];
        let place_with = |x: f64, mirror: Option<&str>, scale: Option<[f64; 3]>| Placement {
            x,
            y: 0.0,
            z: 0.0,
            rz: 0.0,
            rotation: None,
            mirror: mirror.map(str::to_string),
            scale,
        };
        let leaf_id = |node: &TreeNode| -> LeafIdentity {
            match normalize_tree(node).expect("normalizes") {
                Csg::Leaf { recipe, place, .. } => LeafIdentity::from_leaf(&recipe, &place),
                Csg::Op { .. } | Csg::Compound { .. } => panic!("expected leaf"),
            }
        };

        let blend_a = TreeNode::BlendRewrite {
            blend_rewrite: BlendRewriteNode {
                base: base.clone(),
                kind: "fillet".to_string(),
                size: 1.0,
                handles: handles.clone(),
                placement: Some(place_with(-20.0, None, None)),
                label: Some("copy_a".to_string()),
                color: None,
            },
        };
        let blend_b = TreeNode::BlendRewrite {
            blend_rewrite: BlendRewriteNode {
                base: base.clone(),
                kind: "fillet".to_string(),
                size: 1.0,
                handles: handles.clone(),
                placement: Some(place_with(20.0, None, None)),
                label: Some("copy_b".to_string()),
                color: None,
            },
        };
        let blend_chamfer = TreeNode::BlendRewrite {
            blend_rewrite: BlendRewriteNode {
                base: base.clone(),
                kind: "chamfer".to_string(),
                size: 1.0,
                handles: handles.clone(),
                placement: Some(place_with(-20.0, None, None)),
                label: None,
                color: None,
            },
        };
        let blend_mirrored = TreeNode::BlendRewrite {
            blend_rewrite: BlendRewriteNode {
                base: base.clone(),
                kind: "fillet".to_string(),
                size: 1.0,
                handles: handles.clone(),
                placement: Some(place_with(-20.0, Some("x"), None)),
                label: None,
                color: None,
            },
        };
        let blend_scaled = TreeNode::BlendRewrite {
            blend_rewrite: BlendRewriteNode {
                base: base.clone(),
                kind: "fillet".to_string(),
                size: 1.0,
                handles,
                placement: Some(place_with(-20.0, None, Some([2.0, 1.0, 1.0]))),
                label: None,
                color: None,
            },
        };

        let id_a = leaf_id(&blend_a);
        let id_b = leaf_id(&blend_b);
        assert_ne!(id_a, id_b);
        assert_ne!(id_a, leaf_id(&blend_chamfer));
        assert_ne!(id_a, leaf_id(&blend_mirrored));
        assert_ne!(id_a, leaf_id(&blend_scaled));

        let shell_a = TreeNode::ShellRewrite {
            shell_rewrite: ShellRewriteNode {
                base: base.clone(),
                thickness: -1.0,
                opening_faces: vec![5],
                mode: Some("auto".to_string()),
                placement: Some(place_with(-20.0, None, None)),
                label: None,
                color: None,
            },
        };
        let shell_b = TreeNode::ShellRewrite {
            shell_rewrite: ShellRewriteNode {
                base: base.clone(),
                thickness: -1.0,
                opening_faces: vec![5],
                mode: Some("local".to_string()),
                placement: Some(place_with(-20.0, None, None)),
                label: None,
                color: None,
            },
        };
        let shell_c = TreeNode::ShellRewrite {
            shell_rewrite: ShellRewriteNode {
                base,
                thickness: -1.5,
                opening_faces: vec![5],
                mode: Some("auto".to_string()),
                placement: Some(place_with(-20.0, None, None)),
                label: None,
                color: None,
            },
        };
        assert_ne!(leaf_id(&shell_a), leaf_id(&shell_b));
        assert_ne!(leaf_id(&shell_a), leaf_id(&shell_c));
        assert_ne!(leaf_id(&shell_a), id_a);
    }
}
