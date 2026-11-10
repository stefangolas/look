#!/usr/bin/env python3
"""CAP-1 REWORK 2 measurement: join the R3 local-crossing cells against the
cap-rim edges and bin each crossing.

Same join rule as REWORK 1 (`join_bins.py`), parameterized by the measurement
tag so the item-1 and item-3 runs stay side by side:

  ON_CHORDED_RIM  the crossing's nearest authored edge is a cap-rim edge the
                  cap triangle passed as a straight chord although the authored
                  curve's sag is above tau_in
  AT_HUB_ONLY     not on a chorded rim edge, but the edge has a high-valence
                  (fan-hub) endpoint
  ELSEWHERE       neither

Inputs (relative to the worktree root):
  loop/geomap/cap1/chorded_row_edges_<tag>.csv
  loop/geomap/cap1/local_crossings__<tag>__<row>.csv
  loop/geomap/cap1/rows_<tag>.csv
"""
import argparse
import csv
from collections import Counter, defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
CAPDIR = ROOT / "loop" / "geomap" / "cap1"
PATHDIR = ROOT / "loop" / "geomap" / "pathfix1"
TAU_IN = 0.1
HUB_VALENCE = 8

TARGETS = [
    "f1/grown/headrest_shoulder_skin",
    "f1/ladder/02_rim_bead",
    "f1/ladder/07_wb_upper_aft",
    "f1/track_rod_left",
]


def edge_key(a, b):
    return (a, b) if a <= b else (b, a)


def load_chorded(tag, source):
    strict = defaultdict(dict)
    anyc = defaultdict(dict)
    path = CAPDIR / ("chorded_row_edges.csv" if source == "before" else f"chorded_row_edges_{tag}.csv")
    with path.open(newline="") as handle:
        for rec in csv.DictReader(handle):
            key = (rec["row"], int(rec["leaf"]))
            edge = edge_key(int(rec["a"]), int(rec["b"]))
            sag = float(rec["sag"])
            anyc[key][edge] = max(anyc[key].get(edge, 0.0), sag)
            if sag > TAU_IN:
                strict[key][edge] = max(strict[key].get(edge, 0.0), sag)
    return strict, anyc


def load_crossings(tag, row, source):
    if source == "before":
        path = PATHDIR / ("local_crossings__" + row.replace("/", "__") + ".csv")
    else:
        path = CAPDIR / ("local_crossings__" + tag + "__" + row.replace("/", "__") + ".csv")
    with path.open(newline="") as handle:
        return list(csv.DictReader(handle))


def load_measure_unpaired(tag, source):
    path = (PATHDIR / "rows.csv") if source == "before" else (CAPDIR / f"rows_{tag}.csv")
    out = {}
    if path.exists():
        with path.open(newline="") as handle:
            for rec in csv.DictReader(handle):
                out[rec["row"]] = rec.get("unpaired", rec.get("unpaired_cells", ""))
    return out


def classify(rec, chorded, any_set, row):
    leaf = int(rec["leaf"])
    lo, hi = (int(x) for x in rec["nearest_authored_edge"].split(":"))
    edge = edge_key(lo, hi)
    key = (row, leaf)
    if edge in chorded.get(key, {}):
        return "ON_CHORDED_RIM", chorded[key][edge]
    if edge in any_set.get(key, {}) and any_set[key][edge] > 1.0e-6:
        return "ON_CHORDED_RIM_SMALL_SAG", any_set[key][edge]
    valence_lo = int(rec["valence_lo"]) if rec.get("valence_lo") else 0
    valence_hi = int(rec["valence_hi"]) if rec.get("valence_hi") else 0
    if max(valence_lo, valence_hi) >= HUB_VALENCE:
        return "AT_HUB_ONLY", None
    return "ELSEWHERE", None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--tag", required=True)
    parser.add_argument("--source", choices=["after", "before"], default="after")
    args = parser.parse_args()
    strict, anyc = load_chorded(args.tag, args.source)
    measured = load_measure_unpaired(args.tag, args.source)
    out = [["row", "leaf", "edge", "valence_lo", "valence_hi", "chorded_sag", "bin"]]
    summary_rows = []
    for row in TARGETS:
        crossings = load_crossings(args.tag, row, args.source)
        bins = Counter()
        max_valence = 0
        for rec in crossings:
            lo, hi = (int(x) for x in rec["nearest_authored_edge"].split(":"))
            bin_name, sag = classify(rec, strict, anyc, row)
            bins[bin_name] += 1
            for name in ("valence_lo", "valence_hi"):
                if rec.get(name):
                    max_valence = max(max_valence, int(rec[name]))
            out.append([
                row,
                rec["leaf"],
                f"{lo}:{hi}",
                rec.get("valence_lo", ""),
                rec.get("valence_hi", ""),
                "" if sag is None else f"{sag:.17e}",
                bin_name,
            ])
        total = len(crossings)
        summary_rows.append([
            row,
            measured.get(row, ""),
            total,
            bins["ON_CHORDED_RIM"],
            bins["ON_CHORDED_RIM_SMALL_SAG"],
            bins["AT_HUB_ONLY"],
            bins["ELSEWHERE"],
            max_valence,
        ])
        print(f"{row}: measure_unpaired={measured.get(row, '')} crossings={total} "
              f"bins={dict(bins)} max_valence={max_valence}")

    detail = CAPDIR / f"unpaired_bins_{args.tag}.csv"
    with detail.open("w", newline="") as handle:
        csv.writer(handle).writerows(out)
    summary = CAPDIR / f"summary_{args.tag}.csv"
    with summary.open("w", newline="") as handle:
        writer = csv.writer(handle)
        writer.writerow([
            "row",
            "measure_unpaired",
            "crossings",
            "on_chorded_rim",
            "on_chorded_rim_small_sag",
            "at_hub_only",
            "elsewhere",
            "max_valence",
        ])
        writer.writerows(summary_rows)
    print("wrote", detail)
    print("wrote", summary)


if __name__ == "__main__":
    main()
