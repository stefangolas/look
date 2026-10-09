//! BC-SHIM-1C contract tests: realized-root identity round-trips, the S3
//! provenance-chain rejection, the S5 dependency/invalidation rule, the S6
//! frontier complete/pending logic, and the T3.1 ParamTrace serde round-trip.
//!
//! No geometry is built; every value is a raw id or numeric placeholder.
#![deny(clippy::unwrap_used)]

use truck_epistemics::{
    CarrierRef, CarrierRefInvalid, CertificateRef, ClosureEvidence, CoverageError,
    CoverageFrontier, CoverageReference, CoveringPartition, DecisionEvidence, DecisionKey,
    DecisionKind, EventId, EvidenceLedger, InlineSpan, JointNode, LiftedChartTransition,
    LocationBox, ModelRef, NodeEnclosure, PairKey, ParamTrace, ParamWindow, Region, RegionState,
    RootKey, SpanOrSpanReference, UnresolvedObligation,
};

fn param_box() -> LocationBox {
    LocationBox::Param {
        u: (0.0, 1.0),
        v: (0.0, 1.0),
    }
}

fn pending_region(id: u64) -> Region {
    Region {
        id,
        domain: param_box(),
        state: RegionState::Pending,
    }
}

fn decision_key(
    root: &RootKey,
    kind: DecisionKind,
    versions: Vec<u64>,
    chart: Option<u64>,
) -> DecisionKey {
    DecisionKey {
        realized_root_keys: vec![root.clone()],
        semantic_locus_id: "locus/alpha".to_string(),
        decision_kind: kind,
        required_versions: versions,
        chart_sheet_data: chart,
        policy_family: "construction".to_string(),
    }
}

// ---------------------------------------------------------------------------
// S3 - realized identity and the provenance-chain check
// ---------------------------------------------------------------------------

#[test]
fn realized_identity_round_trips() {
    let root = RootKey::new("monocoque/root", 4, 7);
    let window = ParamWindow {
        u: (0.0, 0.5),
        v: (0.25, 1.0),
    };
    let carrier =
        CarrierRef::try_new(root.clone(), Some(window), Some(11)).expect("a realized root windows");
    assert_eq!(carrier.root, root);
    assert_eq!(carrier.quotient_and_sheet_id, Some(11));

    let json = serde_json::to_string(&carrier).expect("carrier serializes");
    let again: CarrierRef = serde_json::from_str(&json).expect("carrier re-parses");
    assert_eq!(again, carrier); // H-3: exact round-trip over the f64 window extents

    let root_json = serde_json::to_string(&root).expect("root serializes");
    let root_again: RootKey = serde_json::from_str(&root_json).expect("root re-parses");
    assert_eq!(root_again, root);
}

#[test]
fn carrier_ref_refuses_window_derived_root() {
    let root = RootKey::new("monocoque/root", 0, 7);
    assert!(!root.is_window_derived());

    let window = ParamWindow {
        u: (0.0, 1.0),
        v: (0.0, 1.0),
    };
    let carrier = CarrierRef::try_new(root, Some(window), None).expect("a realized root windows");

    let promoted = carrier.to_window_root(1, 7);
    assert!(promoted.is_window_derived());

    match CarrierRef::try_new(promoted.clone(), None, None) {
        Err(CarrierRefInvalid::RootIsWindow { provenance_root }) => {
            assert_eq!(provenance_root, promoted.provenance_root);
        }
        Ok(_) => panic!("a window-derived root must be refused (S3: no window-of-a-window)"),
    }
}

// ---------------------------------------------------------------------------
// S5 - the decision-key dependency rule and the evidence ledger
// ---------------------------------------------------------------------------

#[test]
fn decision_key_reuse_requires_matching_dependencies() {
    let root = RootKey::new("body", 2, 5);
    let stored = decision_key(&root, DecisionKind::Intersection, vec![5, 40], Some(3));
    let same = decision_key(&root, DecisionKind::Intersection, vec![5, 40], Some(3));
    assert!(stored.is_valid_for(&same));

    // A trim edit bumps the required domain versions -> no longer valid.
    let trim_edit = decision_key(&root, DecisionKind::Intersection, vec![5, 41], Some(3));
    assert!(!stored.is_valid_for(&trim_edit));

    // A different chart/sheet is a different dependency set.
    let other_chart = decision_key(&root, DecisionKind::Intersection, vec![5, 40], Some(9));
    assert!(!stored.is_valid_for(&other_chart));

    // A root-only fact's dependencies do not change across a trim edit.
    let root_fact = decision_key(&root, DecisionKind::RootOnlyCarrier, vec![5], None);
    let root_fact_after_trim = decision_key(&root, DecisionKind::RootOnlyCarrier, vec![5], None);
    assert!(root_fact.is_valid_for(&root_fact_after_trim));
}

#[test]
fn ledger_reuse_validates_dependencies_and_prefers_the_fresh_record() {
    let root = RootKey::new("body", 2, 5);
    let mut ledger = EvidenceLedger::new();

    let stale = DecisionEvidence {
        key: decision_key(&root, DecisionKind::Intersection, vec![5, 40], Some(3)),
        payload: "stale".to_string(),
        depends_on: Vec::new(),
    };
    ledger.record(stale.clone());

    let current = decision_key(&root, DecisionKind::Intersection, vec![5, 41], Some(3));
    assert!(
        ledger.reuse(&current).is_none(),
        "a stale dependency set must not win unconditionally"
    );

    ledger.record(DecisionEvidence {
        key: current.clone(),
        payload: "fresh".to_string(),
        depends_on: Vec::new(),
    });
    let reused = ledger.reuse(&current).expect("a matching record");
    assert_eq!(reused.payload, "fresh");
}

