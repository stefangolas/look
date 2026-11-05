"""CORR-1: attribute M3's bin C on the real monocoque cut.

Measurement only.  Reads the post-EC-1 GM-4 dump, the GM-2B dump, the
worktree geometry tables, and the REF-1 OCC STL; writes
`loop/geomap/f1__monocoque/corr1.json`.

Classes, by priority (PACKET.md):

  C-operand  our operand surface is not OCC's surface there
  C-oracle   the oracle is unreliable / mis-applied there
  C-label    neither; a real classification/selection disagreement

Distances are in model units, and also reported in tau_in units.  Nothing
here certifies anything; every value is a FloatDecided diagnostic.
"""

from __future__ import annotations

import csv
import gzip
import json
import math
import struct
import sys
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[3]
WORK = ROOT / "loop" / "geomap" / "f1__monocoque"
MAIN_CACHE = Path("C:/Users/stefa/look/loop/geomap/cache/f1__monocoque")
DUMP_EC1 = MAIN_CACHE / "ec1_gm4.json.gz"
DUMP_GM2B = MAIN_CACHE / "gm2b_dump.json.gz"
EC1_TABLE = WORK / "ec1.json"
STL_PATH = ROOT / "loop" / "references" / "f1_monocoque_cut_occ.stl"
REF_JSON = ROOT / "loop" / "references" / "f1_monocoque_cut.json"
OUTPUT = WORK / "corr1.json"

# PACKET thresholds: "large" = > tau; "a few tau" for an open seam.
PROXY_OPERAND_TAU = 1.0
SAMPLE_OPERAND_TAU = 10.0
ORACLE_SEAM_TAU = 5.0
# A distance/control difference smaller than this is "the same".
CONTROL_PP = 0.05

BINS = ("A", "B", "C", "D", "E", "F", "OUT")
CLASSES = ("C-operand", "C-oracle", "C-label")


def load_dump(path: Path) -> dict:
    with gzip.open(path, "rt", encoding="utf-8") as handle:
        return json.load(handle)


def load_json(path: Path):
    with open(path, "r", encoding="utf-8") as handle:
        return json.load(handle)


def load_faces_csv(path: Path) -> dict:
    table = {}
    with open(path, newline="", encoding="utf-8") as handle:
        for row in csv.DictReader(handle):
            try:
                proxy = float(row["proxy_deviation"])
            except (KeyError, TypeError, ValueError):
                proxy = None
            table[(int(row["leaf"]), int(row["face"]))] = proxy
    return table


# ---------------------------------------------------------------------------
# Geometry: point/triangle and point/segment distances (numpy, batched).


