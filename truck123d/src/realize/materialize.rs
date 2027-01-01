#![deny(dead_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! Per-tree leaf cache and hierarchical subtree materialization into
//! leaf-grade [`LeafSolid`]s.
//!
//! - Identical normalized leaves (`CsgNodeId`) shared across compound members
//!   are built once and reused across worker threads.
//! - Pure-planar Boolean subtrees containing at least one `Intersect`/`Subtract`
//!   inside a curved Boolean (or repeated across members) are realized once into
//!   a clean planar [`LeafSolid`] when their R3 cover is complete.
//! - Repeated curved subtrees can optionally be pre-materialized up to
//!   `LOOK_SHARE_MAX_LEAVES` (default 0, since full-domain curved subtrees
//!   without ROI are typically slower than ROI-pruned members).
//!
//! Any failure to materialize or to realize at level 2 falls back seamlessly
//! to the standard flat path. Opt out of materialization with
//! `LOOK_NO_MATERIALIZE=1`.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use truck_epistemics::realize::{Cause, NodeId, Refusal};
use truck_shapeops::boolean::boolfn::{BoolFn, Expr};
use truck_shapeops::boolean::nary::LeafSolid;

use crate::bd_bridge::{SolidSpec, TreeNode};
use crate::csg::{self, Csg, NodeId as CsgNodeId};
use crate::facade::ModeValue;

/// Shared leaf cache and materialization context for one `realize_tree` call.
pub(crate) struct MaterializeCtx {
    targets: BTreeSet<[u8; 32]>,
    member_trees: HashMap<NodeId, TreeNode>,
    cache: Mutex<HashMap<[u8; 32], Option<LeafSolid>>>,
    leaf_cache: Mutex<HashMap<CsgNodeId, LeafSolid>>,
    local_leaf_cache: Mutex<HashMap<[u8; 32], Arc<super::leaf::LeafBuilt>>>,
}

thread_local! {
    static CURRENT: std::cell::RefCell<Option<Arc<MaterializeCtx>>> =
        const { std::cell::RefCell::new(None) };
}

/// Runs `f` with `ctx` active on the current thread, restoring the previous
/// context on drop.
pub(crate) fn with_ctx<R>(ctx: Option<Arc<MaterializeCtx>>, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<Arc<MaterializeCtx>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let previous = self.0.take();
            CURRENT.with(|slot| *slot.borrow_mut() = previous);
        }
    }
    let previous = CURRENT.with(|slot| std::mem::replace(&mut *slot.borrow_mut(), ctx));
    let _restore = Restore(previous);
    f()
}

/// Clones the currently active context (to propagate to worker threads).
pub(crate) fn current_ctx() -> Option<Arc<MaterializeCtx>> {
    CURRENT.with(|slot| slot.borrow().clone())
}

/// Returns a cached [`LeafSolid`] for `id` in the active `realize_tree` scope,
/// or builds and caches it on first miss.
pub(crate) fn get_or_build_leaf(
    id: CsgNodeId,
    build: impl FnOnce() -> Result<LeafSolid, Cause>,
) -> Result<LeafSolid, Cause> {
    let ctx = current_ctx();
    if let Some(ctx) = &ctx {
        if let Ok(guard) = ctx.leaf_cache.lock() {
            if let Some(leaf) = guard.get(&id) {
                return Ok(leaf.clone());
            }
        }
    }
    let leaf = build()?;
    if let Some(ctx) = &ctx {
        if let Ok(mut guard) = ctx.leaf_cache.lock() {
            guard.insert(id, leaf.clone());
        }
    }
    Ok(leaf)
}

