//! The measured-facts walk of the drop-in executor binding (FCT-1 step 0).
//!
//! The top-node facts measurement (`tree_facts`), its top-node metadata/blend/
//! seam helpers, and the composable `(count, bbox)` recursion with its memos,
//! split verbatim out of `bd_bridge.rs`. The parent re-exports every root name
//! this region defined (`pub use facts::*;`) so no consumer path changes.

#![cfg_attr(
    not(test),
    warn(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented
    )
)]

use super::*;

/// The process-wide memo of measured facts, keyed by canonical node bytes.
pub(crate) fn facts_memo() -> &'static Mutex<HashMap<ContentKey, Facts>> {
    static MEMO: OnceLock<Mutex<HashMap<ContentKey, Facts>>> = OnceLock::new();
    MEMO.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The process-wide memo of one node's composable solid count and world bbox
/// contribution (judgement 3). Parts, groups and the fillet/boolean base
/// recursion record no diagnostics here, so the contribution is exactly
/// composable (`count` is integer addition, `min`/`max` are associative).
#[derive(Clone, Copy)]
pub(crate) struct CountUnion {
    /// The subtree's part count.
    count: u64,
    /// The subtree's world bbox minimum.
    min: [f64; 3],
    /// The subtree's world bbox maximum.
    max: [f64; 3],
}

pub(crate) fn count_memo() -> &'static Mutex<HashMap<ContentKey, CountUnion>> {
    static MEMO: OnceLock<Mutex<HashMap<ContentKey, CountUnion>>> = OnceLock::new();
    MEMO.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Measures the submitted tree with the recorded OCC top-node semantics.
///
/// FHC-FACTS-CACHE (layer a): the first evaluation of a node populates the
/// process-wide content-hash memo; every later content-identical node returns
/// the stored record bit-for-bit.
pub fn tree_facts(root: &TreeNode) -> Result<Facts, Refusal> {
    let Some(key) = content_key(root) else {
        return tree_facts_uncached(root);
    };
    if let Some(cached) = lock_memo(facts_memo()).get(&key).cloned() {
        FACTS_CACHE_HITS.with(|cell| cell.set(cell.get().saturating_add(1)));
        return Ok(cached);
    }
    let facts = tree_facts_uncached(root)?;
    lock_memo(facts_memo()).insert(key, facts.clone());
    Ok(facts)
}

pub(crate) fn tree_facts_uncached(root: &TreeNode) -> Result<Facts, Refusal> {
    let mut count = 0u64;
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let bbox_started = std::time::Instant::now();
    count_and_union(root, &mut count, &mut min, &mut max)?;
    add_phase(&PHASE_BBOX_NS, bbox_started);
    if count == 0 || !min[0].is_finite() {
        return Err(Refusal::Empty);
    }
    // BO-061 D1: the generation path NEVER invokes the certified membership
    // funnel. The facts' volume field is the arithmetic bracket over the
    // operands' own constructive priors (microseconds, no solver, no
    // subdivision). The certified funnel remains in the tree as the standalone
    // diagnostic [`certified_volume_bracket`], reachable only on an explicit
    // certify request; it fed no geometry, so this cannot move the part.
    let [volume_lo, volume_hi] = facts_volume_bracket(root)?;
    let volume = if volume_lo == volume_hi {
        volume_lo
    } else {
        0.5 * (volume_lo + volume_hi)
    };
    let seam_mismatch = top_seam_mismatch(root)?;
    let mut boolean_events = Vec::new();
    collect_boolean_events(root, &mut boolean_events)?;
    let blend = top_blend(root)?;
    let (label, color, rows) = top_metadata(root)?;
    let inter_member_evidence = inter_member_evidence(root);
    // CT-220: the fold stats of this evaluation are captured into the record so
    // a later content-identical evaluation returns them bit-for-bit.
    let fold = fold_stats();
    // CT-100: the global scheduler's stats of this evaluation, captured the
    // same way (a memo hit returns them bit-for-bit).
    let scheduler = scheduler_stats();
    // CT-210: the hierarchy fast-path stats of this evaluation, captured the
    // same way (a memo hit returns them bit-for-bit).
    let hierarchy = hierarchy_stats();
    Ok(Facts {
        solid_count: count,
        volume,
        volume_bracket: [volume_lo, volume_hi],
        bbox: [min, max],
        seam_mismatch,
        boolean_events,
        blend,
        label,
        color,
        rows,
        inter_member_evidence,
        fold,
        scheduler,
        hierarchy,
    })
}