#[test]
fn snap_invalidates_trim_descendants_and_keeps_root_facts() {
    let root = RootKey::new("body", 1, 5);
    let root_key = decision_key(&root, DecisionKind::RootOnlyCarrier, vec![5], None);
    let trim_key = decision_key(&root, DecisionKind::Intersection, vec![5, 20], Some(3));

    // A descendant that does NOT name the snapped root but depends on the trim
    // decision: only the transitive closure can retire it.
    let descendant_key = DecisionKey {
        realized_root_keys: Vec::new(),
        semantic_locus_id: "locus/region".to_string(),
        decision_kind: DecisionKind::RegionIdentity,
        required_versions: vec![20],
        chart_sheet_data: Some(3),
        policy_family: "construction".to_string(),
    };

    let mut ledger = EvidenceLedger::new();
    ledger.record(DecisionEvidence {
        key: root_key.clone(),
        payload: "root".to_string(),
        depends_on: Vec::new(),
    });
    ledger.record(DecisionEvidence {
        key: trim_key.clone(),
        payload: "trim".to_string(),
        depends_on: Vec::new(),
    });
    ledger.record(DecisionEvidence {
        key: descendant_key.clone(),
        payload: "region".to_string(),
        depends_on: vec![trim_key.clone()],
    });

    let snap = root.snapped();
    assert_eq!(snap.provenance_root, root.provenance_root);
    assert_eq!(snap.realization_id, root.realization_id + 1);
    assert_eq!(snap.geometry_version, root.geometry_version);

    let removed = ledger.invalidate_descendants(&root);
    assert!(removed.contains(&trim_key));
    assert!(removed.contains(&descendant_key)); // transitive descendant
    assert!(!removed.contains(&root_key)); // root-only fact survives
    assert!(ledger.get(&root_key).is_some());
    assert!(ledger.get(&trim_key).is_none());
    assert!(ledger.get(&descendant_key).is_none());
    assert_eq!(ledger.len(), 1);
}

// ---------------------------------------------------------------------------
// S6 - the coverage frontier
// ---------------------------------------------------------------------------

#[test]
fn coverage_frontier_splits_to_complete() {
    let root = pending_region(1);
    let mut frontier = CoverageFrontier::new();
    frontier.insert(root.clone());
    assert!(!frontier.is_complete());
    assert_eq!(frontier.pending().len(), 1);
    assert_eq!(frontier.pending()[0].id, 1);

    let children = vec![
        Region {
            id: 2,
            domain: param_box(),
            state: RegionState::Excluded(CertificateRef(5)),
        },
        Region {
            id: 3,
            domain: param_box(),
            state: RegionState::Solved(ModelRef(9)),
        },
    ];
    let partition = CoveringPartition::verify(&root, children, |parent, kids| {
        parent.id == 1 && kids.len() == 2
    })
    .expect("the union check passes");
    assert_eq!(partition.children().len(), 2);

    frontier.split(1, partition).expect("region 1 is pending");
    assert!(frontier.is_complete());
    assert!(frontier.pending().is_empty());
    assert_eq!(frontier.terminal().len(), 2);
}

#[test]
fn coverage_frontier_refuses_unverified_partitions_and_unknown_regions() {
    let root = pending_region(1);

    assert!(matches!(
        CoveringPartition::verify(&root, Vec::new(), |_, _| true),
        Err(CoverageError::EmptyPartition)
    ));

    let child = pending_region(2);
    assert!(matches!(
        CoveringPartition::verify(&root, vec![child], |_, _| false),
        Err(CoverageError::PartitionDoesNotCover(1))
    ));

    let partition =
        CoveringPartition::verify(&root, vec![pending_region(2)], |_, _| true).expect("covers");
    let mut frontier = CoverageFrontier::new();
    assert!(matches!(
        frontier.split(1, partition),
        Err(CoverageError::UnknownRegion(1))
    ));
}

// ---------------------------------------------------------------------------
// T3.1 - the ParamTrace payload
// ---------------------------------------------------------------------------

#[test]
fn param_trace_round_trips() {
    let trace = ParamTrace {
        realization_id: 12,
        pair_key: PairKey { a: 1, b: 2 },
        branch_id: 3,
        joint_nodes: vec![
            JointNode {
                u: 0.0,
                v: 0.25,
                s: 0.5,
                t: 0.75,
            },
            JointNode {
                u: 1.0,
                v: 0.5,
                s: 1.5,
                t: 2.0,
            },
        ],
        node_enclosures: vec![NodeEnclosure {
            node: 0,
            u: (-0.1, 0.1),
            v: (0.1, 0.4),
            s: (0.4, 0.6),
            t: (0.6, 0.9),
        }],
        lifted_chart_transitions: vec![LiftedChartTransition {
            from_chart: 1,
            to_chart: 2,
            evidence: "degree-4 supported chart transition".to_string(),
        }],
        spans_or_span_references: vec![
            SpanOrSpanReference::Inline(InlineSpan {
                start_node: 0,
                end_node: 1,
            }),
            SpanOrSpanReference::Reference(7),
        ],
        endpoint_event_ids: vec![EventId(100), EventId(101)],
        closure_evidence: vec![ClosureEvidence {
            span_refs: vec![7],
            closed: true,
            detail: "coedge pair closed".to_string(),
        }],
        coverage_references: vec![CoverageReference {
            region_id: 4,
            certificate_ref: Some(5),
        }],
        unresolved_obligations: vec![UnresolvedObligation {
            obligation: "interior loop".to_string(),
            locus: Some(4),
        }],
    };

    let json = serde_json::to_string(&trace).expect("trace serializes");
    let again: ParamTrace = serde_json::from_str(&json).expect("trace re-parses");
    assert_eq!(again, trace); // H-3: exact round-trip over the f64 joint-node parameters
}
