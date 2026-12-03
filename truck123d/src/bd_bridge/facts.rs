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

/// How certain the measured `bbox` is (FCT-1). A boolean result's bbox is
/// `exact` only where the rule proves the box is the result's own (a union's
/// componentwise box union); a difference/intersection carries `outer_bound`
/// because the true result is contained in it. A placement preserves the
/// grade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BboxGrade {
    /// The recorded box is the result's exact axis-aligned bound.
    Exact,
    /// The recorded box contains the result's true bound.
    OuterBound,
}

/// How certain the measured `solid_count` is (FCT-1). Never report a bound as
/// exact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SolidCountGrade {
    /// The recorded count is the result's exact connected-component count.
    Exact,
    /// The true count is at least the recorded count (an uncertified overlap
    /// edge may still separate).
    LowerBound,
    /// The recorded count is bounded: `[1, count(a) + count(b) + ...]`; the
    /// true count lies in that bracket.
    Bracket,
}

impl BboxGrade {
    /// The serialized state name the facts row carries.
    pub const fn as_str(self) -> &'static str {
        match self {
            BboxGrade::Exact => "exact",
            BboxGrade::OuterBound => "outer_bound",
        }
    }

    /// The weaker (more conservative) of two grades.
    fn meet(self, other: BboxGrade) -> BboxGrade {
        match (self, other) {
            (BboxGrade::Exact, BboxGrade::Exact) => BboxGrade::Exact,
            _ => BboxGrade::OuterBound,
        }
    }
}

impl SolidCountGrade {
    /// The serialized state name the facts row carries.
    pub const fn as_str(self) -> &'static str {
        match self {
            SolidCountGrade::Exact => "exact",
            SolidCountGrade::LowerBound => "lower_bound",
            SolidCountGrade::Bracket => "bracket",
        }
    }

    /// The weaker (more conservative) of two grades: a bracket dominates a
    /// lower bound, which dominates an exact count.
    fn meet(self, other: SolidCountGrade) -> SolidCountGrade {
        use SolidCountGrade::{Bracket, Exact, LowerBound};
        match (self, other) {
            (Exact, Exact) => Exact,
            (Bracket, _) | (_, Bracket) => Bracket,
            (LowerBound, _) | (_, LowerBound) => LowerBound,
        }
    }
}

/// The process-wide memo of one node's composable solid count and world bbox
/// contribution (judgement 3). Parts, groups and the fillet/boolean base
/// recursion record no diagnostics here, so the contribution is exactly
/// composable (`count` is integer addition, `min`/`max` are associative).
#[derive(Clone, Copy)]
pub(crate) struct CountUnion {
    /// The subtree's measured solid count (see `solid_count_grade`).
    count: u64,
    /// The subtree's world bbox minimum.
    min: [f64; 3],
    /// The subtree's world bbox maximum.
    max: [f64; 3],
    /// The grade of the measured bbox.
    bbox_grade: BboxGrade,
    /// The grade of the measured solid count.
    solid_count_grade: SolidCountGrade,
}

impl CountUnion {
    /// The empty composable contribution (an empty group).
    fn empty() -> Self {
        CountUnion {
            count: 0,
            min: [f64::INFINITY; 3],
            max: [f64::NEG_INFINITY; 3],
            bbox_grade: BboxGrade::Exact,
            solid_count_grade: SolidCountGrade::Exact,
        }
    }

    /// Composes one independent contribution (a group member or a union
    /// operand): counts add, boxes union, and the grades take the weaker.
    fn accumulate(&mut self, other: CountUnion) {
        self.count = self.count.saturating_add(other.count);
        for axis in 0..3 {
            self.min[axis] = self.min[axis].min(other.min[axis]);
            self.max[axis] = self.max[axis].max(other.max[axis]);
        }
        self.bbox_grade = self.bbox_grade.meet(other.bbox_grade);
        self.solid_count_grade = self.solid_count_grade.meet(other.solid_count_grade);
    }