/// Returns a cached part-local [`super::leaf::LeafBuilt`] for `recipe` in the
/// active `realize_tree` scope, or builds and caches it on first miss.
/// Repeated instances of the same recipe at different placements (e.g. rotated
/// engine nozzles or fastener rings) skip local authoring and apply their own
/// placement directly, keeping coordinates bit-identical.
pub(crate) fn get_or_build_local_leaf(
    recipe: &crate::csg::Recipe,
    build: impl FnOnce() -> Result<super::leaf::LeafBuilt, Cause>,
) -> Result<super::leaf::LeafBuilt, Cause> {
    let ctx = current_ctx();
    let key = ctx.as_ref().and_then(|_| {
        serde_json::to_vec(recipe)
            .ok()
            .map(|bytes| *blake3::hash(&bytes).as_bytes())
    });
    if let (Some(ctx), Some(key)) = (&ctx, key) {
        if let Ok(guard) = ctx.local_leaf_cache.lock() {
            if let Some(local) = guard.get(&key) {
                return Ok((**local).clone());
            }
        }
    }
    let built = build()?;
    if let (Some(ctx), Some(key)) = (&ctx, key) {
        if let Ok(mut guard) = ctx.local_leaf_cache.lock() {
            guard.insert(key, Arc::new(built.clone()));
        }
    }
    Ok(built)
}

#[derive(Clone, Debug)]
struct NodeStats {
    leaf_count: usize,
    all_planar: bool,
    has_cut_or_inter: bool,
}

fn is_planar_spec(spec: &SolidSpec) -> bool {
    matches!(
        spec,
        SolidSpec::Box { .. }
            | SolidSpec::Prism { .. }
            | SolidSpec::SectionPrism { .. }
            | SolidSpec::TrimPrism { .. }
    )
}

fn node_ptr(node: &TreeNode) -> usize {
    node as *const TreeNode as usize
}

/// Bottom-up Merkle hash of `node`, memoized by pointer address so every leaf
/// serializes at most once and every `Boolean` hashes only its mode, child
/// hashes, and optional placement.
fn merkle_hash(node: &TreeNode, memo: &mut HashMap<usize, [u8; 32]>) -> [u8; 32] {
    let key = node_ptr(node);
    if let Some(&h) = memo.get(&key) {
        return h;
    }
    let hash = match node {
        TreeNode::Part { .. }
        | TreeNode::Fillet { .. }
        | TreeNode::BlendRewrite { .. }
        | TreeNode::ShellRewrite { .. }
        | TreeNode::SkipMarker { .. } => match serde_json::to_vec(node) {
            Ok(bytes) => *blake3::hash(&bytes).as_bytes(),
            Err(_) => [0u8; 32],
        },
        TreeNode::Group { group, .. } => {
            let mut hasher = blake3::Hasher::new();
            hasher.update(b"group");
            for child in group {
                let ch = merkle_hash(child, memo);
                hasher.update(&ch);
            }
            *hasher.finalize().as_bytes()
        }
        TreeNode::Boolean { boolean, placement } => {
            let ha = merkle_hash(&boolean.a, memo);
            let hb = merkle_hash(&boolean.b, memo);
            let mut hasher = blake3::Hasher::new();
            hasher.update(b"bool");
            let mode_tag: u8 = match boolean.mode {
                ModeValue::Add => 1,
                ModeValue::Subtract => 2,
                ModeValue::Intersect => 3,
            };
            hasher.update(&[mode_tag]);
            hasher.update(&ha);
            hasher.update(&hb);
            if let Some(p) = placement {
                if let Ok(bytes) = serde_json::to_vec(p) {
                    hasher.update(&bytes);
                }
            }
            *hasher.finalize().as_bytes()
        }
    };
    memo.insert(key, hash);
    hash
}

