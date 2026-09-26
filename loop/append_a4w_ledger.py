import json
from datetime import datetime, timezone

row = {
    "id": "TOPO-ATLAS-A4W",
    "verdict": "ACCEPTED",
    "commit": "64491f6c",
    "merge": "71a7611c",
    "attempts": 1,
    "fault": "NONE",
    "note": (
        "A4 stage-2 production wiring: (1) transverse-first contact refinement through "
        "the armed certified arc direction (Cor 18.1) in integrate_patches_global + "
        "integrate_patch_fold - schedule selects geometry only, inert until armed, every "
        "bracket/verdict/golden unchanged; (2) resolved arc path: stitched_arc_flux + "
        "assemble_contact_flux wire T16 contact_arc_line_integral + T23E "
        "canonical_envelope_sum into production, T18 tube fallback for unresolved arcs "
        "with F.2 BudgetRefusal floors; (3) exact-rational endpoint accumulation rounded "
        "ONCE with merge_partial_envelopes (Theorem E.2) - the LP-W4-BASELINE-REANCHOR "
        "class discharges at this landing (bit-identity across insertion orders and "
        "1/4/N partials is a pinned fixture); (4) a priori SegBound gate (B.2/B.4) with "
        "beta_0/phi_0 carried and the B.3 single-C pi/4 rotation limit as a fixture - "
        "the gate predicts, the caller still runs Krawczyk. Adjudication: diff exactly "
        "the write set (799 insertions/4 files); anchors re-derived 1/3/1/1/2 matching "
        "RESULT; merged-HEAD battery GREEN (fmt, check, lp_topo_atlas_a4w 92/92, "
        "atlas_a4+a3+par1 and integration_cost+adm_wire spines). Recorded: fitness >=5x "
        "NOT_MEASURED per packet (census booked TOPO-ATLAS-A4W-F1-MONOCOQUE quiet-host); "
        "worker's lp_topo_integration_cost 55-min wall anomaly NOT reproduced at "
        "adjudication (~2 min, counts identical) - environmental; cargoq shim hang is "
        "stale-filesystem-era, fresh server clean. Dispatch preflight caught a "
        "malformed anchor (A2 wrong path) pre-worker - the gate working as designed."
    ),
    "ts": datetime.now(timezone.utc).isoformat(),
}

with open("loop/LEDGER.jsonl", "a", encoding="utf-8", newline="\n") as f:
    f.write(json.dumps(row, ensure_ascii=True) + "\n")
print("ledger row appended")