/// RZ-76: the explicit inter-member state of a group row with more than one
/// member. A group with zero or one member has no inter-member relation, and
/// every non-group node has none either; both answer `None`. The state is
/// never inferred from geometry: it is the named, deliberate gap.
pub(crate) fn inter_member_evidence(root: &TreeNode) -> Option<InterMemberEvidence> {
    match root {
        TreeNode::Group { group, .. } if group.len() > 1 => Some(InterMemberEvidence::Unresolved),
        TreeNode::Group { .. }
        | TreeNode::Part { .. }
        | TreeNode::Boolean { .. }
        | TreeNode::Fillet { .. }
        | TreeNode::SkipMarker { .. } => None,
    }
}

/// The certified blend fact of a single fillet top node (AUTHOR-EXT-FILLET-HALO):
/// the base must be a part (depth-1), its recorded carrier must be in the
/// fillet vocabulary, and every recorded edge selector must resolve. A
/// non-fillet top node carries no blend.
pub(crate) fn top_blend(root: &TreeNode) -> Result<Option<BlendFacts>, Refusal> {
    match root {
        TreeNode::Fillet { fillet } => Ok(Some(fillet_blend(fillet)?)),
        _ => Ok(None),
    }
}

/// The depth-1 base part of a fillet node, or the typed refusal naming the
/// open carrier. A fillet of a group or of another op node is the recorded
/// open composition cell and never recurses silently.
pub(crate) fn fillet_base_part(fillet: &FilletNode) -> Result<&PartSpec, Refusal> {
    match fillet.base.as_ref() {
        TreeNode::Part { part } => Ok(part),
        TreeNode::Group { .. } | TreeNode::Boolean { .. } | TreeNode::Fillet { .. } => {
            Err(envelope_refuse!(
                Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
                ""
            ))
        }
        TreeNode::SkipMarker { .. } => Err(skip_marker_refusal()),
    }
}

/// The certified blend fact of one fillet node: dispatch the recorded base
/// carrier + radius + edge selectors into the landed blend profile machinery
/// (`binding::fillet_facts`). An unresolvable selector and a certified-solve
/// refusal both surface typed; nothing is approximated.
pub(crate) fn fillet_blend(fillet: &FilletNode) -> Result<BlendFacts, Refusal> {
    let part = fillet_base_part(fillet)?;
    let base = match &part.solid {
        SolidSpec::Box {
            length,
            width,
            height,
        } => FilletBaseRow::Box {
            length: *length,
            width: *width,
            height: *height,
        },
        _ => {
            return Err(envelope_refuse!(
                Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
                ""
            ));
        }
    };
    let row = FilletRow {
        base,
        radius: fillet.radius,
        edges: fillet.edges.clone(),
    };
    let outcome = crate::python::binding::fillet_facts(&row).map_err(fillet_refusal_to_refusal)?;
    Ok(BlendFacts {
        kind: "fillet",
        radius: outcome.radius,
        edges: outcome.edges,
        max_profile_width: outcome.max_profile_width,
    })
}

/// Maps the binding-layer fillet refusal into the executor's refusal
/// vocabulary: an unresolvable selector names the open carrier
/// (`NonCanonicalCarrier`), an invalid request is the empty domain, and a
/// certified blend refusal keeps the construct layer's case.
pub(crate) fn fillet_refusal_to_refusal(refusal: FilletRefusal) -> Refusal {
    match refusal {
        FilletRefusal::InvalidInput => Refusal::Empty,
        FilletRefusal::UnresolvableEdge | FilletRefusal::Blend(_) => {
            envelope_refuse!(
                Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
                ""
            )
        }
    }
}