def point_triangle_distance(points: np.ndarray, triangles: np.ndarray) -> np.ndarray:
    """Minimum Euclidean distance from each point to a set of triangles."""
    if len(points) == 0 or len(triangles) == 0:
        return np.full(len(points), np.inf)
    m = len(points)
    n = len(triangles)
    a = np.broadcast_to(triangles[None, :, 0, :], (m, n, 3))
    b = np.broadcast_to(triangles[None, :, 1, :], (m, n, 3))
    c = np.broadcast_to(triangles[None, :, 2, :], (m, n, 3))
    p = np.broadcast_to(points[:, None, :], (m, n, 3))
    ab = b - a
    ac = c - a
    ap = p - a
    d1 = np.einsum("mnk,mnk->mn", ab, ap)
    d2 = np.einsum("mnk,mnk->mn", ac, ap)
    bp = p - b
    d3 = np.einsum("mnk,mnk->mn", ab, bp)
    d4 = np.einsum("mnk,mnk->mn", ac, bp)
    cp = p - c
    d5 = np.einsum("mnk,mnk->mn", ab, cp)
    d6 = np.einsum("mnk,mnk->mn", ac, cp)
    va = d3 * d6 - d5 * d4
    vb = d5 * d2 - d1 * d6
    vc = d1 * d4 - d3 * d2
    denom = va + vb + vc
    dist = np.empty((m, n))
    ra = (d1 <= 0) & (d2 <= 0)
    rb = (d3 >= 0) & (d4 <= d3)
    rc = (d6 >= 0) & (d5 <= d6)
    rab = (vc <= 0) & (d1 >= 0) & (d3 <= 0)
    rac = (vb <= 0) & (d2 >= 0) & (d6 <= 0)
    rbc = (va <= 0) & ((d4 - d3) >= 0) & ((d5 - d6) >= 0)
    dist[ra] = np.linalg.norm((p - a)[ra], axis=-1)
    dist[rb] = np.linalg.norm((p - b)[rb], axis=-1)
    dist[rc] = np.linalg.norm((p - c)[rc], axis=-1)
    done = ra | rb | rc
    mask = rab & ~done
    if mask.any():
        v = d1[mask] / (d1[mask] - d3[mask])
        proj = a[mask] + v[..., None] * ab[mask]
        dist[mask] = np.linalg.norm(p[mask] - proj, axis=-1)
    done |= rab
    mask = rac & ~done
    if mask.any():
        w = d2[mask] / (d2[mask] - d6[mask])
        proj = a[mask] + w[..., None] * ac[mask]
        dist[mask] = np.linalg.norm(p[mask] - proj, axis=-1)
    done |= rac
    mask = rbc & ~done
    if mask.any():
        w = (d4[mask] - d3[mask]) / ((d4[mask] - d3[mask]) + (d5[mask] - d6[mask]))
        proj = b[mask] + w[..., None] * (c[mask] - b[mask])
        dist[mask] = np.linalg.norm(p[mask] - proj, axis=-1)
    done |= rbc
    mask = ~done
    if mask.any():
        den = denom[mask]
        v = vb[mask] / den
        w = vc[mask] / den
        proj = a[mask] + v[..., None] * ab[mask] + w[..., None] * ac[mask]
        dist[mask] = np.linalg.norm(p[mask] - proj, axis=-1)
    return dist.min(axis=1)


def segment_distance(points: np.ndarray, starts: np.ndarray, ends: np.ndarray) -> np.ndarray:
    """Minimum distance from each point to a set of line segments."""
    if len(points) == 0 or len(starts) == 0:
        return np.full(len(points), np.inf)
    ab = ends - starts
    length2 = np.einsum("nk,nk->n", ab, ab)
    safe = np.where(length2 > 0.0, length2, 1.0)
    ap = points[:, None, :] - starts[None, :, :]
    t = np.einsum("mnk,nk->mn", ap, ab) / safe[None, :]
    t = np.clip(t, 0.0, 1.0)
    closest = starts[None, :, :] + t[..., None] * ab[None, :, :]
    return np.linalg.norm(points[:, None, :] - closest, axis=-1).min(axis=1)


def batched(fn, points: np.ndarray, *args, batch: int = 256):
    out = []
    for start in range(0, len(points), batch):
        out.append(fn(points[start:start + batch], *args))
    if not out:
        return np.empty(0)
    return np.concatenate(out)


def load_stl(path: Path) -> np.ndarray:
    data = path.read_bytes()
    if len(data) < 84:
        return np.empty((0, 3, 3))
    count = struct.unpack("<I", data[80:84])[0]
    raw = np.frombuffer(data, dtype=np.uint8, count=count * 50, offset=84)
    return raw.reshape(count, 50)[:, 12:48].copy().view("<f4").reshape(count, 3, 3).astype(np.float64)


# ---------------------------------------------------------------------------
# Classification (pure; selftestable).


def classify(features: dict) -> tuple[str, str]:
    """Assign one PACKET class and the deciding sub-reason, by precedence."""
    proxy = features.get("proxy_tau")
    if proxy is not None and math.isfinite(proxy) and proxy > PROXY_OPERAND_TAU:
        return "C-operand", "face_proxy_deviation"
    if features.get("borders_over_tau_edge"):
        return "C-operand", "over_tau_shared_edge"
    stl = features.get("stl_tau")
    if features.get("kept") and stl is not None and math.isfinite(stl) and stl > SAMPLE_OPERAND_TAU:
        return "C-operand", "kept_sample_far_from_reference"
    seam = features.get("seam_tau")
    if seam is not None and math.isfinite(seam) and seam <= ORACLE_SEAM_TAU:
        return "C-oracle", "open_seam"
    chordal = features.get("chordal_tau")
    if stl is not None and chordal is not None and math.isfinite(stl) and stl <= chordal:
        return "C-oracle", "stl_chordal_error"
    if not features.get("kept"):
        return "C-oracle", "pip_vs_cut_predicate"
    return "C-label", "clean"