fn analyze(
    node: &TreeNode,
    under_placement: bool,
    hashes: &mut HashMap<usize, [u8; 32]>,
    counts: &mut HashMap<[u8; 32], usize>,
    stats_by_hash: &mut HashMap<[u8; 32], NodeStats>,
    sample_node: &mut HashMap<[u8; 32], TreeNode>,
) -> NodeStats {
    match node {
        TreeNode::Part { part } => {
            let _ = merkle_hash(node, hashes);
            NodeStats {
                leaf_count: 1,
                all_planar: is_planar_spec(&part.solid),
                has_cut_or_inter: false,
            }
        }
        TreeNode::Fillet { .. }
        | TreeNode::BlendRewrite { .. }
        | TreeNode::ShellRewrite { .. }
        | TreeNode::SkipMarker { .. } => {
            let _ = merkle_hash(node, hashes);
            NodeStats {
                leaf_count: 1,
                all_planar: false,
                has_cut_or_inter: false,
            }
        }
        TreeNode::Group { group, .. } => {
            let mut leaf_count = 0usize;
            let mut all_planar = true;
            let mut has_cut_or_inter = false;
            for child in group {
                let s = analyze(
                    child,
                    under_placement,
                    hashes,
                    counts,
                    stats_by_hash,
                    sample_node,
                );
                leaf_count += s.leaf_count;
                all_planar &= s.all_planar;
                has_cut_or_inter |= s.has_cut_or_inter;
            }
            NodeStats {
                leaf_count,
                all_planar,
                has_cut_or_inter,
            }
        }
        TreeNode::Boolean { boolean, placement } => {
            let placed = under_placement || placement.is_some();
            let sa = analyze(
                &boolean.a,
                placed,
                hashes,
                counts,
                stats_by_hash,
                sample_node,
            );
            let sb = analyze(
                &boolean.b,
                placed,
                hashes,
                counts,
                stats_by_hash,
                sample_node,
            );
            let leaf_count = sa.leaf_count + sb.leaf_count;
            let all_planar = sa.all_planar && sb.all_planar;
            let has_cut_or_inter = sa.has_cut_or_inter
                || sb.has_cut_or_inter
                || matches!(boolean.mode, ModeValue::Intersect | ModeValue::Subtract);
            let stats = NodeStats {
                leaf_count,
                all_planar,
                has_cut_or_inter,
            };
            let hash = merkle_hash(node, hashes);
            if !placed {
                *counts.entry(hash).or_insert(0) += 1;
                stats_by_hash.entry(hash).or_insert_with(|| stats.clone());
                sample_node.entry(hash).or_insert_with(|| node.clone());
            }
            stats
        }
    }
}

fn select_targets(
    node: &TreeNode,
    in_curved_boolean: bool,
    is_member_root: bool,
    hashes: &HashMap<usize, [u8; 32]>,
    counts: &HashMap<[u8; 32], usize>,
    stats_by_hash: &HashMap<[u8; 32], NodeStats>,
    min_shared_curved_count: usize,
    max_shared_curved_leaves: usize,
    targets: &mut BTreeSet<[u8; 32]>,
) {
    match node {
        TreeNode::Group { group, .. } => {
            for child in group {
                select_targets(
                    child,
                    false,
                    true,
                    hashes,
                    counts,
                    stats_by_hash,
                    min_shared_curved_count,
                    max_shared_curved_leaves,
                    targets,
                );
            }
        }
        TreeNode::Boolean { boolean, placement } => {
            if placement.is_some() {
                return;
            }
            let Some(&hash) = hashes.get(&node_ptr(node)) else {
                return;
            };
            let Some(stats) = stats_by_hash.get(&hash) else {
                return;
            };
            let count = counts.get(&hash).copied().unwrap_or(0);
            let pure_planar_target = !is_member_root
                && stats.all_planar
                && stats.has_cut_or_inter
                && stats.leaf_count >= 2
                && (in_curved_boolean || count >= 2);
            let shared_curved_target = !is_member_root
                && !stats.all_planar
                && count >= min_shared_curved_count
                && stats.leaf_count >= 2
                && stats.leaf_count <= max_shared_curved_leaves;
            if pure_planar_target || shared_curved_target {
                targets.insert(hash);
                // Do not descend into an already-chosen maximal target.
                return;
            }
            let curved_here = in_curved_boolean || !stats.all_planar;
            select_targets(
                &boolean.a,
                curved_here,
                false,
                hashes,
                counts,
                stats_by_hash,
                min_shared_curved_count,
                max_shared_curved_leaves,
                targets,
            );
            select_targets(
                &boolean.b,
                curved_here,
                false,
                hashes,
                counts,
                stats_by_hash,
                min_shared_curved_count,
                max_shared_curved_leaves,
                targets,
            );
        }
        TreeNode::Part { .. }
        | TreeNode::Fillet { .. }
        | TreeNode::BlendRewrite { .. }
        | TreeNode::ShellRewrite { .. }
        | TreeNode::SkipMarker { .. } => {}
    }
}