    /// Applies a rigid placement to the recorded box (BO-063): the placement
    /// transforms the result's facts exactly as it did before FCT-1.
    fn place(mut self, placement: &Placement) -> Self {
        [self.min, self.max] = placement.transform_bbox([self.min, self.max]);
        self
    }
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
    // A scaled part is answered by the realize path only: these facts read
    // placements as rigid motions.
    if contains_scaled_part(root) {
        return Err(envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
            "a scaled part is answered by the realize path, not these facts"
        ));
    }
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
    let bbox_started = std::time::Instant::now();
    let measured = count_union_of(root)?;
    add_phase(&PHASE_BBOX_NS, bbox_started);
    if measured.count == 0 || !measured.min[0].is_finite() {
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
        solid_count: measured.count,
        solid_count_grade: measured.solid_count_grade,
        volume,
        volume_bracket: [volume_lo, volume_hi],
        bbox: [measured.min, measured.max],
        bbox_grade: measured.bbox_grade,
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
        | TreeNode::BlendRewrite { .. }
        | TreeNode::ShellRewrite { .. }
        | TreeNode::SkipMarker { .. } => None,
    }
}

/// Whether any part of the tree carries a recorded scale.
pub(crate) fn contains_scaled_part(node: &TreeNode) -> bool {
    match node {
        TreeNode::Part { part } => part.scale.is_some(),
        TreeNode::Group { group, .. } => group.iter().any(contains_scaled_part),
        TreeNode::Boolean { boolean, .. } => {
            contains_scaled_part(&boolean.a) || contains_scaled_part(&boolean.b)
        }
        TreeNode::Fillet { fillet } => contains_scaled_part(&fillet.base),
        TreeNode::BlendRewrite { blend_rewrite } => contains_scaled_part(&blend_rewrite.base),
        TreeNode::ShellRewrite { shell_rewrite } => contains_scaled_part(&shell_rewrite.base),
        TreeNode::SkipMarker { .. } => false,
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
        TreeNode::Group { .. }
        | TreeNode::Boolean { .. }
        | TreeNode::Fillet { .. }
        | TreeNode::BlendRewrite { .. }
        | TreeNode::ShellRewrite { .. } => Err(envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
            ""
        )),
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
        TreeNode::Fillet { .. } | TreeNode::BlendRewrite { .. } | TreeNode::ShellRewrite { .. } => {
            Ok((None, None, None))
        }
        TreeNode::SkipMarker { .. } => Err(skip_marker_refusal()),
    }
}

/// One immediate child's row facts, using the aggregate path's arithmetic. A
/// group child recurses so its row carries its own descendant aggregate and
/// its own `rows` sub-list; every other child carries no sub-list.
pub(crate) fn child_row_facts(node: &TreeNode) -> Result<RowFacts, Refusal> {
    let measured = count_union_of(node)?;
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
        TreeNode::Fillet { .. } | TreeNode::BlendRewrite { .. } | TreeNode::ShellRewrite { .. } => {
            (None, None)
        }
        TreeNode::SkipMarker { .. } => (None, None),
    };
    Ok(RowFacts {
        label,
        solid_count: measured.count,
        volume,
        bbox: [measured.min, measured.max],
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
        TreeNode::BlendRewrite { .. } | TreeNode::ShellRewrite { .. } => Ok(None),
        TreeNode::Group { .. } => Ok(None),
        // A skip marker has no loft seam to certify.
        TreeNode::SkipMarker { .. } => Err(skip_marker_refusal()),
    }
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
    let contribution = count_union_uncached(node)?;
    if let Some(key) = key {
        lock_memo(count_memo()).insert(key, contribution);
    }
    Ok(contribution)
}