def classify_with_thresholds(item: dict, chordal_tau: float,
                             proxy_threshold: float, sample_threshold: float):
    proxy = item["proxy_tau"]
    if proxy is not None and math.isfinite(proxy) and proxy > proxy_threshold:
        return "C-operand", "face_proxy_deviation"
    if item["borders_over_tau_edge"]:
        return "C-operand", "over_tau_shared_edge"
    if item["kept"] and item["stl_distance_tau"] > sample_threshold:
        return "C-operand", "kept_sample_far_from_reference"
    if item["nearest_seam_tau"] <= ORACLE_SEAM_TAU:
        return "C-oracle", "open_seam"
    if item["stl_distance_tau"] <= chordal_tau:
        return "C-oracle", "stl_chordal_error"
    if not item["kept"]:
        return "C-oracle", "pip_vs_cut_predicate"
    return "C-label", "clean"


def histogram(values, areas, edges_tau):
    """Area and count per [edge_i, edge_{i+1}) bin, plus an overflow bin."""
    labels = [f"[{edges_tau[index]:g},{edges_tau[index + 1]:g})"
              for index in range(len(edges_tau) - 1)]
    labels.append(f"[{edges_tau[-1]:g},inf)")
    counts = [0] * len(labels)
    area = [0.0] * len(labels)
    for value, item_area in zip(values, areas):
        index = len(labels) - 1
        if value is not None and math.isfinite(value):
            for slot in range(len(edges_tau) - 1):
                if edges_tau[slot] <= value < edges_tau[slot + 1]:
                    index = slot
                    break
        counts[index] += 1
        area[index] += item_area
    return {"labels": labels, "count": counts, "area_model": area}


# ---------------------------------------------------------------------------
# Selftest.


def selftest() -> int:
    sys.path.insert(0, str(ROOT / "loop" / "geomap" / "gm4"))
    from m3_label_oracle import bin_fragment

    def fragment(**overrides):
        labels = {
            "pip_axes": [True, True, True],
            "pip_unanimous": True,
            "occ_stl": True,
            "propagated": [True, True],
        }
        labels.update(overrides.pop("labels", {}))
        record = {"id": 0, "leaf": 0, "labels": labels}
        record.update(overrides)
        return record

    checks = [
        ("M3 bin A", bin_fragment(fragment()) == "A"),
        ("M3 bin B", bin_fragment(fragment(labels={"propagated": [True, False]})) == "B"),
        ("M3 bin C", bin_fragment(fragment(labels={"occ_stl": False})) == "C"),
        ("M3 bin D", bin_fragment(fragment(labels={"pip_axes": [True, False, True]})) == "D"),
        ("M3 bin E", bin_fragment(fragment(labels={"occ_stl": None})) == "E"),
        ("M3 bin F", bin_fragment(fragment(labels={"propagated": [True, None]})) == "F"),
        ("M3 bin OUT", bin_fragment(fragment(labels={"pip_unanimous": None})) == "OUT"),
    ]

    base = {"proxy_tau": 0.5, "borders_over_tau_edge": False, "kept": True,
            "stl_tau": 20.0, "seam_tau": 100.0, "chordal_tau": 5.7}
    checks.append(("operand proxy", classify(dict(base, proxy_tau=2.0))[0] == "C-operand"))
    checks.append(("operand edge", classify(dict(base, borders_over_tau_edge=True))[0] == "C-operand"))
    checks.append(("operand kept sample", classify(dict(base, stl_tau=20.0))[0] == "C-operand"))
    checks.append(("discarded far sample is not operand", classify(dict(base, kept=False, stl_tau=1000.0))[0] == "C-oracle"))
    checks.append(("oracle seam", classify(dict(base, stl_tau=5.0, seam_tau=3.0))[0] == "C-oracle"))
    checks.append(("oracle chordal", classify(dict(base, stl_tau=5.0))[0] == "C-oracle"))
    checks.append(("oracle predicate", classify(dict(base, kept=False))[0] == "C-oracle"))
    checks.append(("label clean", classify(dict(base, stl_tau=8.0, seam_tau=100.0, proxy_tau=0.5, kept=True))[0] == "C-label"))

    triangle = np.array([[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]])
    probe = np.array([[0.1, 0.1, 2.0], [0.1, 0.1, 0.0], [2.0, 0.0, 0.0]])
    dist = point_triangle_distance(probe, triangle)
    checks.append(("point/triangle above", abs(dist[0] - 2.0) < 1e-12))
    checks.append(("point/triangle inside", dist[1] < 1e-12))
    checks.append(("point/triangle vertex", abs(dist[2] - 1.0) < 1e-12))

    starts = np.array([[0.0, 0.0, 0.0], [10.0, 0.0, 0.0]])
    ends = np.array([[1.0, 0.0, 0.0], [11.0, 0.0, 0.0]])
    probes = np.array([[0.5, 2.0, 0.0], [20.0, 0.0, 0.0]])
    sdist = segment_distance(probes, starts, ends)
    checks.append(("segment distance", abs(sdist[0] - 2.0) < 1e-12 and abs(sdist[1] - 9.0) < 1e-12))

    failed = [label for label, ok in checks if not ok]
    if failed:
        print("CORR-1 SELFTEST FAIL: " + ", ".join(failed))
        return 1
    print(f"CORR-1 selftest: {len(checks)} controls pass")
    return 0


