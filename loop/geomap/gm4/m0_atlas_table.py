"""M0: the atlas §10e pre-tabulation (run first).

Bins every R-REP pair and R-INC check the dump can produce with the §10e.3
rules, records each histogram with its grade mix, and reports the R-SYM broken
orbits (a face whose mirror image lands in a different bin).
"""

from __future__ import annotations

import math

from common import (
    angle_bin,
    dist,
    distance_bin,
    face_index,
    identity_bin,
    load_dump,
    run_cli,
    selftest_report,
    write_section,
)


def histogram(records: list) -> dict:
    bins = {}
    for record in records:
        name = record["bin"]
        item = bins.setdefault(
            name, {"count": 0, "F": 0, "C": 0, "S": 0, "members": []}
        )
        item["count"] += 1
        item["F"] += 1
        if len(item["members"]) < 50:
            item["members"].append(record["member"])
    return bins


def add(table: dict, group: str, name: str, records: list, quantity: str) -> None:
    bins = histogram(records)
    table.setdefault(group, {})[name] = {
        "quantity": quantity,
        "bins": bins,
        "grade_mix": {
            "F": sum(item["F"] for item in bins.values()),
            "C": sum(item["C"] for item in bins.values()),
            "S": sum(item["S"] for item in bins.values()),
        },
        "ambig_members": [
            member
            for key, item in bins.items()
            if "AMBIG" in key
            for member in item["members"]
        ],
        "out_members": [
            member for key, item in bins.items() if key == "OUT" for member in item["members"]
        ],
        "ambig_count": sum(
            item["count"] for key, item in bins.items() if "AMBIG" in key
        ),
        "out_count": bins.get("OUT", {}).get("count", 0),
    }


