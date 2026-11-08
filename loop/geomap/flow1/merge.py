#!/usr/bin/env python3
"""Merge FLOW-1 per-row artifacts into the five packet deliverables.

The full population does not fit one 100-minute cargo queue slot on this host,
so each row is measured in its own process under `loop/geomap/flow1/rows/`.
This script concatenates the per-row CSVs, recomputes the summary from the
combined rows, and writes the CENSUS-1 diff and REPORT.md. It is deterministic:
the sort keys are the population order and (row, leaf, face).
"""
import csv
import json
import shutil
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
ROWS = HERE / "rows"

ORDER = [
    "f1/grown/blister_skin",
    "f1/grown/rim_bead_skin",
    "f1/grown/headrest_shoulder_skin",
    "f1/ladder/01_blister",
    "f1/ladder/02_rim_bead",
    "f1/ladder/07_wb_upper_aft",
    "f1/ladder/09_wb_lower_fwd",
    "f1/ladder/15_hoop",
    "f1/engine_cover_core",
    "f1/engine_cover_sheets",
    "f1/track_rod_left",
    "f1/mono_downstream/wb_upper_aft",
    "f1/loft_cut_pair",
]

CSVS = ["cells.csv", "unpaired.csv", "cycles.csv"]

FACES_AGG = "faces_by_face.csv"
FACES_PROOFS = (
    "certified",
    "unresolved",
    "refused",
    "enclosure_disjoint",
    "absent_unproven",
)


def faces_aggregate(dirs):
    """Stream every row's raw faces.csv into a per-face aggregate.

    The raw section-A tables are 1.6M pair rows / ~560 MB across the 13 rows
    (the hoop alone is 558k rows), which is not a git artifact. The decision-
    relevant datum - the per-face pair counts and the derived verdict - is in
    cells.csv already; the aggregate here restates it keyed by
    (row, cell_leaf, cell_face), and summary.json records each raw table's
    sha256 and row count so the full evidence stays checkable on disk.
    """
    import hashlib

    agg = {}
    raw = []
    extra = set()
    for name, path in dirs:
        source = path / "faces.csv"
        if not source.exists():
            continue
        digest = hashlib.sha256()
        count = 0
        with source.open("rb") as handle:
            for chunk in iter(lambda: handle.read(1 << 20), b""):
                digest.update(chunk)
        with source.open(newline="", encoding="utf-8") as handle:
            for record in csv.DictReader(handle):
                count += 1
                key = (record["row"], record["cell_leaf"], record["cell_face"])
                slot = agg.setdefault(key, {proof: 0 for proof in FACES_PROOFS})
                slot["pairs"] = slot.get("pairs", 0) + 1
                proof = record.get("proof", "")
                if proof not in slot:
                    extra.add(proof)
                    slot[proof] = 0
                slot[proof] += 1
        raw.append(
            {
                "row": name,
                "path": str(source.relative_to(ROOT)).replace("\\", "/"),
                "pairs": count,
                "sha256": digest.hexdigest(),
            }
        )
    header = ["row", "cell_leaf", "cell_face", "pairs", *FACES_PROOFS, *sorted(extra)]
    rows = []
    for key in sorted(agg, key=lambda k: (k[0], int(k[1]), int(k[2]))):
        slot = agg[key]
        entry = {"row": key[0], "cell_leaf": key[1], "cell_face": key[2]}
        for field in header[3:]:
            entry[field] = slot.get(field, 0)
        rows.append(entry)
    return header, rows, raw



def slug(name):
    return name.replace("/", "__")


def read_csv(path):
    if not path.exists():
        return [], []
    with path.open(newline="", encoding="utf-8") as handle:
        reader = csv.DictReader(handle)
        return reader.fieldnames or [], list(reader)


def write_csv(path, header, rows):
    with path.open("w", newline="", encoding="utf-8") as handle:
        writer = csv.DictWriter(handle, fieldnames=header)
        writer.writeheader()
        for row in rows:
            writer.writerow(row)


def merged_rows():
    dirs = []
    for name in ORDER:
        path = ROWS / slug(name)
        if (path / "summary.json").exists():
            dirs.append((name, path))
    return dirs


def combined_table(field):
    header = None
    rows = []
    for _, path in merged_rows():
        head, table = read_csv(path / field)
        if header is None:
            header = head
        rows.extend(table)
    return header, rows


