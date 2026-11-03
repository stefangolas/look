"""M6: the slit's missing variable on the monocoque (H-27).

Population: the same 132 seed-face ends M1 measured. Each end is binned by the
SSI/edge transversality and sliver fields GM-2A added to the `gm4/1.1` dump:

    T-GRAZE   angle_deg < 10
    T-DEG     |n_A x n_B| < 1e-3
    T-SLIVER  transversal, in_sliver and bulge_toward_partner
    T-CROSS   transversal and not in the sliver
    T-OUT     anything else (including a missing field)

The script reports the bin x slit table, the smallest rule over all dumped
fields that separates the 2 slit ends from the 130, and the turning points of
every arc that ends at a slit seed, measured against that seed's true edge.

Nothing is certified: every value is a FloatDecided diagnostic.
"""

from __future__ import annotations

import math
import sys

from common import (
    dist,
    load_dump,
    run_cli,
    selftest_report,
    write_section,
)
from m1_slit_discriminator import FIELDS as M1_FIELDS
from m1_slit_discriminator import seed_face_ends

BINS = ["T-GRAZE", "T-DEG", "T-SLIVER", "T-CROSS", "T-OUT"]

NEW_FIELDS = [
    "ssi_cross_norm",
    "angle_deg",
    "angle_deg_chord",
    "tau_along_edge",
    "bulge_toward_partner",
    "in_sliver",
    "carrier",
    "carrier_label",
    "side_index",
    "span_tau",
    "span_nearest_control_point_distance",
    "span_nearest_inflection_distance",
    "span_nearest_feature_distance",
]


def block_of(seed: dict, end: str) -> dict:
    if end == "f":
        return seed.get("on_face_f") or {}
    return seed.get("on_face_g") or {}


def attach_seed_fields(record: dict, seed: dict) -> dict:
    block = block_of(seed, record["end"])
    for name in (
        "normal",
        "normal_other",
        "ssi_tangent",
        "ssi_cross_norm",
        "edge_tangent_curve",
        "edge_tangent_chord",
        "angle_deg",
        "angle_deg_chord",
        "tau_along_edge",
        "bulge_toward_partner",
        "in_sliver",
        "carrier",
        "carrier_label",
        "side_index",
    ):
        value = block.get(name)
        if value is None:
            value = seed.get(name)
        record[name] = value
    span = block.get("span_position") or seed.get("span_position") or {}
    record["span_tau"] = span.get("tau")
    record["span_nearest_control_point_distance"] = span.get(
        "nearest_control_point_distance"
    )
    record["span_nearest_inflection_distance"] = span.get(
        "nearest_inflection_distance"
    )
    record["span_nearest_feature_distance"] = span.get("nearest_feature_distance")
    record["edge_curve_model"] = block.get("edge_curve_model")
    return record


def bin_transversality(record: dict) -> str:
    angle = record.get("angle_deg")
    cross_norm = record.get("ssi_cross_norm")
    if angle is not None and math.isfinite(angle) and angle < 10.0:
        return "T-GRAZE"
    if cross_norm is not None and math.isfinite(cross_norm) and cross_norm < 1.0e-3:
        return "T-DEG"
    if angle is None or cross_norm is None:
        return "T-OUT"
    if not (math.isfinite(angle) and math.isfinite(cross_norm)):
        return "T-OUT"
    if record.get("in_sliver") and record.get("bulge_toward_partner"):
        return "T-SLIVER"
    return "T-CROSS"


def predicate_value(record: dict, field: str):
    value = record.get(field)
    if isinstance(value, list):
        return tuple(value)
    return value


def predicate(record: dict, pred) -> bool:
    field, op, value = pred
    actual = predicate_value(record, field)
    if op == "is_null":
        return actual is None
    if actual is None:
        return False
    try:
        if op == "==":
            return actual == value
        if op == "<=":
            return actual <= value
        if op == ">=":
            return actual >= value
    except TypeError:
        return False
    return False