/// The top node's recorded metadata plus, for a group top node, the per-row
/// breakdown of its IMMEDIATE children (each nested group row carrying its own
/// recursive aggregate and its own `rows` sub-list). The breakdown is an
/// addition only: it recomputes each child with the same aggregate arithmetic
/// and never changes the top-level facts. A part top node carries no rows; a
/// boolean top node carries no metadata.
pub(crate) fn top_metadata(
    root: &TreeNode,
) -> Result<(Option<String>, Option<String>, Option<Vec<RowFacts>>), Refusal> {
    match root {
        TreeNode::Part { part } => Ok((part.label.clone(), part.color.clone(), None)),
        TreeNode::Group {
            group,
            label,
            color,
        } => {
            let mut rows = Vec::with_capacity(group.len());
            for child in group {
                rows.push(child_row_facts(child)?);
            }
            Ok((label.clone(), color.clone(), Some(rows)))
        }
        TreeNode::Boolean { .. } => Ok((None, None, None)),
        TreeNode::Fillet { .. } => Ok((None, None, None)),
        TreeNode::SkipMarker { .. } => Err(skip_marker_refusal()),
    }
}

/// One immediate child's row facts, using the aggregate path's arithmetic. A
/// group child recurses so its row carries its own descendant aggregate and
/// its own `rows` sub-list; every other child carries no sub-list.
pub(crate) fn child_row_facts(node: &TreeNode) -> Result<RowFacts, Refusal> {
    let mut count = 0u64;
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    count_and_union(node, &mut count, &mut min, &mut max)?;
    // BO-061 D1: a row's volume fact is the same arithmetic bracket as the
    // aggregate path; the certified funnel is never invoked on the facts path.
    let [row_lo, row_hi] = facts_volume_bracket(node)?;
    let volume = if row_lo == row_hi {
        row_lo
    } else {
        0.5 * (row_lo + row_hi)
    };
    let (label, rows) = match node {
        TreeNode::Part { part } => (part.label.clone(), None),
        TreeNode::Group { group, label, .. } => {
            let mut sub = Vec::with_capacity(group.len());
            for child in group {
                sub.push(child_row_facts(child)?);
            }
            (label.clone(), Some(sub))
        }
        TreeNode::Boolean { .. } => (None, None),
        TreeNode::Fillet { .. } => (None, None),
        TreeNode::SkipMarker { .. } => (None, None),
    };
    Ok(RowFacts {
        label,
        solid_count: count,
        volume,
        bbox: [min, max],
        rows,
        inter_member_evidence: inter_member_evidence(node),
    })
}

/// The seam certificate of a single closed halo loft row, when the top node is
/// exactly one part carrying a `closed` loft. A non-closing chain refuses
/// typed with the mismatch evidence; open chains and non-loft rows carry no
/// seam (`None`).
pub(crate) fn top_seam_mismatch(root: &TreeNode) -> Result<Option<f64>, Refusal> {
    match root {
        TreeNode::Part { part } => match &part.solid {
            SolidSpec::Loft {
                sections, closed, ..
            } => {
                if let Ok(validated) = loft_sections(sections) {
                    let mismatch = loft_seam_mismatch(&validated, *closed)?;
                    if *closed {
                        Ok(Some(mismatch))
                    } else {
                        Ok(None)
                    }
                } else if *closed {
                    // A closed halo chain has no smooth certificate: the seam
                    // identity is only defined over the recorded line carrier.
                    Err(open_smooth_loft())
                } else {
                    Ok(None)
                }
            }
            _ => Ok(None),
        },
        // A routed boolean row measures its base operand (the tool is a
        // certificate witness); the dispatch validates the pair.
        TreeNode::Boolean { boolean, .. } => {
            dispatch_boolean(boolean)?;
            top_seam_mismatch(&boolean.a)
        }
        // A fillet row measures its base operand; the base must be a part.
        TreeNode::Fillet { fillet } => {
            fillet_base_part(fillet)?;
            top_seam_mismatch(&fillet.base)
        }
        TreeNode::Group { .. } => Ok(None),
        // A skip marker has no loft seam to certify.
        TreeNode::SkipMarker { .. } => Err(skip_marker_refusal()),
    }
}