def census_diff(cells_rows):
    path = ROOT / "loop" / "geomap" / "census1" / "cells.csv"
    _, census = read_csv(path)
    census_by_key = {
        (r["row"], r["leaf"], r["face"]): r["proposed_disposition"] for r in census
    }
    flow_by_key = {}
    for row in cells_rows:
        if row["kind"] == "unpaired_cell":
            continue
        flow_by_key[(row["row"], row["leaf"], row["face"])] = (
            row["verified_disposition"],
            row["face_verdict"],
        )

    def mapped(label):
        return {
            "cover_whole": "cover_proven",
            "need_arc": "contact_requires_arc",
            "contact_search": "search_budget",
            "identity": "identity",
        }.get(label, "unknown")

    keys = sorted(set(census_by_key) | set(flow_by_key))
    disagreements = []
    agreements = 0
    per_row = {}
    for key in keys:
        census_label = census_by_key.get(key)
        flow = flow_by_key.get(key)
        flow_label = flow[0] if flow else None
        equivalent = (
            census_label is not None
            and flow_label is not None
            and (
                mapped(census_label) == mapped(flow_label)
                or (
                    census_label == "identity"
                    and (
                        flow_label.startswith("identity")
                        or flow_label.startswith("unknown")
                    )
                )
            )
        )
        if equivalent:
            agreements += 1
            continue
        row = key[0]
        per_row[row] = per_row.get(row, 0) + 1
        disagreements.append(
            {
                "row": row,
                "leaf": key[1],
                "face": key[2],
                "census1": census_label,
                "flow1": flow_label,
                "flow1_face_verdict": flow[1] if flow else None,
            }
        )
    return {
        "available": path.exists(),
        "path": str(path.relative_to(ROOT)),
        "census_rows": len(census),
        "agreements": agreements,
        "disagreements": disagreements,
        "disagreements_per_row": per_row,
    }