def build(dump: dict) -> dict:
    tau = dump["tau_in"]
    table = {}
    faces = face_index(dump)

    # R-REP: vertex stored vs surface, one record per incident face.
    records = []
    for vertex in dump["vertices"]:
        for face in vertex.get("on_faces") or []:
            model = face.get("model_from_surface")
            if model is None:
                continue
            gap = dist(vertex["stored"], model)
            records.append(
                {
                    "bin": distance_bin(gap, tau),
                    "member": {
                        "leaf": vertex["leaf"],
                        "v": vertex["v"],
                        "face": face["face"],
                        "gap": gap,
                    },
                }
            )
    add(table, "R-REP", "V.stored_surface", records, "distance in model units / tau_in")

    # R-REP: edge curve vs chord (the per-face side sagitta).
    records = []
    for face in dump["faces"]:
        for edge in face.get("edges") or []:
            sagitta = edge.get("chord_sagitta")
            if sagitta is None:
                continue
            records.append(
                {
                    "bin": distance_bin(sagitta, tau),
                    "member": {
                        "leaf": face["leaf"],
                        "face": face["face"],
                        "edge": [edge["v0"], edge["v1"]],
                        "sagitta": sagitta,
                    },
                }
            )
    add(table, "R-REP", "E.curve_chord", records, "side-vs-chord sagitta / tau_in")

    # R-REP: edge side_f vs side_g.
    records = []
    for edge in dump["shared_edges"]:
        gap = edge.get("side_gap_surface_to_surface")
        if gap is None:
            continue
        records.append(
            {
                "bin": distance_bin(gap, tau),
                "member": {
                    "leaf": edge["leaf"],
                    "edge": [edge["v0"], edge["v1"]],
                    "faces": edge["faces"],
                    "gap": gap,
                },
            }
        )
    add(table, "R-REP", "E.side_f_side_g", records, "surface-to-surface gap / tau_in")

    # R-REP: face surface vs fan proxy.
    records = []
    for face in dump["faces"]:
        value = face.get("proxy_deviation")
        if value is None:
            continue
        records.append(
            {
                "bin": distance_bin(value, tau),
                "member": {"leaf": face["leaf"], "face": face["face"], "gap": value},
            }
        )
    add(table, "R-REP", "F.surface_fan", records, "surface-to-fan distance / tau_in")

    # R-REP: face bbox vs net hull.
    records = []
    for face in dump["faces"]:
        value = face.get("net_hull_excess")
        if value is None:
            continue
        records.append(
            {
                "bin": distance_bin(value, tau),
                "member": {"leaf": face["leaf"], "face": face["face"], "excess": value},
            }
        )
    add(table, "R-REP", "F.bbox_net_hull", records, "bbox excess / tau_in")

    # R-REP: seed position from face f vs g, and identity f vs g.
    records = []
    identity_records = []
    for seed in dump["seeds"]:
        on_f = seed.get("on_face_f") or {}
        on_g = seed.get("on_face_g") or {}
        if on_f.get("model_from_surface") is not None and on_g.get(
            "model_from_surface"
        ) is not None:
            gap = dist(on_f["model_from_surface"], on_g["model_from_surface"])
            records.append(
                {
                    "bin": distance_bin(gap, tau),
                    "member": {"seed": seed["seed_index"], "gap": gap},
                }
            )
        identity_records.append(
            {
                "bin": identity_bin(
                    on_f.get("identity") is not None
                    and on_f.get("identity") == on_g.get("identity")
                ),
                "member": {
                    "seed": seed["seed_index"],
                    "identity_f": on_f.get("identity"),
                    "identity_g": on_g.get("identity"),
                },
            }
        )
    add(table, "R-REP", "seed.position_f_g", records, "model distance / tau_in")
    add(table, "R-REP", "seed.identity_f_g", identity_records, "equal / unequal / AMBIG")

    # R-REP: seed position vs chord.
    records = []
    for seed in dump["seeds"]:
        gap = seed.get("chord_distance")
        if gap is None:
            continue
        records.append(
            {
                "bin": distance_bin(gap, tau),
                "member": {"seed": seed["seed_index"], "gap": gap},
            }
        )
    add(table, "R-REP", "seed.position_chord", records, "model distance / tau_in")

    # R-REP: arc residual and uv-lift-to-polyline.
    for name, field, quantity in (
        ("arc.residual", "residual_left", "surface image gap / tau_in"),
        ("arc.uv_lift", "uv_lift_to_polyline_left", "lift-to-polyline distance / tau_in"),
    ):
        records = []
        for arc in dump["arcs"]:
            value = arc.get(field)
            if value is None:
                continue
            records.append(
                {
                    "bin": distance_bin(value, tau),
                    "member": {"arc": arc["id"], "value": value},
                }
            )
        add(table, "R-REP", name, records, quantity)

    # R-REP: fragment area_uv * J vs area_model.
    records = []
    for fragment in dump["fragments"]:
        area = fragment.get("area_model")
        other = fragment.get("area_uv_times_jacobian")
        if area is None or other is None:
            continue
        gap = abs(other - area)
        records.append(
            {
                "bin": distance_bin(gap, tau),
                "member": {
                    "fragment": fragment["id"],
                    "area_model": area,
                    "area_uv_times_jacobian": other,
                    "gap": gap,
                },
            }
        )
    add(table, "R-REP", "fragment.area_uv_jacobian", records, "area difference / tau_in")

    # R-REP: symmetry residual per face.
    records = []
    for face in (dump.get("symmetry") or {}).get("faces") or []:
        value = face.get("residual")
        if value is None:
            continue
        records.append(
            {
                "bin": distance_bin(value, tau),
                "member": {
                    "leaf": face["leaf"],
                    "face": face["face"],
                    "image_face": face["image_face"],
                    "residual": value,
                },
            }
        )
    add(table, "R-REP", "symmetry.face_residual", records, "mirror residual / tau_in")

    # R-INC: DCEL vertex degree and DCEL edge cell incidence.
    records = []
    for face in dump["dcel"]:
        for vertex in face["vertices"]:
            records.append(
                {
                    "bin": str(vertex.get("degree")),
                    "member": {
                        "leaf": face["leaf"],
                        "face": face["face"],
                        "vertex": vertex["index"],
                        "degree": vertex.get("degree"),
                    },
                }
            )
    add(table, "R-INC", "dcel.vertex_degree", records, "expected degree / other / OUT")
    records = []
    for face in dump["dcel"]:
        for edge in face["edges"]:
            cells = [edge.get("left_cell"), edge.get("right_cell")]
            present = sum(1 for cell in cells if cell is not None)
            records.append(
                {
                    "bin": str(present),
                    "member": {
                        "leaf": face["leaf"],
                        "face": face["face"],
                        "edge": [edge["from"], edge["to"]],
                        "cells": cells,
                    },
                }
            )
    add(table, "R-INC", "dcel.edge_fragment_incidence", records, "0 / 1 / 2")

    # R-INC: leaf closure/use counts from the faces table.
    records = []
    for leaf in dump["leaves"]:
        loop_vertices = set()
        loop_edges = {}
        for face in dump["faces"]:
            if face["leaf"] != leaf["leaf"]:
                continue
            loop = face.get("loop") or []
            for index in range(len(loop)):
                a = loop[index]
                b = loop[(index + 1) % len(loop)]
                loop_vertices.add(a)
                key = (min(a, b), max(a, b))
                loop_edges[key] = loop_edges.get(key, 0) + 1
        bad = sum(1 for count in loop_edges.values() if count != 2)
        records.append(
            {
                "bin": str(bad),
                "member": {"leaf": leaf["leaf"], "non_two_use_edges": bad},
            }
        )
    add(table, "R-INC", "leaf.edge_use", records, "non-2 use count")

    return table