def candidate_predicates(records: list) -> list:
    predicates = []
    for field in FIELDS:
        values = [predicate_value(record, field) for record in records]
        if any(value is None for value in values):
            predicates.append((field, "is_null", None))
        concrete = sorted({value for value in values if value is not None})
        if not concrete:
            continue
        if len(concrete) <= 12:
            for value in concrete:
                predicates.append((field, "==", value))
        numeric = [value for value in concrete if isinstance(value, (int, float))]
        if len(numeric) == len(concrete):
            for left, right in zip(numeric, numeric[1:]):
                middle = 0.5 * (left + right)
                predicates.append((field, "<=", middle))
                predicates.append((field, ">=", middle))
    return predicates


def describe(pred) -> str:
    field, op, value = pred
    if op == "is_null":
        return f"{field} is null"
    if isinstance(value, tuple):
        value = list(value)
    return f"{field} {op} {value}"


def find_rule(records: list):
    slit = [record for record in records if record["slit"]]
    other = [record for record in records if not record["slit"]]
    if not slit:
        return None
    predicates = candidate_predicates(records)

    def covers_all(pred) -> bool:
        return all(predicate(record, pred) for record in slit)

    def excludes_all(pred) -> bool:
        return not any(predicate(record, pred) for record in other)

    for pred in predicates:
        if covers_all(pred) and excludes_all(pred):
            return {
                "size": 1,
                "predicates": [describe(pred)],
                "description": describe(pred),
            }
    single = [pred for pred in predicates if covers_all(pred)]
    for first in single:
        remaining = [record for record in other if predicate(record, first)]
        if not remaining:
            continue
        for second in predicates:
            if all(predicate(record, second) for record in slit) and not any(
                predicate(record, second) for record in remaining
            ):
                return {
                    "size": 2,
                    "predicates": [describe(first), describe(second)],
                    "description": f"{describe(first)} AND {describe(second)}",
                }
    return {"size": None, "predicates": [], "description": "none"}


FIELDS = list(M1_FIELDS) + NEW_FIELDS


def point_polyline_distance(point, polyline) -> float:
    best = float("inf")
    for a, b in zip(polyline, polyline[1:]):
        ab = [b[i] - a[i] for i in range(3)]
        length2 = sum(value * value for value in ab)
        if length2 <= 0.0:
            gap = dist(point, a)
        else:
            t = max(
                0.0,
                min(1.0, sum((point[i] - a[i]) * ab[i] for i in range(3)) / length2),
            )
            nearest = [a[i] + t * ab[i] for i in range(3)]
            gap = dist(point, nearest)
        best = min(best, gap)
    return best


def turning_points(polyline: list, edge: list) -> dict:
    if len(polyline) < 3 or len(edge) < 2:
        return {"points": [], "reason": "too few points"}
    distances = [point_polyline_distance(point, edge) for point in polyline]
    points = []
    for index in range(1, len(distances) - 1):
        before, current, after = distances[index - 1], distances[index], distances[index + 1]
        if current > before and current > after:
            kind = "maximum"
        elif current < before and current < after:
            kind = "minimum"
        else:
            continue
        points.append(
            {
                "index": index,
                "tau": index / (len(distances) - 1),
                "kind": kind,
                "distance": current,
                "model": polyline[index],
            }
        )
    minimum = min(range(len(distances)), key=lambda index: distances[index])
    maximum = max(range(len(distances)), key=lambda index: distances[index])
    return {
        "points": points,
        "global_min": {
            "index": minimum,
            "tau": minimum / (len(distances) - 1),
            "distance": distances[minimum],
            "model": polyline[minimum],
        },
        "global_max": {
            "index": maximum,
            "tau": maximum / (len(distances) - 1),
            "distance": distances[maximum],
            "model": polyline[maximum],
        },
    }


def point_segment_distance_2d(point, a, b) -> float:
    ab = [b[i] - a[i] for i in range(2)]
    length2 = sum(value * value for value in ab)
    if length2 <= 0.0:
        return math.hypot(point[0] - a[0], point[1] - a[1])
    t = max(
        0.0,
        min(1.0, sum((point[i] - a[i]) * ab[i] for i in range(2)) / length2),
    )
    return math.hypot(point[0] - (a[0] + t * ab[0]), point[1] - (a[1] + t * ab[1]))


