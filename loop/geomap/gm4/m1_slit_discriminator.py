"""M1: the slit discriminator on the GM-3B L3 population.

Population: every arc end on an authored edge whose geometric gap to the chord
exceeds tau_in (132 of 316 seed-face ends). Each end is binned Q1..Q4, Q0 or
Q-OUT, and the smallest rule over the dumped fields that separates the slit
ends from the rest is computed, not guessed.
"""

from __future__ import annotations

import sys

from common import (
    POINT_TOL,
    dist,
    dist2,
    face_index,
    face_kind,
    load_dump,
    nearest_side,
    run_cli,
    selftest_report,
    write_section,
)


def dcel_vertices_by_face(dump: dict) -> dict:
    return {(item["leaf"], item["face"]): item["vertices"] for item in dump["dcel"]}


def audit_index(dump: dict) -> dict:
    audit = dump.get("identity_audit") or {}
    by_face = {
        "identity_drops": {},
        "identity_conflicts": {},
        "local_id_collisions": {},
        "relabels": {},
        "slit_drops": {},
        "rebuild_fallbacks": {},
    }
    for name in by_face:
        for item in audit.get(name) or []:
            key = (item.get("leaf"), item.get("face"))
            by_face[name][key] = by_face[name].get(key, 0) + 1
    by_id = {}
    for item in audit.get("identity_drops") or []:
        by_id[item.get("id")] = by_id.get(item.get("id"), 0) + 1
    group_of = {}
    for group in audit.get("seed_groups") or []:
        for member in group.get("members") or []:
            group_of[member.get("seed")] = group
    return {
        "by_face": by_face,
        "by_id": by_id,
        "group_of": group_of,
        "fallback_hits": audit.get("fallback_hits") or {},
    }