/// The uncached `(count, bbox)` recursion of one subtree; group children go
/// back through the memoized entry so a shared subtree is walked once.
pub(crate) fn count_union_uncached(node: &TreeNode) -> Result<CountUnion, Refusal> {
    match node {
        TreeNode::Part { part } => {
            let bbox = part_world_bbox(part)?;
            Ok(CountUnion {
                count: 1,
                min: bbox[0],
                max: bbox[1],
                bbox_grade: BboxGrade::Exact,
                solid_count_grade: SolidCountGrade::Exact,
            })
        }
        // FCT-1: a boolean row's measured geometry is the RESULT, not its base
        // operand. The dispatch still validates the pair (a refused pair
        // propagates its typed envelope case) and the routed event is collected
        // separately.
        TreeNode::Boolean { boolean, placement } => {
            dispatch_boolean(boolean)?;
            let measured = match boolean.mode {
                crate::facade::ModeValue::Add => union_contribution(boolean)?,
                crate::facade::ModeValue::Subtract => difference_contribution(boolean)?,
                crate::facade::ModeValue::Intersect => intersection_contribution(boolean)?,
            };
            // BO-063: a placed boolean transforms the measured contribution with
            // the placement (facts transform with the placement -- the Part
            // precedent). An unplaced row keeps the measured geometry unchanged.
            Ok(match placement {
                Some(placement) => measured.place(placement),
                None => measured,
            })
        }
        // A fillet row's measured geometry is its base operand; the blend
        // certificate is validated here (so a nested fillet is certified too)
        // and measured separately by `top_blend` for a fillet top node.
        TreeNode::Fillet { fillet } => {
            fillet_blend(fillet)?;
            count_union_of(&fillet.base)
        }
        TreeNode::BlendRewrite { .. } | TreeNode::ShellRewrite { .. } => Err(envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
            "blend/shell rewrite facts are answered through bd_realize_facts"
        )),
        TreeNode::Group { group, .. } => {
            let mut total = CountUnion::empty();
            for child in group {
                total.accumulate(count_union_of(child)?);
            }
            Ok(total)
        }
        // A skip marker carries no geometry to count or bound.
        TreeNode::SkipMarker { .. } => Err(skip_marker_refusal()),
    }
}

/// FCT-1 union facts: the componentwise operand-box union (exact) and the
/// result's connected-component count from the CT-202 interaction graph,
/// refined by the fold's certified positive-volume overlap.
///
/// Hull-disjoint components are certified separate by the graph (an absent
/// edge is a disjointness proof). An edge whose operands are both unrotated box
/// carriers is certified to overlap with positive volume exactly when their
/// world boxes intersect with positive extent; every other edge stays
/// uncertified, so the reported component count is a `lower_bound`.
fn union_contribution(boolean: &BooleanNode) -> Result<CountUnion, Refusal> {
    // Flatten the same-mode fold so the graph sees the recorded operands rather
    // than one nested union per binary cell.
    let mut operands: Vec<&TreeNode> = Vec::new();
    fold_collect_union(&boolean.a, &mut operands);
    fold_collect_union(&boolean.b, &mut operands);
    let mut contributions = Vec::with_capacity(operands.len());
    for operand in &operands {
        contributions.push(count_union_of(operand)?);
    }
    let mut total = CountUnion::empty();
    for contribution in &contributions {
        total.accumulate(*contribution);
    }
    // An empty group operand contributes no solid and no finite box; it is not
    // a graph vertex (its empty box would violate HullBox's corner order).
    let mut graph_operands = Vec::with_capacity(operands.len());
    let mut graph_contributions = Vec::with_capacity(contributions.len());
    for (operand, contribution) in operands.iter().zip(contributions.iter()) {
        if contribution.count == 0 {
            continue;
        }
        graph_operands.push(*operand);
        graph_contributions.push(*contribution);
    }
    if graph_contributions.is_empty() {
        return Ok(total);
    }
    let n = graph_contributions.len();
    let mut parent: Vec<usize> = (0..n).collect();
    let mut edges: Vec<(usize, usize)> = Vec::new();
    for i in 0..n {
        for j in (i + 1)..n {
            let a = &graph_contributions[i];
            let b = &graph_contributions[j];
            let overlap = (0..3).all(|k| a.min[k] <= b.max[k] && b.min[k] <= a.max[k]);
            if overlap {
                edges.push((i, j));
                let mut ri = i;
                while parent[ri] != ri {
                    ri = parent[ri];
                }
                let mut rj = j;
                while parent[rj] != rj {
                    rj = parent[rj];
                }
                if ri != rj {
                    parent[rj] = ri;
                }
            }
        }
    }
    let atomic = graph_contributions
        .iter()
        .all(|c| c.count == 1 && c.solid_count_grade == SolidCountGrade::Exact);
    if atomic {
        let components = (0..n).filter(|&i| parent[i] == i).count() as u64;
        let certified = edges.iter().all(|&(i, j)| {
            certified_positive_overlap(
                graph_operands[i],
                graph_operands[j],
                &graph_contributions[i],
                &graph_contributions[j],
            )
        });
        total.count = components;
        total.solid_count_grade = if certified {
            SolidCountGrade::Exact
        } else {
            SolidCountGrade::LowerBound
        };
        // A union's bbox is exactly the componentwise union of the operand
        // boxes; if an operand box is only an outer bound, the union is too.
        // (The accumulate above already set that grade.)
    } else {
        // A non-atomic operand carries its own internal count uncertainty.
        // Report the measured sum as the upper end of a bracket.
        total.solid_count_grade = SolidCountGrade::Bracket;
    }
    Ok(total)
}