def turning_points_uv(polyline: list, edge: list) -> dict:
    if len(polyline) < 3 or len(edge) != 2:
        return {"points": [], "reason": "too few points"}
    distances = [point_segment_distance_2d(point, edge[0], edge[1]) for point in polyline]
    points = []
    for index in range(1, len(distances) - 1):
        before, current, after = distances[index - 1], distances[index], distances[index + 1]
        if current > before and current > after:
            kind = "maximum"
        elif current < before and current < after:
            kind = "minimum"
        else:
            continue
        points.append(
            {
                "index": index,
                "tau": index / (len(distances) - 1),
                "kind": kind,
                "distance_uv": current,
                "uv": polyline[index],
            }
        )
    minimum = min(range(len(distances)), key=lambda index: distances[index])
    maximum = max(range(len(distances)), key=lambda index: distances[index])
    return {
        "points": points,
        "global_min": {
            "index": minimum,
            "tau": minimum / (len(distances) - 1),
            "distance_uv": distances[minimum],
            "uv": polyline[minimum],
        },
        "global_max": {
            "index": maximum,
            "tau": maximum / (len(distances) - 1),
            "distance_uv": distances[maximum],
            "uv": polyline[maximum],
        },
    }


def edge_uv_on_face(dump: dict, leaf: int, face: int, edge: list):
    for item in dump["faces"]:
        if item.get("leaf") != leaf or item.get("face") != face:
            continue
        loop = item.get("loop") or []
        loop_uv = item.get("loop_uv") or []
        if len(loop) != len(loop_uv):
            continue
        for index in range(len(loop)):
            a = loop[index]
            b = loop[(index + 1) % len(loop)]
            if (a == edge[0] and b == edge[1]) or (a == edge[1] and b == edge[0]):
                first = loop_uv[index]
                second = loop_uv[(index + 1) % len(loop_uv)]
                return (first, second) if a == edge[0] else (second, first)
    return None


def slit_arc_turning_points(dump: dict, records: list) -> list:
    slit_records = [record for record in records if record["slit"]]
    seeds = {seed["seed_index"]: seed for seed in dump["seeds"]}
    out = []
    seen = set()
    for record in slit_records:
        seed = seeds.get(record["seed"])
        if seed is None:
            continue
        edge_curve = record.get("edge_curve_model")
        if not edge_curve:
            continue
        for arc_index in seed.get("arcs") or []:
            if arc_index in seen:
                continue
            arc = dump["arcs"][arc_index]
            if seed["id"] not in (arc.get("end_seeds") or []):
                continue
            partner = arc.get("partner") or {}
            faces = {
                (arc.get("leaf"), arc.get("face")),
                (partner.get("leaf"), partner.get("face")),
            }
            if (record["leaf"], record["face"]) not in faces:
                continue
            polyline = arc.get("polyline_model") or []
            if (arc.get("leaf"), arc.get("face")) == (record["leaf"], record["face"]):
                uv_polyline = arc.get("uv_left") or []
            else:
                uv_polyline = arc.get("uv_right") or []
            edge_uv = edge_uv_on_face(
                dump, record["leaf"], record["face"], seed.get("edge") or []
            )
            seen.add(arc_index)
            out.append(
                {
                    "arc": arc_index,
                    "seed": seed["seed_index"],
                    "seed_id": seed["id"],
                    "edge": seed.get("edge"),
                    "leaf": record["leaf"],
                    "face": record["face"],
                    "partner": partner,
                    "segments": arc.get("segments"),
                    "slit": arc.get("slit"),
                    "end_seeds": arc.get("end_seeds"),
                    "turning": turning_points(polyline, edge_curve),
                    "turning_uv": turning_points_uv(uv_polyline, edge_uv)
                    if edge_uv
                    else {"points": [], "reason": "edge uv not found"},
                }
            )
    return out