def seed_face_ends(dump: dict) -> list:
    tau = dump["tau_in"]
    faces = face_index(dump)
    dcel = dcel_vertices_by_face(dump)
    audit = audit_index(dump)
    slit_face_ids = set()
    for arc in dump["arcs"]:
        if not arc.get("slit"):
            continue
        face_keys = [(arc["leaf"], arc["face"])]
        partner = arc.get("partner") or {}
        if "leaf" in partner and "face" in partner:
            face_keys.append((partner["leaf"], partner["face"]))
        for face_key in face_keys:
            for seed_id in arc.get("end_seeds") or []:
                if seed_id is not None:
                    slit_face_ids.add((face_key, seed_id))
    ends = []
    for seed in dump["seeds"]:
        face_f = (seed["leaf"], seed["faces"][0])
        face_g = (seed["leaf"], seed["faces"][1]) if len(seed["faces"]) > 1 else None
        for label, key, on_face in (
            ("f", face_f, seed.get("on_face_f") or {}),
            ("g", face_g, seed.get("on_face_g") or {}),
        ):
            if key is None or on_face.get("uv") is None:
                continue
            face = faces.get(key)
            if face is None:
                continue
            side, side_gap = nearest_side(face["loop_uv"], on_face["uv"])
            if side is None:
                continue
            edge = face["edges"][side] if side < len(face["edges"]) else {}
            sagitta = edge.get("chord_sagitta")
            if sagitta is None or sagitta <= tau:
                continue
            model_f = (seed.get("on_face_f") or {}).get("model_from_surface")
            model_g = (seed.get("on_face_g") or {}).get("model_from_surface")
            identity_f = (seed.get("on_face_f") or {}).get("identity")
            identity_g = (seed.get("on_face_g") or {}).get("identity")
            chord = seed.get("model_on_chord")
            record = {
                "seed": seed.get("seed_index"),
                "face": key[1],
                "leaf": key[0],
                "end": label,
                "slit": ((key, seed.get("id")) in slit_face_ids),
                "identity_equal": identity_f is not None and identity_f == identity_g,
                "model_gap": (
                    dist(model_f, model_g)
                    if model_f is not None and model_g is not None
                    else None
                ),
                "gap_f_to_chord": (
                    dist(model_f, chord)
                    if model_f is not None and chord is not None
                    else None
                ),
                "gap_g_to_chord": (
                    dist(model_g, chord)
                    if model_g is not None and chord is not None
                    else None
                ),
                "curve": edge.get("curve"),
                "face_kinds": [
                    face_kind(dump, seed["leaf"], seed["faces"][0]),
                    face_kind(dump, seed["leaf"], seed["faces"][1]),
                ],
                "dist_to_nearest_vertex": seed.get("dist_to_nearest_vertex"),
                "degree": seed.get("degree"),
                "side_gap_uv": side_gap,
                "sagitta": sagitta,
            }
            # Q2: a DCEL vertex for the seed on this face has arc-only degree 1
            # and is not on the face boundary within POINT_TOL in uv.
            q2 = False
            for vertex in dcel.get(key, []):
                if vertex.get("id") != seed.get("id"):
                    continue
                if vertex.get("degree_arc_only") != 1:
                    continue
                _, gap = nearest_side(face["loop_uv"], vertex["uv"])
                if gap is not None and gap > POINT_TOL:
                    q2 = True
            record["q2_face_arc_only_off_boundary"] = q2
            # Q3: within tau_in of an authored vertex, identified with it on
            # exactly one of the two faces.
            near_corner = []
            for candidate_key, candidate in ((face_f, seed.get("on_face_f")), (face_g, seed.get("on_face_g"))):
                candidate_face = faces.get(candidate_key) if candidate_key else None
                if candidate_face is None or not candidate or candidate.get("uv") is None:
                    near_corner.append(False)
                    continue
                near_corner.append(
                    min(dist2(candidate["uv"], corner) for corner in candidate_face["loop_uv"])
                    <= POINT_TOL
                )
            record["q3_vertex_one_side"] = (
                seed.get("dist_to_nearest_vertex") is not None
                and seed["dist_to_nearest_vertex"] <= tau
                and sum(1 for value in near_corner if value) == 1
            )
            group = audit["group_of"].get(seed.get("seed_index")) or {}
            members = group.get("members") or []
            record["seed_group_size"] = len(members)
            record["seed_group_max_member_to_root"] = group.get("max_member_to_root")
            record["seed_group_diameter"] = group.get("diameter")
            for name in (
                "identity_drops",
                "identity_conflicts",
                "local_id_collisions",
                "relabels",
                "slit_drops",
                "rebuild_fallbacks",
            ):
                record[f"{name}_at_face"] = audit["by_face"][name].get(key, 0)
            record["identity_drops_at_id"] = audit["by_id"].get(seed.get("id"), 0)
            record["fallback_hits_local_vertex"] = (
                audit["fallback_hits"].get("local_vertex") or 0
            )
            record["fallback_hits_local_position"] = (
                audit["fallback_hits"].get("local_position") or 0
            )
            ends.append(record)
    return ends


def bin_end(record: dict) -> str:
    if not record.get("identity_equal", True):
        return "Q1"
    if record.get("q2_face_arc_only_off_boundary"):
        return "Q2"
    if record.get("q3_vertex_one_side"):
        return "Q3"
    if record.get("degree") == 3:
        return "Q4"
    if not record.get("slit"):
        return "Q0"
    return "Q-OUT"


FIELDS = [
    "identity_equal",
    "model_gap",
    "gap_f_to_chord",
    "gap_g_to_chord",
    "curve",
    "face_kinds",
    "dist_to_nearest_vertex",
    "degree",
    "q2_face_arc_only_off_boundary",
    "q3_vertex_one_side",
    "side_gap_uv",
    "sagitta",
    "seed_group_size",
    "seed_group_max_member_to_root",
    "seed_group_diameter",
    "identity_drops_at_face",
    "identity_conflicts_at_face",
    "local_id_collisions_at_face",
    "relabels_at_face",
    "rebuild_fallbacks_at_face",
    "identity_drops_at_id",
    "fallback_hits_local_vertex",
    "fallback_hits_local_position",
]