/// Collects the flat same-mode `Add` operands in recorded order (the CT-202
/// graph's operand list). A nested `Add` fold is expanded; every other node is
/// one operand.
fn fold_collect_union<'a>(node: &'a TreeNode, out: &mut Vec<&'a TreeNode>) {
    match node {
        // A placed nested union is a transformed result, not a plain operand;
        // keep it whole so its placement is applied by the recursion.
        TreeNode::Boolean {
            boolean,
            placement: None,
        } if boolean.mode == crate::facade::ModeValue::Add => {
            fold_collect_union(&boolean.a, out);
            fold_collect_union(&boolean.b, out);
        }
        _ => out.push(node),
    }
}

/// Whether two operands are certified to overlap with positive volume. The
/// certificate is deliberately narrow and sound: two unrotated, unmirrored
/// box carriers overlap with positive volume exactly when their exact world
/// boxes intersect with positive extent on every axis. Every other carrier is
/// `false` (uncertified), which makes the caller report a lower bound.
fn certified_positive_overlap(
    a: &TreeNode,
    b: &TreeNode,
    ca: &CountUnion,
    cb: &CountUnion,
) -> bool {
    if plain_box_part(a).is_none() || plain_box_part(b).is_none() {
        return false;
    }
    (0..3).all(|axis| {
        let lo = ca.min[axis].max(cb.min[axis]);
        let hi = ca.max[axis].min(cb.max[axis]);
        hi > lo
    })
}

/// One unrotated, unmirrored box part, whose world box is exact.
fn plain_box_part(node: &TreeNode) -> Option<&PartSpec> {
    let TreeNode::Part { part } = node else {
        return None;
    };
    if !matches!(part.solid, SolidSpec::Box { .. })
        || part.rotation.is_some()
        || part.mirror.is_some()
        || part.rz != 0.0
    {
        return None;
    }
    Some(part)
}

/// FCT-1 difference facts: the base's box is an outer bound (`A - B` is a
/// subset of `A`), and the count is the bracket `[1, count(a) + count(b)]`
/// until a realized result supplies the exact count.
fn difference_contribution(boolean: &BooleanNode) -> Result<CountUnion, Refusal> {
    let base = count_union_of(&boolean.a)?;
    let tool = count_union_of(&boolean.b)?;
    Ok(CountUnion {
        count: upper_count(base, tool),
        min: base.min,
        max: base.max,
        bbox_grade: BboxGrade::OuterBound,
        solid_count_grade: SolidCountGrade::Bracket,
    })
}

/// FCT-1 intersection facts: the componentwise box intersection is an outer
/// bound. A disjoint intersection is a valid EMPTY result (OCC returns the
/// empty solid; the volume funnel certifies [0, 0]), never a refusal
/// (orchestrator amendment 2026-11-02: the packet's "refuses typed Empty" was
/// wrong and regressed three base tests). Any box is an outer bound of the
/// empty set, so the base's box is reported, graded `outer_bound`. The count
/// is the same bracket as a difference.
fn intersection_contribution(boolean: &BooleanNode) -> Result<CountUnion, Refusal> {
    let base = count_union_of(&boolean.a)?;
    let tool = count_union_of(&boolean.b)?;
    let mut min = [0.0; 3];
    let mut max = [0.0; 3];
    let mut disjoint = false;
    for axis in 0..3 {
        min[axis] = base.min[axis].max(tool.min[axis]);
        max[axis] = base.max[axis].min(tool.max[axis]);
        if min[axis] > max[axis] {
            disjoint = true;
        }
    }
    if disjoint {
        min = base.min;
        max = base.max;
    }
    Ok(CountUnion {
        count: upper_count(base, tool),
        min,
        max,
        bbox_grade: BboxGrade::OuterBound,
        solid_count_grade: SolidCountGrade::Bracket,
    })
}

/// The upper end of a `[1, count(a) + count(b)]` solid-count bracket.
fn upper_count(a: CountUnion, b: CountUnion) -> u64 {
    a.count.saturating_add(b.count).max(1)
}