# ---------------------------------------------------------------------------
# Measurement.


def main() -> None:
    if not DUMP_EC1.exists():
        raise SystemExit(f"missing dump: {DUMP_EC1}")
    dump = load_dump(DUMP_EC1)
    tau = float(dump["tau_in"])
    ec1 = load_json(EC1_TABLE)
    ref = load_json(REF_JSON)
    lo = np.array(ref["facts"]["cut"]["bbox"][0])
    hi = np.array(ref["facts"]["cut"]["bbox"][1])
    diag = float(np.linalg.norm(hi - lo))
    chordal = max(diag * 2.0e-4, 0.01)
    chordal_tau = chordal / tau

    faces_csv = load_faces_csv(WORK / "faces.csv")
    face_proxy = {}
    for face in dump["faces"]:
        key = (face["leaf"], face["face"])
        value = face.get("proxy_deviation")
        if value is None:
            value = faces_csv.get(key)
        face_proxy[key] = value

    vertices = {}
    for vertex in dump["vertices"]:
        vertices[(vertex["leaf"], vertex["v"])] = np.array(vertex["stored"], dtype=float)

    over_edges = []
    over_faces = set()
    for edge in dump["shared_edges"]:
        gap = edge.get("side_gap_surface_to_surface")
        if gap is None or gap <= tau:
            continue
        a = vertices.get((edge["leaf"], edge["v0"]))
        b = vertices.get((edge["leaf"], edge["v1"]))
        over_edges.append((edge["leaf"], edge["v0"], edge["v1"], gap, a, b, edge.get("faces") or []))
        for face in edge.get("faces") or []:
            over_faces.add((edge["leaf"], face))

    edge_starts = np.array([item[4] for item in over_edges
                            if item[4] is not None and item[5] is not None])
    edge_ends = np.array([item[5] for item in over_edges
                          if item[4] is not None and item[5] is not None])

    seam_starts = []
    seam_ends = []
    for arc in dump["arcs"]:
        polyline = arc.get("polyline_model") or []
        for index in range(len(polyline) - 1):
            seam_starts.append(polyline[index])
            seam_ends.append(polyline[index + 1])
    seam_starts.extend(edge_starts.tolist())
    seam_ends.extend(edge_ends.tolist())
    seam_starts = np.array(seam_starts, dtype=float)
    seam_ends = np.array(seam_ends, dtype=float)

    stl = load_stl(STL_PATH)

    sys.path.insert(0, str(ROOT / "loop" / "geomap" / "gm4"))
    from m3_label_oracle import bin_fragment

    fragments = dump["fragments"]
    bins = {name: {"count": 0, "area_model": 0.0} for name in BINS}
    per_leaf_bins = {}
    fragment_bins = {}
    for fragment in fragments:
        name = bin_fragment(fragment)
        fragment_bins[fragment["id"]] = name
        area = fragment.get("area_model") or 0.0
        bins[name]["count"] += 1
        bins[name]["area_model"] += area
        leaf = fragment.get("leaf")
        key = (name, leaf)
        per_leaf_bins.setdefault(key, {"count": 0, "area_model": 0.0})
        per_leaf_bins[key]["count"] += 1
        per_leaf_bins[key]["area_model"] += area

    selected = [fragment for fragment in fragments if fragment_bins[fragment["id"]] in ("A", "C")]
    selected.sort(key=lambda item: item["id"])
    points = np.array([fragment["sample"] for fragment in selected], dtype=float)
    stl_dist = batched(point_triangle_distance, points, stl)
    edge_dist = batched(segment_distance, points, edge_starts, edge_ends)
    seam_dist = batched(segment_distance, points, seam_starts, seam_ends)

    records = []
    for index, fragment in enumerate(selected):
        leaf = fragment["leaf"]
        face = fragment["face"]
        labels = fragment.get("labels") or {}
        pip = labels.get("pip_unanimous")
        propagated = labels.get("propagated")
        other = 1 - leaf if leaf in (0, 1) else None
        prop = None
        if propagated is not None and other is not None and other < len(propagated):
            prop = propagated[other]
        kept = None
        if pip is not None and leaf in (0, 1):
            kept = (pip == (leaf == 1))
        proxy = face_proxy.get((leaf, face))
        record = {
            "fragment": fragment["id"],
            "leaf": leaf,
            "face": face,
            "area_model": fragment.get("area_model") or 0.0,
            "bin": fragment_bins[fragment["id"]],
            "sample": fragment["sample"],
            "pip": pip,
            "pip_axes": labels.get("pip_axes"),
            "occ_stl": labels.get("occ_stl"),
            "propagated_other": prop,
            "kept": kept,
            "proxy_deviation": proxy,
            "proxy_tau": (proxy / tau) if proxy is not None else None,
            "borders_over_tau_edge": (leaf, face) in over_faces,
            "nearest_over_tau_edge": float(edge_dist[index]),
            "nearest_over_tau_edge_tau": float(edge_dist[index] / tau),
            "nearest_seam": float(seam_dist[index]),
            "nearest_seam_tau": float(seam_dist[index] / tau),
            "stl_distance": float(stl_dist[index]),
            "stl_distance_tau": float(stl_dist[index] / tau),
            "stl_chordal": chordal,
            "stl_chordal_tau": chordal_tau,
            "chordal_tau": chordal_tau,
        }
        if record["bin"] == "C":
            klass, reason = classify({
                "proxy_tau": record["proxy_tau"],
                "borders_over_tau_edge": record["borders_over_tau_edge"],
                "kept": record["kept"],
                "stl_tau": record["stl_distance_tau"],
                "seam_tau": record["nearest_seam_tau"],
                "chordal_tau": chordal_tau,
            })
            record["class"] = klass
            record["reason"] = reason
        records.append(record)

    c_records = [item for item in records if item["bin"] == "C"]
    a_records = [item for item in records if item["bin"] == "A"]

    class_summary = {}
    for name in CLASSES:
        items = [item for item in c_records if item["class"] == name]
        area = sum(item["area_model"] for item in items)
        per_leaf = {}
        for leaf in (0, 1):
            subset = [item for item in items if item["leaf"] == leaf]
            sub_area = sum(item["area_model"] for item in subset)
            per_leaf[str(leaf)] = {
                "count": len(subset),
                "area_model": sub_area,
                "fraction_of_class_area": (sub_area / area) if area else 0.0,
            }
        reasons = {}
        for item in items:
            reasons[item["reason"]] = reasons.get(item["reason"], 0) + 1
        top = sorted(items, key=lambda item: -item["area_model"])[:10]
        class_summary[name] = {
            "count": len(items),
            "area_model": area,
            "fraction_of_bin_C_area": (area / bins["C"]["area_model"]) if bins["C"]["area_model"] else 0.0,
            "per_leaf": per_leaf,
            "reasons": reasons,
            "top10": [
                {
                    "fragment": item["fragment"],
                    "leaf": item["leaf"],
                    "face": item["face"],
                    "area_model": item["area_model"],
                    "reason": item["reason"],
                    "proxy_deviation": item["proxy_deviation"],
                    "proxy_tau": item["proxy_tau"],
                    "borders_over_tau_edge": item["borders_over_tau_edge"],
                    "nearest_over_tau_edge": item["nearest_over_tau_edge"],
                    "nearest_over_tau_edge_tau": item["nearest_over_tau_edge_tau"],
                    "nearest_seam": item["nearest_seam"],
                    "nearest_seam_tau": item["nearest_seam_tau"],
                    "stl_distance": item["stl_distance"],
                    "stl_distance_tau": item["stl_distance_tau"],
                    "stl_chordal": item["stl_chordal"],
                    "stl_chordal_tau": item["stl_chordal_tau"],
                    "kept": item["kept"],
                    "pip": item["pip"],
                    "pip_axes": item["pip_axes"],
                    "occ_stl": item["occ_stl"],
                    "propagated_other": item["propagated_other"],
                }
                for item in top
            ],
        }

    proxy_context = {}
    for threshold in (1.0, 10.0, 50.0):
        items = [item for item in c_records
                 if item["proxy_tau"] is not None and item["proxy_tau"] > threshold]
        item_area = sum(item["area_model"] for item in items)
        proxy_context[f">{threshold:g}tau"] = {
            "count": len(items),
            "area_model": item_area,
            "fraction_of_bin_C_area": (item_area / bins["C"]["area_model"])
            if bins["C"]["area_model"] else 0.0,
        }

    hist_edges = [0.0, 1.0, 2.0, 5.0, 10.0, 50.0, 100.0, 1000.0]
    c_edge_hist = histogram([item["nearest_over_tau_edge_tau"] for item in c_records],
                            [item["area_model"] for item in c_records], hist_edges)
    a_edge_hist = histogram([item["nearest_over_tau_edge_tau"] for item in a_records],
                            [item["area_model"] for item in a_records], hist_edges)
    c_seam_hist = histogram([item["nearest_seam_tau"] for item in c_records],
                            [item["area_model"] for item in c_records], hist_edges)
    a_seam_hist = histogram([item["nearest_seam_tau"] for item in a_records],
                            [item["area_model"] for item in a_records], hist_edges)
    c_stl_hist = histogram([item["stl_distance_tau"] for item in c_records],
                           [item["area_model"] for item in c_records], hist_edges)
    a_stl_hist = histogram([item["stl_distance_tau"] for item in a_records],
                           [item["area_model"] for item in a_records], hist_edges)

    def frac(items, predicate):
        area = sum(item["area_model"] for item in items)
        hit = sum(item["area_model"] for item in items if predicate(item))
        return (hit / area) if area else 0.0

    control = {}
    for label, items in (("A", a_records), ("C", c_records)):
        control[label] = {
            "count": len(items),
            "area_model": sum(item["area_model"] for item in items),
            "proxy_gt_1tau_area_fraction": frac(
                items, lambda item: item["proxy_tau"] is not None and item["proxy_tau"] > 1.0),
            "proxy_gt_10tau_area_fraction": frac(
                items, lambda item: item["proxy_tau"] is not None and item["proxy_tau"] > 10.0),
            "proxy_gt_50tau_area_fraction": frac(
                items, lambda item: item["proxy_tau"] is not None and item["proxy_tau"] > 50.0),
            "nearest_over_tau_edge_le_10tau_area_fraction": frac(
                items, lambda item: item["nearest_over_tau_edge_tau"] <= 10.0),
            "nearest_seam_le_5tau_area_fraction": frac(
                items, lambda item: item["nearest_seam_tau"] <= 5.0),
            "stl_le_chordal_area_fraction": frac(
                items, lambda item: item["stl_distance_tau"] <= chordal_tau),
            "median_proxy_tau": float(np.median(
                [item["proxy_tau"] for item in items if item["proxy_tau"] is not None]))
            if items else None,
            "median_nearest_over_tau_edge_tau": float(np.median(
                [item["nearest_over_tau_edge_tau"] for item in items])) if items else None,
            "median_nearest_seam_tau": float(np.median(
                [item["nearest_seam_tau"] for item in items])) if items else None,
            "median_stl_distance_tau": float(np.median(
                [item["stl_distance_tau"] for item in items])) if items else None,
        }

    def not_more(key):
        return control["C"][key] <= control["A"][key] + CONTROL_PP

    control_same = all([
        not_more("proxy_gt_1tau_area_fraction"),
        not_more("nearest_over_tau_edge_le_10tau_area_fraction"),
        not_more("nearest_seam_le_5tau_area_fraction"),
    ])

    c_area = bins["C"]["area_model"]
    reference = ec1["bins"]
    reconciliation = {}
    reconciled = True
    for name in BINS:
        ref_area = reference.get(name, {}).get("area_model", 0.0)
        got = bins[name]["area_model"]
        relative = abs(got - ref_area) / ref_area if ref_area else (0.0 if got == 0.0 else float("inf"))
        reconciliation[name] = {
            "corr1_area_model": got,
            "ec1_area_model": ref_area,
            "relative_error": relative,
        }
        if relative > 1.0e-3:
            reconciled = False

    operand_fraction = class_summary["C-operand"]["fraction_of_bin_C_area"]
    oracle_fraction = class_summary["C-oracle"]["fraction_of_bin_C_area"]
    label_fraction = class_summary["C-label"]["fraction_of_bin_C_area"]

    observations = {
        "operand_ge_80_and_label_lt_5": operand_fraction >= 0.80 and label_fraction < 0.05,
        "label_ge_20": label_fraction >= 0.20,
        "oracle_ge_30": oracle_fraction >= 0.30,
        "control_same_distances": control_same,
        "reconciliation_failed": not reconciled,
        "map_incomplete": any("class" not in item for item in c_records),
    }
    matched = [key for key, value in observations.items() if value]

    if observations["reconciliation_failed"]:
        outcome = "STOP_SCRIPT_BUG"
    elif observations["map_incomplete"]:
        outcome = "STOP_MAP_INCOMPLETE"
    elif control_same:
        outcome = "STOP_CONTROL_SAME_DISTANCES"
    elif observations["label_ge_20"]:
        outcome = "C_LABEL_ERROR"
    elif observations["oracle_ge_30"]:
        outcome = "C_ORACLE_UNRELIABLE"
    elif observations["operand_ge_80_and_label_lt_5"]:
        outcome = "C_OPERAND"
    else:
        outcome = "STOP_NO_ENUMERATED_ROW"

    sensitivity = {}
    for proxy_threshold in (0.5, 1.0, 10.0, 50.0):
        for sample_threshold in (10.0, 50.0):
            counts = {name: {"count": 0, "area_model": 0.0} for name in CLASSES}
            for item in c_records:
                klass, _ = classify_with_thresholds(
                    item, chordal_tau, proxy_threshold, sample_threshold)
                counts[klass]["count"] += 1
                counts[klass]["area_model"] += item["area_model"]
            sensitivity[f"proxy>{proxy_threshold:g}tau,sample>{sample_threshold:g}tau"] = {
                name: {
                    "count": counts[name]["count"],
                    "area_model": counts[name]["area_model"],
                    "fraction_of_bin_C_area": (counts[name]["area_model"] / c_area)
                    if c_area else 0.0,
                }
                for name in CLASSES
            }

    document = {
        "title": "CORR-1: attribution of M3 bin C on the EC-1 monocoque cut",
        "packet": "CORR-1",
        "grade": "FloatDecided diagnostics; no value is certified",
        "inputs": {
            "ec1_dump": str(DUMP_EC1),
            "gm2b_dump": str(DUMP_GM2B),
            "tables": str(WORK),
            "reference_stl": str(STL_PATH),
            "reference_bbox_diagonal": diag,
            "stl_chordal_error": chordal,
            "tau_in": tau,
            "stl_chordal_error_tau": chordal_tau,
            "over_tau_shared_edges": len(over_edges),
        },
        "thresholds": {
            "C_operand_proxy_tau": PROXY_OPERAND_TAU,
            "C_operand_kept_sample_tau": SAMPLE_OPERAND_TAU,
            "C_oracle_seam_tau": ORACLE_SEAM_TAU,
            "C_oracle_stl_chordal": chordal,
            "control_same_pp": CONTROL_PP,
            "open_seam_definition": "polyline of each R2 intersection arc plus every shared edge with side_gap > tau",
            "pip_graze_note": "the dump carries pip_axes booleans only; per-ray graze margins are not recorded, so graze is not separately measured",
        },
        "bins_total": bins,
        "bins_per_leaf": {
            f"{name}|leaf{leaf}": value
            for (name, leaf), value in sorted(per_leaf_bins.items())
        },
        "bin_C_classes": class_summary,
        "bin_C_proxy_context": proxy_context,
        "histograms": {
            "bin_C_nearest_over_tau_edge_tau": c_edge_hist,
            "bin_A_nearest_over_tau_edge_tau": a_edge_hist,
            "bin_C_nearest_seam_tau": c_seam_hist,
            "bin_A_nearest_seam_tau": a_seam_hist,
            "bin_C_stl_distance_tau": c_stl_hist,
            "bin_A_stl_distance_tau": a_stl_hist,
        },
        "control": {
            "bins": control,
            "control_same_distances": control_same,
            "rule": "C is not more often on high-deviation faces, nor nearer an over-tau edge or an open seam, than bin A by more than 5 percentage points of area",
        },
        "reconciliation": {
            "ec1_bin_C_area_model": c_area,
            "all_bins": reconciliation,
            "reconciled_within_0.1pct": reconciled,
        },
        "sensitivity": sensitivity,
        "observations": observations,
        "matched_observations": matched,
        "outcome": outcome,
        "outcome_table": {
            "C_OPERAND": "C-operand >= 80% and C-label < 5%: the Boolean is right on our operands; fix the leaves; M3 stays the yardstick",
            "C_LABEL_ERROR": "C-label >= 20%: a real classification or selection error; report clusters, then classify/select fix",
            "C_ORACLE_UNRELIABLE": "C-oracle >= 30%: the yardstick is unreliable; report; better oracle before any fix",
            "STOP_CONTROL_SAME_DISTANCES": "bin A control shows the same distances as bin C: distances do not explain bin C; STOP and re-diagnose",
            "STOP_SCRIPT_BUG": "classes sum wrong or area does not reconcile with EC-1: fix the scripts",
            "STOP_MAP_INCOMPLETE": "a value outside every enumerated class: the map is incomplete",
            "STOP_NO_ENUMERATED_ROW": "no pre-registered row matched: STOP and report",
        },
        "notes": [
            "C-operand is decided first: face proxy_deviation (F metric) > tau, or the face borders a shared edge with side_gap > tau, or a kept fragment's sample is farther than 10 tau from the reference STL.",
            "C-oracle is decided next: sample within 5 tau of an open seam, or within the REF-1 STL chordal error of the reference surface, or a discarded fragment (whose pip bit is membership in the other leaf while occ_stl is membership in the cut result; those predicates are not comparable).",
            "C-label is the residue: kept fragment, low proxy deviation, no near seam, and the sample is more than the STL chordal error from the reference.",
            "Bin A is the control. Its kept and discarded fragments are reported with the same distances; 'same' means C is not farther/more deviant than A by more than 5 percentage points of area.",
        ],
    }
    with open(OUTPUT, "w", encoding="utf-8") as handle:
        json.dump(document, handle, indent=1, sort_keys=True)
        handle.write("\n")
    print(f"CORR-1 wrote {OUTPUT}")
    for name in BINS:
        print(f"  bin {name}: {bins[name]['count']} area={bins[name]['area_model']:.6f}")
    for name in CLASSES:
        item = class_summary[name]
        print(f"  {name}: {item['count']} area={item['area_model']:.6f} frac={item['fraction_of_bin_C_area']:.6f}")
    print(f"  control_same={control_same} outcome={outcome}")
    print(f"  matched={matched}")


if __name__ == "__main__":
    if "--selftest" in sys.argv:
        sys.exit(selftest())
    main()