fn map_members(tree: &TreeNode, csg: &Csg, out: &mut HashMap<NodeId, TreeNode>) {
    match (tree, csg) {
        (TreeNode::Group { group, .. }, Csg::Compound { members, .. }) => {
            for (t, c) in group.iter().zip(members.iter()) {
                map_members(t, c, out);
            }
        }
        (TreeNode::Boolean { .. }, Csg::Op { .. }) => {
            out.insert(super::node_of_csg(csg), tree.clone());
        }
        _ => {}
    }
}

/// Builds a [`MaterializeCtx`] for `tree` and its normalized `csg`. Always
/// returns a context so identical R1 leaves are cached across compound members;
/// when materialization is enabled, also selects pure-planar sub-booleans (and
/// optionally shared curved subtrees) and pre-builds shared targets once.
pub(crate) fn build_ctx(tree: &TreeNode, csg: &Csg) -> Option<Arc<MaterializeCtx>> {
    if std::env::var_os("LOOK_NO_MATERIALIZE").is_some() {
        return Some(Arc::new(MaterializeCtx {
            targets: BTreeSet::new(),
            member_trees: HashMap::new(),
            cache: Mutex::new(HashMap::new()),
            leaf_cache: Mutex::new(HashMap::new()),
            local_leaf_cache: Mutex::new(HashMap::new()),
        }));
    }
    let min_shared_curved_count = std::env::var("LOOK_SHARE_MIN_COUNT")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(4);
    let max_shared_curved_leaves = std::env::var("LOOK_SHARE_MAX_LEAVES")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    let mut hashes = HashMap::new();
    let mut counts = HashMap::new();
    let mut stats_by_hash = HashMap::new();
    let mut sample_node = HashMap::new();
    analyze(
        tree,
        false,
        &mut hashes,
        &mut counts,
        &mut stats_by_hash,
        &mut sample_node,
    );
    let mut targets = BTreeSet::new();
    select_targets(
        tree,
        false,
        true,
        &hashes,
        &counts,
        &stats_by_hash,
        min_shared_curved_count,
        max_shared_curved_leaves,
        &mut targets,
    );
    let mut member_trees = HashMap::new();
    if !targets.is_empty() {
        map_members(tree, csg, &mut member_trees);
    }
    let ctx = Arc::new(MaterializeCtx {
        targets: targets.clone(),
        member_trees,
        cache: Mutex::new(HashMap::new()),
        leaf_cache: Mutex::new(HashMap::new()),
        local_leaf_cache: Mutex::new(HashMap::new()),
    });
    // Pre-materialize targets shared across >= 2 occurrences before parallel
    // member dispatch so no two workers compute the same shared solid twice.
    let mut shared_ok = 0usize;
    if !targets.is_empty() {
        with_ctx(Some(ctx.clone()), || {
            for hash in &targets {
                if counts.get(hash).copied().unwrap_or(0) >= 2 {
                    if let Some(sub) = sample_node.get(hash) {
                        if get_or_materialize(&ctx, *hash, sub).is_some() {
                            shared_ok += 1;
                        }
                    }
                }
            }
        });
    }
    if shared_ok > 0 || (!targets.is_empty() && std::env::var_os("LOOK_TABLE_TIMING").is_some()) {
        eprintln!(
            "MATERIALIZE plan: {} target subtrees ({shared_ok} shared pre-built)",
            targets.len()
        );
    }
    Some(ctx)
}

fn get_or_materialize(
    ctx: &MaterializeCtx,
    hash: [u8; 32],
    subtree: &TreeNode,
) -> Option<LeafSolid> {
    if let Ok(guard) = ctx.cache.lock() {
        if let Some(entry) = guard.get(&hash) {
            return entry.clone();
        }
    }
    let built = materialize_subtree(subtree);
    if let Ok(mut guard) = ctx.cache.lock() {
        guard.insert(hash, built.clone());
    }
    built
}

