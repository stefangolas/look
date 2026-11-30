#![allow(
    dead_code,
    unused_imports,
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::redundant_closure,
    clippy::approx_constant,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use truck123d::test_internals::atlas;
use truck123d::test_internals::bd_bridge;
use truck123d::test_internals::bo020_shim;
use truck123d::test_internals::csg;
use truck123d::test_internals::exceptions;
use truck123d::test_internals::facade;
use truck123d::test_internals::gil;
use truck123d::test_internals::glb_emit;
use truck123d::test_internals::leaf;
use truck123d::test_internals::marshal;
use truck123d::test_internals::python;
use truck123d::test_internals::stitch;

mod kernel {
    pub mod boolean {
        pub mod nary {
            pub use truck_shapeops::boolean::nary::*;

            pub(crate) fn not_built(link: &'static str) -> truck_epistemics::realize::Cause {
                use truck_epistemics::realize::{Backing, Cause, Evidence, RefusalKind};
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

            // Formatted by its owning crate (edition 2021), not this one.
            #[rustfmt::skip]
            #[path = "../../../../../vendor/truck/truck-shapeops/src/boolean/carrier_bspline.rs"]
            pub mod carrier_bspline;
        }
        pub mod arrangement {
            pub use truck_shapeops::boolean::arrangement::*;
        }
        pub mod cert_check {
            pub use truck_shapeops::boolean::cert_check::*;
        }
        pub mod witness {
            pub use truck_shapeops::boolean::witness::*;
        }
    }
}
pub use kernel::boolean;

pub use bd_bridge::{PartSpec, ProfileEdge, SolidSpec, TreeNode};
pub use exceptions::{Refused, TruckError, Unresolved};
pub use marshal::ExceptionClass;

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Serialize;
use truck_base::evidence::Budget;
use truck_shapeops::boolean::arrangement::exclusion::{
    ExclusionCounters, PairCensus, ResidueCause, Tt5CensusReport, census_pair,
};
use truck_shapeops::boolean::contact::{nary_contact, tt5_census};
use truck_shapeops::boolean::nary::{
    CertifiedTraceChain, Contacts, FaceIncidencePair, FacePairContact, LeafSolid, PairOutcome,
};
use truck_shapeops::boolean::trace_census::{TraceCensus, census};

use crate::csg::{Placement, Recipe};

const BUDGET_SUBDIVISIONS: u32 = 256;
const BUDGET_DEPTH: u32 = 64;
const MAX_GRAPH_CELLS: usize = 64;
const MONO_SWEEP_SECONDS: f64 = 121.0;
const MONO_SWEEP_PAIRS: usize = 124;
const COST_STOP_FACTOR: f64 = 5.0;

fn placement() -> Placement {
    let value = serde_json::json!({
        "m": {"rows": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                        [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
        "det_sign": 1
    });
    serde_json::from_value(value).expect("identity placement")
}

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("corpus")
        .join("ttc")
        .join("trees")
        .join("f1")
        .join("fixtures")
        .join("engine_cover_sheets.json")
}

fn sheets_operands() -> (SolidSpec, SolidSpec) {
    let path = fixture_path();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let TreeNode::Boolean { boolean, .. } =
        serde_json::from_str::<TreeNode>(&text).expect("a recorded boolean tree parses")
    else {
        panic!("engine_cover_sheets is not a boolean subtree");
    };
    let operand = |node: &TreeNode| -> SolidSpec {
        match node {
            TreeNode::Part { part } => part.solid.clone(),
            other => panic!("engine sheet operand is not a part: {other:?}"),
        }
    };
    (operand(&boolean.a), operand(&boolean.b))
}

fn sheets_leaves() -> [leaf::LeafSolid; 2] {
    let (skin, cavity) = sheets_operands();
    [
        leaf::build_leaf(&Recipe::Solid(skin), &placement()).expect("skin leaf"),
        leaf::build_leaf(&Recipe::Solid(cavity), &placement()).expect("cavity leaf"),
    ]
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct LeafRow {
    leaf: usize,
    faces: usize,
    vertices: usize,
    witness: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct FaceRow {
    leaf: usize,
    face: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct ResidueCounts {
    near_tangency: usize,
    boundary: usize,
    budget: usize,
    undecomposed: usize,
}

impl ResidueCounts {
    fn from_census(census: &PairCensus) -> Self {
        Self {
            near_tangency: census.residue_count(ResidueCause::NearTangency),
            boundary: census.residue_count(ResidueCause::Boundary),
            budget: census.residue_count(ResidueCause::Budget),
            undecomposed: census.residue_count(ResidueCause::Undecomposed),
        }
    }

    fn from_report(report: &Tt5CensusReport) -> Self {
        Self {
            near_tangency: report.residue_count(ResidueCause::NearTangency),
            boundary: report.residue_count(ResidueCause::Boundary),
            budget: report.residue_count(ResidueCause::Budget),
            undecomposed: report.residue_count(ResidueCause::Undecomposed),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct CountersRow {
    cells_evaluated: usize,
    cells_subdivided: usize,
    exclude_cells_generated: usize,
    exclude_accepts: usize,
    exclude_rejects: usize,
    bernstein_exclusions: usize,
    krawczyk_exclusions: usize,
    budget_exhausted: usize,
}

impl CountersRow {
    fn from_counters(counters: ExclusionCounters) -> Self {
        Self {
            cells_evaluated: counters.cells_evaluated(),
            cells_subdivided: counters.cells_subdivided(),
            exclude_cells_generated: counters.exclude_cells_generated(),
            exclude_accepts: counters.exclude_accepts(),
            exclude_rejects: counters.exclude_rejects(),
            bernstein_exclusions: counters.bernstein_exclusions(),
            krawczyk_exclusions: counters.krawczyk_exclusions(),
            budget_exhausted: counters.budget_exhausted(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct AggregateRow {
    pairs: usize,
    certificates: usize,
    skipped: usize,
    counters: CountersRow,
    typed_u_share: f64,
    rho_f: f64,
    residues: ResidueCounts,
    summary_line: String,
}

impl AggregateRow {
    fn from_report(report: &Tt5CensusReport) -> Self {
        Self {
            pairs: report.pairs(),
            certificates: report.completeness_certificates_emitted(),
            skipped: report.skipped(),
            counters: CountersRow::from_counters(report.counters()),
            typed_u_share: report.typed_u_share_of_leaves(),
            rho_f: report.rho_f(),
            residues: ResidueCounts::from_report(report),
            summary_line: report.summary_line(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct PairRow {
    order: usize,
    left: FaceRow,
    right: FaceRow,
    chain_len: usize,
    graph_cells: usize,
    status: String,
    refusal: Option<String>,
    typed_u_leaves: Option<usize>,
    typed_u_share: Option<f64>,
    rho_f: Option<f64>,
    complete: Option<bool>,
    residues: Option<ResidueCounts>,
    graph_leaves: Option<usize>,
    exclude_leaves: Option<usize>,
    counters: Option<CountersRow>,
    summary_line: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct TraceRow {
    crossed_faces: usize,
    n_seg_certified: usize,
    n_seg_unresolved: usize,
    n_pairs_certified: usize,
    n_pairs_unresolved: usize,
    simple_arc_candidates: usize,
    simple_arc_candidate_fraction: f64,
    segment_count_histogram: BTreeMap<usize, usize>,
    certified_segment_count_histogram: BTreeMap<usize, usize>,
    pair_count_histogram: BTreeMap<usize, usize>,
    certified_pair_count_histogram: BTreeMap<usize, usize>,
    endpoint_class_histogram: BTreeMap<String, usize>,
    endpoint_reason_histogram: BTreeMap<String, usize>,
    boundary_incidence_histogram: BTreeMap<String, usize>,
    pairing_agreement_histogram: BTreeMap<String, usize>,
}

impl TraceRow {
    fn from_census(census: &TraceCensus) -> Self {
        Self {
            crossed_faces: census.crossed_face_count(),
            n_seg_certified: census.n_seg_certified_total(),
            n_seg_unresolved: census.n_seg_unresolved_total(),
            n_pairs_certified: census.n_pairs_certified_total(),
            n_pairs_unresolved: census.n_pairs_unresolved_total(),
            simple_arc_candidates: census.simple_arc_candidates(),
            simple_arc_candidate_fraction: census.simple_arc_candidate_fraction(),
            segment_count_histogram: census.segment_count_histogram().clone(),
            certified_segment_count_histogram: census.certified_segment_count_histogram().clone(),
            pair_count_histogram: census.pair_count_histogram().clone(),
            certified_pair_count_histogram: census.certified_pair_count_histogram().clone(),
            endpoint_class_histogram: census
                .endpoint_class_histogram()
                .iter()
                .map(|(class, count)| (format!("{class:?}"), *count))
                .collect(),
            endpoint_reason_histogram: census
                .endpoint_reason_histogram()
                .iter()
                .map(|(reason, count)| ((*reason).to_string(), *count))
                .collect(),
            boundary_incidence_histogram: census
                .boundary_incidence_histogram()
                .iter()
                .map(|(class, count)| (format!("{class:?}"), *count))
                .collect(),
            pairing_agreement_histogram: census
                .pairing_agreement_histogram()
                .iter()
                .map(|(agreement, count)| (format!("{agreement:?}"), *count))
                .collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct NonCertifiedRow {
    left: FaceRow,
    right: FaceRow,
    outcome: &'static str,
    stage: String,
    detail: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct R2Row {
    candidate_pairs: usize,
    certified_pairs: usize,
    unresolved_pairs: usize,
    refused_pairs: usize,
    failure_by_stage: BTreeMap<String, usize>,
    failure_by_detail: BTreeMap<String, usize>,
    verbatim_samples: Vec<NonCertifiedRow>,
}

impl R2Row {
    fn from_contacts(contacts: &Contacts) -> Self {
        let mut certified_pairs = 0usize;
        let mut unresolved_pairs = 0usize;
        let mut refused_pairs = 0usize;
        let mut failure_by_stage = BTreeMap::new();
        let mut failure_by_detail = BTreeMap::new();
        let mut sample_counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut verbatim_samples = Vec::new();
        for pair in contacts.pairs() {
            let (outcome, failure) = match pair.outcome() {
                PairOutcome::Certified(_) => {
                    certified_pairs += 1;
                    ("certified", None)
                }
                PairOutcome::Unresolved(failure) => {
                    unresolved_pairs += 1;
                    ("unresolved", Some(failure))
                }
                PairOutcome::Refused(failure) => {
                    refused_pairs += 1;
                    ("refused", Some(failure))
                }
            };
            if let Some(failure) = failure {
                *failure_by_stage
                    .entry(failure.stage().to_string())
                    .or_insert(0) += 1;
                let detail = failure.detail().to_string();
                *failure_by_detail.entry(detail.clone()).or_insert(0) += 1;
                let count = sample_counts.entry(detail.clone()).or_insert(0);
                if *count < 4 {
                    *count += 1;
                    verbatim_samples.push(NonCertifiedRow {
                        left: FaceRow {
                            leaf: pair.left().leaf(),
                            face: pair.left().face(),
                        },
                        right: FaceRow {
                            leaf: pair.right().leaf(),
                            face: pair.right().face(),
                        },
                        outcome,
                        stage: failure.stage().to_string(),
                        detail,
                    });
                }
            }
        }
        Self {
            candidate_pairs: contacts.pairs().len(),
            certified_pairs,
            unresolved_pairs,
            refused_pairs,
            failure_by_stage,
            failure_by_detail,
            verbatim_samples,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct Measurement {
    packet: &'static str,
    fixture: &'static str,
    budget_subdivisions: u32,
    budget_depth: u32,
    leaves: Vec<LeafRow>,
    r2: R2Row,
    trace: TraceRow,
    tt5: AggregateRow,
    per_pair: Vec<PairRow>,
}

fn measure_pairs(leaves: &[LeafSolid], contacts: &Contacts) -> (Tt5CensusReport, Vec<PairRow>) {
    let mut candidates: Vec<&FacePairContact> = contacts
        .pairs()
        .iter()
        .filter(|pair| pair.outcome().chain().is_some())
        .collect();
    candidates.sort_by(|left, right| {
        let left_len = left
            .outcome()
            .chain()
            .map(CertifiedTraceChain::len)
            .unwrap_or(usize::MAX);
        let right_len = right
            .outcome()
            .chain()
            .map(CertifiedTraceChain::len)
            .unwrap_or(usize::MAX);
        left_len
            .cmp(&right_len)
            .then_with(|| left.left().leaf().cmp(&right.left().leaf()))
            .then_with(|| left.left().face().cmp(&right.left().face()))
            .then_with(|| left.right().leaf().cmp(&right.right().leaf()))
            .then_with(|| left.right().face().cmp(&right.right().face()))
    });

    let mut report = Tt5CensusReport::default();
    let mut rows = Vec::new();
    for (order, pair) in candidates.into_iter().enumerate() {
        let Some(chain) = pair.outcome().chain() else {
            continue;
        };
        let graph_cells = chain.graph_cell_count();
        let mut row = PairRow {
            order,
            left: FaceRow {
                leaf: pair.left().leaf(),
                face: pair.left().face(),
            },
            right: FaceRow {
                leaf: pair.right().leaf(),
                face: pair.right().face(),
            },
            chain_len: chain.len(),
            graph_cells,
            status: String::new(),
            refusal: None,
            typed_u_leaves: None,
            typed_u_share: None,
            rho_f: None,
            complete: None,
            residues: None,
            graph_leaves: None,
            exclude_leaves: None,
            counters: None,
            summary_line: None,
        };
        if graph_cells > MAX_GRAPH_CELLS {
            report.skip();
            row.status = "skipped_dense_graph".to_string();
            rows.push(row);
            continue;
        }
        let incidence = FaceIncidencePair::new(pair.left(), pair.right());
        let system = match boolean::nary::carrier_bspline::PairExclusionSystem::from_leaves(
            leaves, incidence,
        ) {
            Ok(system) => system,
            Err(_) => {
                report.skip();
                row.status = "skipped_no_oracle".to_string();
                rows.push(row);
                continue;
            }
        };
        let mut budget = Budget::new(BUDGET_SUBDIVISIONS, 0, BUDGET_DEPTH);
        match census_pair([[0.0, 1.0]; 4], chain, &system, &mut budget) {
            Ok(census) => {
                let summary = census.summary_line();
                eprintln!("{summary}");
                report.record(&census);
                row.status = "measured".to_string();
                row.typed_u_leaves = Some(census.outcome().typed_u_leaves());
                row.typed_u_share = Some(census.typed_u_share_of_leaves());
                row.rho_f = Some(census.rho_f());
                row.complete = Some(census.is_complete());
                row.residues = Some(ResidueCounts::from_census(&census));
                row.graph_leaves = Some(census.outcome().graph_leaves());
                row.exclude_leaves = Some(census.outcome().exclude_leaves());
                row.counters = Some(CountersRow::from_counters(census.drive().counters()));
                row.summary_line = Some(summary);
            }
            Err(refusal) => {
                eprintln!("TT-5 pair refused: {}", refusal.code());
                report.skip();
                row.status = "skipped_refused".to_string();
                row.refusal = Some(refusal.code().to_string());
            }
        }
        rows.push(row);
    }
    eprintln!("{}", report.summary_line());
    (report, rows)
}

fn measure(leaves: &[LeafSolid], contacts: &Contacts) -> Measurement {
    let trace = census(leaves, contacts);
    let (report, per_pair) = measure_pairs(leaves, contacts);
    Measurement {
        packet: "RZ-77",
        fixture: "corpus/ttc/trees/f1/fixtures/engine_cover_sheets.json",
        budget_subdivisions: BUDGET_SUBDIVISIONS,
        budget_depth: BUDGET_DEPTH,
        leaves: leaves
            .iter()
            .enumerate()
            .map(|(leaf, solid)| LeafRow {
                leaf,
                faces: solid.boundary().faces().len(),
                vertices: solid.boundary().vertices().len(),
                witness: solid.witness(),
            })
            .collect(),
        r2: R2Row::from_contacts(contacts),
        trace: TraceRow::from_census(&trace),
        tt5: AggregateRow::from_report(&report),
        per_pair,
    }
}

#[test]
#[ignore = "milestone: engine-cover census is a parked row, not a per-packet gate"]
fn the_engine_cover_sheets_census_reads_the_landed_pair_set() {
    let started = std::time::Instant::now();
    unsafe {
        std::env::set_var("LOOK_TT5_CENSUS", "sweep");
        std::env::set_var("LOOK_TT5_BUDGET", BUDGET_SUBDIVISIONS.to_string());
    }

    let leaves = sheets_leaves();
    eprintln!(
        "RZ-77 loads the sheets boolean subtree: leaves faces=[{},{}]",
        leaves[0].boundary().faces().len(),
        leaves[1].boundary().faces().len()
    );

    let contact_started = std::time::Instant::now();
    let contacts = nary_contact(&leaves).expect("the sheets pair reaches R2 in-process");
    let contact_seconds = contact_started.elapsed().as_secs_f64();
    eprintln!("RZ-77 R2 returned at {contact_seconds:.3}s");

    let first_started = std::time::Instant::now();
    let first = measure(&leaves, &contacts);
    let first_seconds = first_started.elapsed().as_secs_f64();
    let first_json = serde_json::to_string(&first).expect("the census measurement serializes");

    let second = measure(&leaves, &contacts);
    let second_json = serde_json::to_string(&second).expect("the census measurement serializes");
    assert_eq!(
        first_json, second_json,
        "RZ-77 G11: the census measurement must be bitwise identical across two runs"
    );

    let landed = tt5_census(&leaves, &contacts, true);
    assert_eq!(
        AggregateRow::from_report(&landed),
        first.tt5,
        "RZ-77: the per-pair pass reproduces the landed tt5_census verdict"
    );

    let total_seconds = started.elapsed().as_secs_f64();
    let unscaled_stop_seconds = COST_STOP_FACTOR * MONO_SWEEP_SECONDS;
    let certified_scaled_stop_seconds =
        unscaled_stop_seconds * (first.r2.certified_pairs as f64 / MONO_SWEEP_PAIRS as f64);
    let candidate_scaled_stop_seconds =
        unscaled_stop_seconds * (first.r2.candidate_pairs as f64 / MONO_SWEEP_PAIRS as f64);
    let cost_status = if first.r2.certified_pairs == 0 {
        if total_seconds > unscaled_stop_seconds {
            "stop_exceeded_unscaled_bound"
        } else {
            "inside_unscaled_bound_no_certified_pairs"
        }
    } else if first_seconds > certified_scaled_stop_seconds {
        "stop_exceeded_certified_scaled_bound"
    } else {
        "inside_certified_scaled_bound"
    };
    let finding = if first.r2.certified_pairs == 0 {
        format!(
            "nary_contact returned Ok with 0 certified pairs ({} unresolved, {} refused, {} candidates); \
             the TT-5 sweep has no certified pair to read",
            first.r2.unresolved_pairs, first.r2.refused_pairs, first.r2.candidate_pairs
        )
    } else {
        format!(
            "nary_contact certified {} of {} candidate pairs; the TT-5 sweep evaluated {} pairs and skipped {}",
            first.r2.certified_pairs, first.r2.candidate_pairs, first.tt5.pairs, first.tt5.skipped
        )
    };

    let output = serde_json::json!({
        "schema": "rz-census.v1",
        "packet": "RZ-77",
        "fixture": first.fixture,
        "budget_subdivisions": first.budget_subdivisions,
        "budget_depth": first.budget_depth,
        "finding": finding,
        "measurement": first,
        "per_pair_population": {
            "certified_pairs": first.r2.certified_pairs,
            "unresolved_pairs": first.r2.unresolved_pairs,
            "refused_pairs": first.r2.refused_pairs,
            "census_measured_pairs": first.tt5.pairs,
            "dense_graph_skips": first.tt5.skipped,
        },
        "determinism": {
            "passes": 2,
            "bitwise_identical": true,
            "serialized_bytes": first_json.len(),
        },
        "cost_model": {
            "mono_sweep_seconds": MONO_SWEEP_SECONDS,
            "mono_sweep_pairs": MONO_SWEEP_PAIRS,
            "stop_factor": COST_STOP_FACTOR,
            "unscaled_stop_seconds": unscaled_stop_seconds,
            "pair_count_basis": "R2 certified pairs; a zero-population row reports against the unscaled bound",
            "certified_pairs": first.r2.certified_pairs,
            "candidate_pairs": first.r2.candidate_pairs,
            "certified_scaled_stop_seconds": certified_scaled_stop_seconds,
            "candidate_scaled_stop_seconds": candidate_scaled_stop_seconds,
            "first_measurement_seconds": first_seconds,
            "contact_seconds": contact_seconds,
            "total_seconds": total_seconds,
            "status": cost_status,
        },
    });
    let output_json = serde_json::to_string_pretty(&output).expect("the census output serializes");

    let result_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("loop")
        .join("results")
        .join("RZ-77-EC-CENSUS.json");
    if let Some(parent) = result_path.parent() {
        std::fs::create_dir_all(parent).expect("the results directory exists");
    }
    std::fs::write(&result_path, &output_json).expect("the census result writes");

    eprintln!(
        "RZ-77 wrote {} ({} bytes); cross_faces={} certified_pairs={} tt5_pairs={} \
         tt5_skipped={} rho_f={:.9} first_seconds={:.3} total_seconds={:.3} cost={}",
        result_path.display(),
        output_json.len(),
        first.trace.crossed_faces,
        first.r2.certified_pairs,
        first.tt5.pairs,
        first.tt5.skipped,
        first.tt5.rho_f,
        first_seconds,
        total_seconds,
        cost_status
    );
    eprintln!("RZ-77 landed tt5: {}", first.tt5.summary_line);

    assert_eq!(
        first.r2.certified_pairs, first.trace.n_pairs_certified,
        "RZ-77: the trace census and the R2 pair table agree on the certified pair count"
    );
    assert_eq!(
        first.tt5.pairs,
        first
            .per_pair
            .iter()
            .filter(|row| row.status == "measured")
            .count(),
        "RZ-77: the TT-5 aggregate counts every measured per-pair row"
    );
}
