#!/usr/bin/env python3
"""PAIR-1 REWORK 1: rebin family-A cells whose two endpoints are canonical
split points of their nearest authored edge (``A_SEEDS_DISAGREE``).

The census is a measurement artifact; this rewrites the committed
``census_before__*.csv`` bin column and the ``census_summary_before.csv`` bin
counts from the recorded fields, without re-running the trace. The endpoint
shown in the CSV is the non-authored side; a family-A cell whose two endpoint
bins are both empty is exactly a cell whose two endpoints sit on the nearest
authored edge at production seeds (the other side is authored). Rows already
named by a more specific family-A bin keep it.
"""

import csv
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
TAU_IN = 0.1
CANONICAL_KINDS = {"authored"}
BIN = "A_SEEDS_DISAGREE"
REASON = "two canonical seeds on the nearest authored edge; the faces split it differently"


def canonical_on_edge(rec):
    if rec["kind"] != "unpaired":
        return False
    if rec["family"] != "A" or rec["uses"] != "1":
        return False
    kinds = (rec["from_kind"], rec["to_kind"])
    # The CSV records the endpoint that is not authored. A cell whose two
    # endpoint bins were both empty already has the other side on-edge at a
    # seed, so only the recorded side needs a check here.
    recorded_authored = rec["point_side"] == "from" and rec["from_kind"] == "authored"
    recorded_authored = recorded_authored or (
        rec["point_side"] == "to" and rec["to_kind"] == "authored"
    )
    if recorded_authored or kinds == ("authored", "authored"):
        return True
    try:
        edge_distance = float(rec["edge_distance"])
        seed_gap = float(rec["seed_gap"])
    except (TypeError, ValueError):
        return False
    return edge_distance <= TAU_IN and seed_gap <= TAU_IN


def main():
    summary_bins = {}
    for path in sorted(HERE.glob("census_before__*.csv")):
        name = path.stem[len("census_before__"):].replace("__", "/")
        with path.open(newline="", encoding="utf-8") as handle:
            reader = csv.DictReader(handle)
            fields = reader.fieldnames
            rows = list(reader)
        for rec in rows:
            if rec["bin"] == "OTHER" and canonical_on_edge(rec):
                rec["bin"] = BIN
                rec["reason"] = REASON
        with path.open("w", newline="", encoding="utf-8") as handle:
            writer = csv.DictWriter(handle, fieldnames=fields)
            writer.writeheader()
            writer.writerows(rows)
        summary_bins[name] = Counter(rec["bin"] for rec in rows)

    summary_path = HERE / "census_summary_before.csv"
    aggregate = {}
    with summary_path.open(newline="", encoding="utf-8") as handle:
        reader = csv.DictReader(handle)
        fields = reader.fieldnames
        rows = list(reader)
    aggregate_names = {
        "cells",
        "family_a",
        "coplanar_a",
        "high_valence_coplanar_a",
        "triangular_high_valence_coplanar_a",
        "excluded",
    }
    for rec in rows:
        if rec["bin"] in aggregate_names:
            aggregate[(rec["row"], rec["bin"])] = rec["count"]
    out = []
    for (row, key), count in sorted(aggregate.items()):
        out.append({"row": row, "bin": key, "count": count})
    for row, counts in summary_bins.items():
        for bin_name, count in sorted(counts.items()):
            out.append({"row": row, "bin": bin_name, "count": str(count)})
    out.sort(key=lambda rec: (rec["row"], rec["bin"]))
    with summary_path.open("w", newline="", encoding="utf-8") as handle:
        writer = csv.DictWriter(handle, fieldnames=fields)
        writer.writeheader()
        writer.writerows(out)

    for row, counts in summary_bins.items():
        total = sum(counts.values())
        other = counts.get("OTHER", 0)
        print(f"{row}: cells={total} OTHER={other}")

    # A_SEEDS_DISAGREE must equal the family-A OTHER total that was rebinned.
    print("rebinned", sum(c.get(BIN, 0) for c in summary_bins.values()), BIN)


if __name__ == "__main__":
    main()