def _predicate_value(record: dict, field: str):
    value = record.get(field)
    if isinstance(value, list):
        return tuple(value)
    return value


def predicate(record: dict, pred) -> bool:
    field, op, value = pred
    actual = _predicate_value(record, field)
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
        values = [_predicate_value(record, field) for record in records]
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
                "predicates": [_describe(pred)],
                "description": _describe(pred),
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
                    "predicates": [_describe(first), _describe(second)],
                    "description": f"{_describe(first)} AND {_describe(second)}",
                }
    return {"size": None, "predicates": [], "description": "none"}


def _describe(pred) -> str:
    field, op, value = pred
    if op == "is_null":
        return f"{field} is null"
    if isinstance(value, tuple):
        value = list(value)
    return f"{field} {op} {value}"


def selftest() -> int:
    def end(**overrides):
        record = {
            "slit": False,
            "identity_equal": True,
            "q2_face_arc_only_off_boundary": False,
            "q3_vertex_one_side": False,
            "degree": 2,
            "model_gap": 0.0,
            "gap_f_to_chord": 0.0,
            "gap_g_to_chord": 0.0,
            "curve": "line",
            "face_kinds": ["net", "net"],
            "dist_to_nearest_vertex": 1.0,
            "side_gap_uv": 0.0,
            "sagitta": 0.2,
        }
        record.update(overrides)
        return record

    checks = [
        ("Q1", bin_end(end(identity_equal=False)) == "Q1"),
        ("Q2", bin_end(end(q2_face_arc_only_off_boundary=True)) == "Q2"),
        ("Q3", bin_end(end(q3_vertex_one_side=True)) == "Q3"),
        ("Q4", bin_end(end(degree=3)) == "Q4"),
        ("Q0", bin_end(end()) == "Q0"),
        ("Q-OUT", bin_end(end(slit=True)) == "Q-OUT"),
        (
            "rule-single",
            find_rule([end(slit=True, degree=3), end(slit=True, degree=3), end(), end()])[
                "size"
            ]
            == 1,
        ),
        (
            "rule-pair",
            find_rule(
                [
                    end(slit=True, degree=3, curve="spline_span"),
                    end(slit=True, degree=3, curve="spline_span"),
                    end(degree=3, curve="line"),
                    end(degree=2, curve="spline_span"),
                ]
            )["size"]
            == 2,
        ),
        ("no-slit-rule", find_rule([end(), end()]) is None),
    ]
    return selftest_report("M1", checks)


def measure() -> None:
    dump = load_dump()
    ends = seed_face_ends(dump)
    bins = ["Q1", "Q2", "Q3", "Q4", "Q0", "Q-OUT"]
    contingency = {
        name: {"slit": 0, "not_slit": 0, "total": 0}
        for name in bins
    }
    rows = []
    for record in ends:
        name = bin_end(record)
        contingency[name]["slit" if record["slit"] else "not_slit"] += 1
        contingency[name]["total"] += 1
        rows.append({**record, "bin": name})
    rule = find_rule(ends)
    section = {
        "population": len(ends),
        "slit_ends": sum(1 for record in ends if record["slit"]),
        "contingency": contingency,
        "rule": rule,
        "ends": rows,
        "note": "FloatDecided diagnostics; Q1..Q4, Q0, Q-OUT per the packet table",
    }
    write_section("M1", section)
    print(
        f"M1: population={len(ends)} slit={section['slit_ends']} "
        f"rule={rule['description']}"
    )
    for name in bins:
        item = contingency[name]
        print(f"  {name}: slit={item['slit']} not_slit={item['not_slit']}")


if __name__ == "__main__":
    run_cli(selftest, measure)