def broken_orbits(dump: dict) -> dict:
    symmetry = dump.get("symmetry") or {}
    if not symmetry.get("detected"):
        return {"detected": False, "broken": [], "count": 0}
    face_by_key = face_index(dump)
    tau = dump["tau_in"]

    def signature(face: dict):
        return (
            face.get("d4"),
            distance_bin(face.get("proxy_deviation"), tau),
            distance_bin(face.get("net_hull_excess"), tau),
            distance_bin(face.get("degeneracy"), tau),
        )

    broken = []
    for image in symmetry.get("faces") or []:
        key = (image["leaf"], image["face"])
        other = (image["image_leaf"], image["image_face"])
        if key >= other:
            continue
        left = face_by_key.get(key)
        right = face_by_key.get(other)
        if left is None or right is None:
            continue
        if signature(left) != signature(right):
            broken.append(
                {
                    "leaf": key[0],
                    "face": key[1],
                    "image_leaf": other[0],
                    "image_face": other[1],
                    "signature": list(signature(left)),
                    "image_signature": list(signature(right)),
                }
            )
    return {
        "detected": True,
        "mirror": {
            "plane_point": symmetry.get("plane_point"),
            "plane_normal": symmetry.get("plane_normal"),
        },
        "broken": broken,
        "count": len(broken),
        "orbits": len(symmetry.get("faces") or []) // 2,
    }


def selftest() -> int:
    tau = 0.1
    checks = [
        ("distance-null", distance_bin(None, tau) == "null"),
        ("distance-zero", distance_bin(0.0, tau) == "[0,2^-20)"),
        ("distance-ambig", "AMBIG" in distance_bin(0.3 * tau, tau)),
        ("distance-out", distance_bin(1000.0 * tau, tau) == "OUT"),
        ("identity-equal", identity_bin(True) == "equal"),
        ("identity-unequal", identity_bin(False) == "unequal"),
        ("angle-ambig", "AMBIG" in angle_bin(0.5)),
    ]
    dump = {
        "tau_in": tau,
        "faces": [
            {
                "leaf": 0,
                "face": 0,
                "d4": "id",
                "proxy_deviation": 0.0,
                "net_hull_excess": 0.0,
                "degeneracy": 1.0,
                "loop_uv": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                "edges": [],
            },
            {
                "leaf": 0,
                "face": 1,
                "d4": "transpose",
                "proxy_deviation": 0.0,
                "net_hull_excess": 0.0,
                "degeneracy": 1.0,
                "loop_uv": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                "edges": [],
            },
        ],
        "symmetry": {
            "detected": True,
            "faces": [
                {
                    "leaf": 0,
                    "face": 0,
                    "image_leaf": 0,
                    "image_face": 1,
                }
            ],
        },
    }
    result = broken_orbits(dump)
    checks.append(("broken-orbit", result["count"] == 1))
    return selftest_report("M0", checks)


def measure() -> None:
    dump = load_dump()
    table = build(dump)
    section = {
        "atlas_table": table,
        "R-SYM": broken_orbits(dump),
        "tau_in": dump["tau_in"],
        "note": "§10e.3 bins; every grade is FloatDecided (F). AMBIG/OUT members are capped at 50",
    }
    write_section("M0", section)
    cells = sum(len(group) for group in table.values())
    print(f"M0: {cells} (entity, relation, quantity) cells")
    for group, entries in table.items():
        print(f"  {group}: {len(entries)}")
    print(f"M0 broken orbits: {section['R-SYM']['count']}")


if __name__ == "__main__":
    run_cli(selftest, measure)
