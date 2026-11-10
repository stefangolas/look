#!/usr/bin/env python3
"""CAP-1 Stage 0b: join the R3 local-crossing cells against the chorded rim
edges and bin each crossing.

Inputs (all relative to the worktree root):
  loop/geomap/cap1/chorded_row_edges.csv   row,leaf,end,a,b,sag
  loop/geomap/pathfix1/local_crossings__<row>.csv

One row per crossing, with the bin:
  ON_CHORDED_RIM  the crossing's nearest authored edge is a cap-rim edge that
                  the cap triangle passed as a straight chord even though its
                  authored curve's sag is above tau_in
  AT_HUB_ONLY     not on a chorded rim edge, but the edge has a high-valence
                  (fan-hub) endpoint
  ELSEWHERE       neither
"""
import csv
from collections import Counter, defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
CAPDIR = ROOT / "loop" / "geomap" / "cap1"
PATHDIR = ROOT / "loop" / "geomap" / "pathfix1"
TAU_IN = 0.1
HUB_VALENCE = 8

ROWS = [
    "f1/grown/headrest_shoulder_skin",
    "f1/ladder/02_rim_bead",
    "f1/ladder/07_wb_upper_aft",
]


def edge_key(a, b):
    return (a, b) if a <= b else (b, a)


def load_chorded():
    strict = defaultdict(dict)
    anyc = defaultdict(dict)
    with (CAPDIR / "chorded_row_edges.csv").open(newline="") as handle:
        for rec in csv.DictReader(handle):
            key = (rec["row"], int(rec["leaf"]))
            edge = edge_key(int(rec["a"]), int(rec["b"]))
            sag = float(rec["sag"])
            anyc[key][edge] = max(anyc[key].get(edge, 0.0), sag)
            if sag > TAU_IN:
                strict[key][edge] = max(strict[key].get(edge, 0.0), sag)
    return strict, anyc


def load_crossings(row):
    path = PATHDIR / ("local_crossings__" + row.replace("/", "__") + ".csv")
    with path.open(newline="") as handle:
        return list(csv.DictReader(handle))


def classify(rec, chorded, any_set):
    leaf = int(rec["leaf"])
    lo, hi = (int(x) for x in rec["nearest_authored_edge"].split(":"))
    edge = edge_key(lo, hi)
    row = rec.get("_row", "")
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
    strict, anyc = load_chorded()
    out = [["row", "leaf", "edge", "valence_lo", "valence_hi", "chorded_sag", "bin"]]
    summary = {}
    for row in ROWS:
        crossings = load_crossings(row)
        for rec in crossings:
            rec["_row"] = row
        bins = Counter()
        for rec in crossings:
            lo, hi = (int(x) for x in rec["nearest_authored_edge"].split(":"))
            bin_name, sag = classify(rec, strict, anyc)
            bins[bin_name] += 1
            out.append([
                row,
                rec["leaf"],
                f"{lo}:{hi}",
                rec.get("valence_lo", ""),
                rec.get("valence_hi", ""),
                "" if sag is None else f"{sag:.17e}",
                bin_name,
            ])
        summary[row] = (len(crossings), bins)
        print(f"{row}: crossings={len(crossings)} bins={dict(bins)}")

    with (CAPDIR / "unpaired_bins.csv").open("w", newline="") as handle:
        writer = csv.writer(handle)
        writer.writerows(out)
    print("wrote", CAPDIR / "unpaired_bins.csv")

    print("\nmajority (strict ON_CHORDED_RIM):")
    for row, (total, bins) in summary.items():
        strict_count = bins["ON_CHORDED_RIM"]
        print(f"  {row}: {strict_count}/{total} ON_CHORDED_RIM"
              f" ({100.0 * strict_count / total if total else 0.0:.1f}%)")
    print("\nany-chorded (including sag <= tau_in):")
    for row, (total, bins) in summary.items():
        count = bins["ON_CHORDED_RIM"] + bins["ON_CHORDED_RIM_SMALL_SAG"]
        print(f"  {row}: {count}/{total} on a chorded rim edge"
              f" ({100.0 * count / total if total else 0.0:.1f}%)")


if __name__ == "__main__":
    main()