fn materialize_subtree(subtree: &TreeNode) -> Option<LeafSolid> {
    let started = std::time::Instant::now();
    let csg = csg::normalize_tree(subtree).ok()?;
    let node = super::node_of_csg(&csg);
    let (leaves, f) = super::collect(&csg, &node).ok()?;
    let leaf = super::realize_as_leaf_solid(&leaves, &f, &node).ok()??;
    if std::env::var_os("LOOK_TABLE_TIMING").is_some() {
        eprintln!(
            "MATERIALIZE built subtree ({} leaves -> {} faces) in {:.2} s",
            leaves.len(),
            leaf.boundary().faces().len(),
            started.elapsed().as_secs_f64()
        );
    }
    Some(leaf)
}

fn shift_expr(expr: &Expr, offset: usize) -> Expr {
    match expr {
        Expr::Var(i) => Expr::Var(*i + offset as u32),
        Expr::Not(inner) => Expr::Not(Box::new(shift_expr(inner, offset))),
        Expr::And(args) => Expr::And(args.iter().map(|a| shift_expr(a, offset)).collect()),
        Expr::Or(args) => Expr::Or(args.iter().map(|a| shift_expr(a, offset)).collect()),
    }
}

fn collect_tree_substituted(
    tree: &TreeNode,
    ctx: &MaterializeCtx,
    hashes: &HashMap<usize, [u8; 32]>,
    node: &NodeId,
    is_root: bool,
    substituted: &mut usize,
) -> Result<(Vec<LeafSolid>, BoolFn), Refusal> {
    match tree {
        TreeNode::Boolean { boolean, placement } => {
            if placement.is_some() {
                let csg = csg::normalize_tree(tree)
                    .map_err(|nb| super::stage_refusal_not_built(node, nb.link()))?;
                return super::collect_uninterned(&csg, node);
            }
            if !is_root {
                if let Some(&hash) = hashes.get(&node_ptr(tree)) {
                    if ctx.targets.contains(&hash) {
                        if let Some(leaf) = get_or_materialize(ctx, hash, tree) {
                            *substituted += 1;
                            return Ok((vec![leaf], BoolFn::new(Expr::Var(0))));
                        }
                    }
                }
            }
            let (mut la, fa) =
                collect_tree_substituted(&boolean.a, ctx, hashes, node, false, substituted)?;
            let (lb, fb) =
                collect_tree_substituted(&boolean.b, ctx, hashes, node, false, substituted)?;
            let offset = la.len();
            let a_expr = fa.expr().clone();
            let b_expr = shift_expr(fb.expr(), offset);
            let expr = match boolean.mode {
                ModeValue::Add => Expr::Or(vec![a_expr, b_expr]),
                ModeValue::Intersect => Expr::And(vec![a_expr, b_expr]),
                ModeValue::Subtract => Expr::And(vec![a_expr, Expr::Not(Box::new(b_expr))]),
            };
            la.extend(lb);
            Ok((la, BoolFn::new(expr)))
        }
        TreeNode::Part { .. }
        | TreeNode::Fillet { .. }
        | TreeNode::BlendRewrite { .. }
        | TreeNode::ShellRewrite { .. }
        | TreeNode::Group { .. }
        | TreeNode::SkipMarker { .. } => {
            let csg = csg::normalize_tree(tree)
                .map_err(|nb| super::stage_refusal_not_built(node, nb.link()))?;
            super::collect_uninterned(&csg, node)
        }
    }
}

/// If `node` has a recorded member `TreeNode` in the active [`MaterializeCtx`]
/// and at least one target subtree materializes, returns the interned
/// `(leaves, f)` with those targets substituted as single [`LeafSolid`]s.
pub(crate) fn collect_for_member(node: &NodeId) -> Option<(Vec<LeafSolid>, BoolFn, usize)> {
    let ctx = current_ctx()?;
    if ctx.targets.is_empty() {
        return None;
    }
    let member_tree = ctx.member_trees.get(node)?;
    let mut hashes = HashMap::new();
    let _ = merkle_hash(member_tree, &mut hashes);
    let mut substituted = 0usize;
    let (leaves, f) =
        collect_tree_substituted(member_tree, &ctx, &hashes, node, true, &mut substituted).ok()?;
    if substituted == 0 {
        return None;
    }
    let (interned, interned_f) = super::intern_leaves(leaves, f);
    Some((interned, interned_f, substituted))
}