/// Recursively counts every part and unions every part's world bbox. The
/// per-subtree contribution is memoized (judgement 3): a content-identical
/// subtree composes from its cached `(count, bbox)` contribution instead of
/// being re-walked. `count`/`min`/`max` composition is exact, so the aggregate
/// is bit-identical to the uncached recursion.
pub(crate) fn count_and_union(
    node: &TreeNode,
    count: &mut u64,
    min: &mut [f64; 3],
    max: &mut [f64; 3],
) -> Result<(), Refusal> {
    let contribution = count_union_of(node)?;
    *count = count.saturating_add(contribution.count);
    for axis in 0..3 {
        min[axis] = min[axis].min(contribution.min[axis]);
        max[axis] = max[axis].max(contribution.max[axis]);
    }
    Ok(())
}

/// The memoized composable `(count, bbox)` contribution of one subtree.
pub(crate) fn count_union_of(node: &TreeNode) -> Result<CountUnion, Refusal> {
    let key = content_key(node);
    if let Some(key) = &key
        && let Some(cached) = lock_memo(count_memo()).get(key).copied()
    {
        COUNT_CACHE_HITS.with(|cell| cell.set(cell.get().saturating_add(1)));
        return Ok(cached);
    }
    let mut contribution = CountUnion {
        count: 0,
        min: [f64::INFINITY; 3],
        max: [f64::NEG_INFINITY; 3],
    };
    count_union_uncached(node, &mut contribution)?;
    if let Some(key) = key {
        lock_memo(count_memo()).insert(key, contribution);
    }
    Ok(contribution)
}

/// The uncached `(count, bbox)` recursion of one subtree; group children go
/// back through the memoized entry so a shared subtree is walked once.
pub(crate) fn count_union_uncached(node: &TreeNode, out: &mut CountUnion) -> Result<(), Refusal> {
    match node {
        TreeNode::Part { part } => {
            out.count = out.count.saturating_add(1);
            let bbox = part_world_bbox(part)?;
            for axis in 0..3 {
                out.min[axis] = out.min[axis].min(bbox[0][axis]);
                out.max[axis] = out.max[axis].max(bbox[1][axis]);
            }
            Ok(())
        }
        // A routed boolean row's measured geometry is its base operand; the
        // dispatch validates the pair (a refused pair propagates its typed
        // envelope case) and the routed event is collected separately.
        TreeNode::Boolean { boolean, placement } => {
            dispatch_boolean(boolean)?;
            // BO-063: a placed boolean measures its base operand and transforms
            // the measured contribution with the placement (facts transform with
            // the placement -- the Part precedent). An unplaced row keeps the
            // landed direct recursion byte-for-byte.
            match placement {
                Some(placement) => {
                    let mut sub = CountUnion {
                        count: 0,
                        min: [f64::INFINITY; 3],
                        max: [f64::NEG_INFINITY; 3],
                    };
                    count_union_uncached(&boolean.a, &mut sub)?;
                    let bbox = placement.transform_bbox([sub.min, sub.max]);
                    out.count = out.count.saturating_add(sub.count);
                    for axis in 0..3 {
                        out.min[axis] = out.min[axis].min(bbox[0][axis]);
                        out.max[axis] = out.max[axis].max(bbox[1][axis]);
                    }
                    Ok(())
                }
                None => count_union_uncached(&boolean.a, out),
            }
        }
        // A fillet row's measured geometry is its base operand; the blend
        // certificate is validated here (so a nested fillet is certified too)
        // and measured separately by `top_blend` for a fillet top node.
        TreeNode::Fillet { fillet } => {
            fillet_blend(fillet)?;
            count_union_uncached(&fillet.base, out)
        }
        TreeNode::Group { group, .. } => {
            for child in group {
                let child = count_union_of(child)?;
                out.count = out.count.saturating_add(child.count);
                for axis in 0..3 {
                    out.min[axis] = out.min[axis].min(child.min[axis]);
                    out.max[axis] = out.max[axis].max(child.max[axis]);
                }
            }
            Ok(())
        }
        // A skip marker carries no geometry to count or bound.
        TreeNode::SkipMarker { .. } => Err(skip_marker_refusal()),
    }
}