def selftest() -> int:
    def record(**overrides):
        value = {
            "slit": False,
            "angle_deg": 45.0,
            "ssi_cross_norm": 0.5,
            "in_sliver": False,
            "bulge_toward_partner": False,
            "identity_equal": True,
            "model_gap": 0.0,
            "gap_f_to_chord": 0.0,
            "gap_g_to_chord": 0.0,
            "curve": "line",
            "face_kinds": ["net", "net"],
            "dist_to_nearest_vertex": 1.0,
            "degree": 2,
            "q2_face_arc_only_off_boundary": False,
            "q3_vertex_one_side": False,
            "side_gap_uv": 0.0,
            "sagitta": 0.2,
            "seed_group_size": 0,
            "seed_group_max_member_to_root": 0.0,
            "seed_group_diameter": 0.0,
            "identity_drops_at_face": 0,
            "identity_conflicts_at_face": 0,
            "local_id_collisions_at_face": 0,
            "relabels_at_face": 0,
            "rebuild_fallbacks_at_face": 0,
            "identity_drops_at_id": 0,
            "fallback_hits_local_vertex": 0,
            "fallback_hits_local_position": 0,
        }
        value.update(overrides)
        return value

    checks = [
        ("T-GRAZE", bin_transversality(record(angle_deg=5.0)) == "T-GRAZE"),
        (
            "T-DEG",
            bin_transversality(record(angle_deg=45.0, ssi_cross_norm=1.0e-4))
            == "T-DEG",
        ),
        (
            "T-SLIVER",
            bin_transversality(
                record(in_sliver=True, bulge_toward_partner=True)
            )
            == "T-SLIVER",
        ),
        ("T-CROSS", bin_transversality(record()) == "T-CROSS"),
        (
            "T-OUT",
            bin_transversality(record(angle_deg=None)) == "T-OUT",
        ),
        (
            "rule-single",
            find_rule(
                [
                    record(slit=True, angle_deg=5.0),
                    record(slit=True, angle_deg=5.0),
                    record(angle_deg=60.0),
                    record(angle_deg=70.0),
                ]
            )["size"]
            == 1,
        ),
        (
            "rule-pair",
            find_rule(
                [
                    record(slit=True, angle_deg=5.0, curve="spline_span"),
                    record(slit=True, angle_deg=5.0, curve="spline_span"),
                    record(angle_deg=5.0, curve="line"),
                    record(angle_deg=60.0, curve="spline_span"),
                ]
            )["size"]
            == 2,
        ),
        ("no-rule", find_rule([record(), record()]) is None),
        (
            "turning-extremum",
            turning_points(
                [[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.0]],
                [[-1.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
            )["global_max"]["distance"]
            == 1.0,
        ),
        (
            "turning-extremum-uv",
            turning_points_uv(
                [[0.0, 0.0], [0.0, 1.0], [0.0, 0.0]],
                [[0.0, 0.0], [1.0, 0.0]],
            )["global_max"]["distance_uv"]
            == 1.0,
        ),
    ]
    return selftest_report("M6", checks)


def measure() -> None:
    dump = load_dump()
    seeds = {seed["seed_index"]: seed for seed in dump["seeds"]}
    ends = seed_face_ends(dump)
    records = []
    contingency = {name: {"slit": 0, "not_slit": 0, "total": 0} for name in BINS}
    for record in ends:
        seed = seeds.get(record["seed"])
        if seed is None:
            continue
        attach_seed_fields(record, seed)
        name = bin_transversality(record)
        record["bin"] = name
        contingency[name]["slit" if record["slit"] else "not_slit"] += 1
        contingency[name]["total"] += 1
        records.append(record)
    rule = find_rule(records)
    turning = slit_arc_turning_points(dump, records)
    section = {
        "schema": dump.get("schema"),
        "population": len(records),
        "slit_ends": sum(1 for record in records if record["slit"]),
        "bins": BINS,
        "contingency": contingency,
        "rule": rule,
        "turning_points": turning,
        "ends": records,
        "note": "FloatDecided diagnostics; H-27 is measured, not certified",
    }
    write_section("M6", section)
    print(
        f"M6: population={len(records)} slit={section['slit_ends']} "
        f"rule={rule['description']}"
    )
    for name in BINS:
        item = contingency[name]
        print(f"  {name}: slit={item['slit']} not_slit={item['not_slit']}")
    for item in turning:
        turning_item = item["turning"]
        uv_item = item["turning_uv"]
        print(
            f"  arc={item['arc']} seed={item['seed']} edge={item['edge']} "
            f"turning_points={len(turning_item['points'])} "
            f"min={turning_item['global_min']['distance']:.6e} "
            f"max={turning_item['global_max']['distance']:.6e} "
            f"uv_points={len(uv_item['points'])}"
        )


if __name__ == "__main__":
    run_cli(selftest, measure)