def main():
    dirs = merged_rows()
    present = {name for name, _ in dirs}
    missing = [name for name in ORDER if name not in present]

    # Concatenate each CSV in population order, then sort by the stable key.
    for field in CSVS:
        header, rows = combined_table(field)
        if header is None:
            continue
        if field == "cells.csv":
            rows.sort(
                key=lambda r: (
                    r["row"],
                    r["kind"],
                    int(r["leaf"]),
                    int(r["face"]),
                )
            )
        elif field == "unpaired.csv":
            rows.sort(
                key=lambda r: (
                    r["row"],
                    int(r["leaf"]),
                    int(r["from_id"]),
                    int(r["to_id"]),
                )
            )
        else:
            rows.sort(
                key=lambda r: (
                    r["row"],
                    int(r["fragment_a"]),
                    int(r["fragment_b"]),
                )
            )
        write_csv(HERE / field, header, rows)

    provenance = None
    for _, path in dirs:
        source = path / "provenance.csv"
        if source.exists():
            provenance = source.read_text(encoding="utf-8")
            break
    if provenance is not None:
        (HERE / "provenance.csv").write_text(provenance, encoding="utf-8")

    faces_header, faces_rows, faces_raw = faces_aggregate(dirs)
    write_csv(HERE / FACES_AGG, faces_header, faces_rows)
    (HERE / "faces_raw.json").write_text(
        json.dumps(faces_raw, indent=2) + "\n", encoding="utf-8"
    )

    _, cells = combined_table("cells.csv")
    face_pairs = sum(entry["pairs"] for entry in faces_rows)
    _, unpaired = combined_table("unpaired.csv")
    _, cycles = combined_table("cycles.csv")

    per_row = {}
    for name, path in dirs:
        summary = json.loads((path / "summary.json").read_text(encoding="utf-8"))
        entry = summary.get("rows", {}).get(name)
        if entry is not None:
            per_row[name] = entry
    for name in missing:
        per_row[name] = {"status": "not_measured_compute_budget_stop"}

    def count(predicate):
        return sum(1 for row in cells if predicate(row))

    def row_count(name):
        return sum(
            1
            for row in cells
            if row["row"] == name
            and row["kind"] == "excluded"
            and row["grade"] == "none"
        )

    dispositions = {}
    for row in cells:
        label = row["verified_disposition"]
        dispositions[label] = dispositions.get(label, 0) + 1
    kinds = {}
    for row in cells:
        kinds[row["kind"]] = kinds.get(row["kind"], 0) + 1

    identity_shared = sum(
        1 for row in unpaired if row["verified_disposition"] == "identity_shared"
    )
    identity_partnerless = sum(
        1 for row in unpaired if row["verified_disposition"] == "identity_partnerless"
    )

    determinism_path = HERE / "determinism.txt"
    determinism = {"status": "not_recorded"}
    if determinism_path.exists():
        text = determinism_path.read_text(encoding="utf-8")
        for line in reversed(text.splitlines()):
            marker = "FLOW-1 determinism "
            if marker in line:
                try:
                    determinism = json.loads(line.split(marker, 1)[1])
                except json.JSONDecodeError:
                    pass
                break

    summary = {
        "schema": "flow1/1",
        "packet": "FLOW-1",
        "rows": per_row,
        "totals": {
            "rows": len(dirs),
            "rows_expected": len(ORDER),
            "rows_missing": missing,
            "excluded_cells": kinds.get("excluded", 0),
            "singular_cells": kinds.get("singular", 0),
            "unpaired_cells": kinds.get("unpaired_cell", 0),
            "cells_rows": len(cells),
                "face_pairs": face_pairs,
            "unpaired": len(unpaired),
            "identity_shared": identity_shared,
            "identity_partnerless": identity_partnerless,
            "cycles": len(cycles),
            "dispositions": dispositions,
        },
        "reconciliation": {
            "headrest_shoulder_skin_cells": row_count("f1/grown/headrest_shoulder_skin"),
            "mono_downstream_wb_upper_aft_cells": row_count(
                "f1/mono_downstream/wb_upper_aft"
            ),
            "track_rod_left_cells": row_count("f1/track_rod_left"),
            "engine_cover_sheets_cells": row_count("f1/engine_cover_sheets"),
            "engine_cover_core_cells": row_count("f1/engine_cover_core"),
            "identity_shared": identity_shared,
            "unpaired": len(unpaired),
            "cycles": len(cycles),
            "census1_denominators": [3, 18, 1, 2, 117, 2, 112, 1],
        },
        "census1_diff": census_diff(cells),
        "determinism": determinism,
        "notes": {
            "trace": "the independent per-face trace is run once per named face through trace_operands on a leaf slice cut to that face's own leaf plus its pair partners; arc_count is measured, not inherited from the R2 pair outcome",
            "cell_domain": "R2's ExcludedLeaf carries (leaf, face, witness, grade) only; no cell/domain key crosses the cover boundary, so cell-level arc_touches_cell is unknown_no_cell_domain",
            "enclosure": "same rule as R2: LeafBoundary::face_bbox + inclusive AABB overlap (contact.rs:boxes_touch)",
            "identity": "identity_shared requires on_shared_authored_edge and a measured partner-face crossing; on_shared_authored_edge is recomputed from boundary loops, partner_has_crossing from the measured trace",
            "cycle": "cause is graph_internal when both conflicting paths descend from one seed root, else seed_explained; the public seam exposes no seed override (seed_rerun=not_carried)",
            "coarse": "f1/loft_cut_pair is recorded last and coarse: its cells are listed but section A/C are not enumerated",
            "compute": "the full population did not fit one cargo queue slot on this host; rows not present under rows/ are reported as rows_missing and appear in the CENSUS-1 diff as missing",
            "faces_tables": "the raw section-A pair tables are NOT a git artifact: they are 1.6M rows / ~560 MB across the 13 rows (the hoop alone 558k rows). This file carries the per-face aggregate faces_by_face.csv (pair counts by proof, keyed by row/leaf/face) and faces_raw.json (each raw table's path, row count and sha256); cells.csv carries the same pair counts per excluded cell plus the derived face verdict. The raw tables stay in loop/geomap/flow1/rows/<row>/faces.csv on disk.",
            "merge_amendments": "orchestrator amendments to the worker's merge.py after the takeover: ROOT corrected from HERE.parents[1] to HERE.parents[2] (the CENSUS-1 diff read an empty census path and reported every cell as a disagreement); the raw faces.csv concatenation replaced by the faces_by_face.csv aggregate + faces_raw.json hashes (558 MB is not a git artifact).",
        },
    }
    (HERE / "summary.json").write_text(
        json.dumps(summary, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )

    report = ["# FLOW-1: the construction pipeline's refusing-cell data flow\n"]
    report.append(
        "Measurement only. No production code was changed. This report maps, per fact class, what crosses each stage boundary and what is lost, and it states the verified disposition population.\n"
    )
    report.append("## Population\n")
    report.append(
        "| row | stage | leaves | excluded | singular | graded | cells | face pairs | unpaired | cycles | trace |"
    )
    report.append("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|")
    for name in ORDER:
        entry = per_row.get(name, {})
        if entry.get("status"):
            report.append(
                f"| {name} | not_measured_compute_budget_stop | - | - | - | - | - | - | - | - | false |"
            )
            continue
        report.append(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |".format(
                name,
                entry.get("stage"),
                entry.get("leaves"),
                entry.get("excluded"),
                entry.get("singular"),
                entry.get("graded_excluded"),
                entry.get("cells"),
                entry.get("face_pairs"),
                entry.get("unpaired"),
                entry.get("cycles"),
                entry.get("trace_measured"),
            )
        )
    report.append("\n## Verified dispositions\n")
    report.append("| disposition | count |")
    report.append("|---|---:|")
    for label in sorted(dispositions):
        report.append(f"| {label} | {dispositions[label]} |")
    report.append("\nEvery disposition cites a positive proof:\n")
    for line in [
        "- `cover_proven`: every other-leaf `(F,G)` pair is `Refused` or `enclosure_disjoint` (R2's own inclusive AABB rule). Any `Unresolved` or `absent_unproven` disqualifies.",
        "- `contact_requires_arc`: at least one `Certified` pair and a measured empty independent face trace. The arc is missing on the face, so this is an arc-production gap, not a cover gap.",
        "- `search_budget`: no `Certified` pair and at least one `Unresolved` pair as the first failing fact.",
        "- `identity_shared`: the 1-cell is on a shared authored edge and the measured trace of the partner face crosses it.",
        "- `identity_partnerless`: the 1-cell is not on a shared authored edge and the partner face has no measured crossing.",
        "- `unknown:<reason>`: the map is incomplete for that cell; the reason is in `cells.csv`.",
    ]:
        report.append(line + "\n")
    report.append("## Data-flow map\n")
    report.append("| fact | producer | input | output | lost | consumer |")
    report.append("|---|---|---|---|---|---|")
    for line in [
        "| R2 pair outcome | `contact.rs:nary_contact` / `pair_outcome` | `LeafSolid` faces + `face_bbox` | `Contacts::pairs()`: typed `FacePairContact` | none for the pairs; absence is a broadphase fact, not a no-contact proof | `nary.rs:Contacts::pairs`; R3/R4 read the cover |",
        "| R2 cover exclusion | `contact.rs:certify_cell` / `cell_trace_deferred` / `cell_coincident` / `cell_disconnected` | `(leaf, face)` + `TraceFailure` | `ExcludedLeaf {leaf, face, witness, grade}` | **cell/domain key**, typed failure kind, producing pair ids; the witness is prose | `nsplit.rs:ExclusionClass::of_excluded` |",
        "| R3 exclusion parse | `nsplit.rs:ExclusionClass::of_excluded` | `TraceFailure::detail()` prose | `ExclusionClass` (5 variants) | unambiguous typed kind (substring parse), cell domain, pair ids | `nsplit.rs:witness_rows` |",
        "| R3 refusal / fragments | `nsplit.rs:nary_split` / `check_r3_identities` / `incomplete_cover` | cover + leaves | `Result<Fragments, Cause>` | structured per-cell rows (cause rows are prose), cell domain | `realize/mod.rs:realize_csg_uncached` |",
        "| R4 signature / cycle | `nclassify.rs:nary_classify` / `nary_conflict_census` | fragments + leaves | `Signatures` / `ConflictCensus` | seed rule/origin, witness kind, pair/arc provenance of the conflicting 1-cell | `realize/mod.rs` R4; measurement |",
    ]:
        report.append(line + "\n")
    report.append("## What a downstream packet must add\n")
    for line in [
        "- **A typed failure kind and a cell/domain key at the cover boundary.** `ExcludedLeaf` carries only `(leaf, face, prose, grade)`. Both R3 and this measurement parse the prose. Any packet that must decide a cell (not a whole face) needs a typed `TraceFailure` kind and a carried domain box/seed on `ExcludedLeaf`.",
        "- **An arc producer for `contact_requires_arc`.** These cells have certified contact and a measured empty face trace. The missing datum is the trace-segment carrier on the cell, not a cover proof.",
        "- **A shared-edge propagation for `identity_shared`.** The 1-cell identity is on a shared authored edge with a measured partner crossing; the pipeline's R3 incidence check still sees it as unpaired because the partner face is not in the same fragment set.",
        "- **A seed-origin record for R4 cycles.** `ConflictCensus` names the conflicting 1-cell and the two roots, but not the seed rule (arc-side vs enclosure) or the enclosure answer that chose each root.",
    ]:
        report.append(line + "\n")
    report.append("## CENSUS-1 diff\n")
    report.append("```json")
    report.append(json.dumps(summary["census1_diff"], indent=2, sort_keys=True))
    report.append("```\n")
    report.append("## Determinism\n")
    report.append("```json")
    report.append(json.dumps(determinism, indent=2, sort_keys=True))
    report.append("```\n")
    if missing:
        report.append("## Compute-budget stop\n")
        report.append(
            "The following rows were not measured: `{}`. Their CENSUS-1 cells appear in the diff as missing (flow1 null). The per-row measurement exceeds one cargo queue slot on this host; the artifacts preserve every row that completed.\n".format(
                "`, `".join(missing)
            )
        )
    (HERE / "REPORT.md").write_text("\n".join(report) + "\n", encoding="utf-8")

    print(
        json.dumps(
            {
                "rows_present": len(dirs),
                "rows_missing": missing,
                "cells": len(cells),
            "face_pairs": face_pairs,
                "unpaired": len(unpaired),
                "cycles": len(cycles),
            },
            sort_keys=True,
        )
    )


if __name__ == "__main__":
    main()
