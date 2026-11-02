"""M5: the weld conditions W1/W2, plus the cheap M2-lite pair count.

W1: every arc vertex appears with the same identity on both operands' DCELs
(shared / near < tau_in / missing).
W2: every seed's identity appears on both faces of its edge (both / one /
neither).
M2-lite: face pairs whose enclosures overlap but which share no arc.
"""

from __future__ import annotations

import math

from common import dist, load_dump, run_cli, selftest_report, write_section


def dcel_by_face(dump: dict) -> dict:
    return {(item["leaf"], item["face"]): item for item in dump["dcel"]}


def arc_vertices(dump: dict) -> dict:
    """leaf -> list of (identity, model) for every DCEL vertex on an arc."""
    out = {0: [], 1: []}
    for face in dump["dcel"]:
        arc_ids = set()
        for edge in face["edges"]:
            if edge["kind"] == "arc":
                arc_ids.add(edge["from"])
                arc_ids.add(edge["to"])
        for vertex in face["vertices"]:
            if vertex["id"] in arc_ids:
                out.setdefault(face["leaf"], []).append(
                    (vertex["id"], tuple(vertex["model"]))
                )
    return out


def weld_w1(dump: dict) -> dict:
    tau = dump["tau_in"]
    vertices = arc_vertices(dump)
    leaves = sorted(vertices)
    if len(leaves) < 2:
        return {"bins": {}, "items": []}
    left_leaf, right_leaf = leaves[0], leaves[1]
    right = vertices[right_leaf]
    right_ids = {identity for identity, _ in right}
    cell = tau if tau > 0 else 1.0
    grid = {}
    for identity, model in right:
        key = tuple(int(math.floor(coordinate / cell)) for coordinate in model)
        grid.setdefault(key, []).append((identity, model))
    bins = {"shared": 0, "near": 0, "missing": 0}
    items = []
    for identity, model in vertices[left_leaf]:
        if identity in right_ids:
            bins["shared"] += 1
            continue
        key = tuple(int(math.floor(coordinate / cell)) for coordinate in model)
        near = False
        for dx in (-1, 0, 1):
            for dy in (-1, 0, 1):
                for dz in (-1, 0, 1):
                    for other_identity, other_model in grid.get(
                        (key[0] + dx, key[1] + dy, key[2] + dz), []
                    ):
                        if dist(model, other_model) < tau:
                            near = True
                            items.append(
                                {
                                    "identity": identity,
                                    "model": list(model),
                                    "near_identity": other_identity,
                                    "gap": dist(model, other_model),
                                }
                            )
                            break
                    if near:
                        break
                if near:
                    break
            if near:
                break
        bins["near" if near else "missing"] += 1
    return {"bins": bins, "items": items}


def weld_w2(dump: dict) -> dict:
    dcel = dcel_by_face(dump)
    bins = {"both": 0, "one": 0, "neither": 0}
    items = []
    for seed in dump["seeds"]:
        identity = seed.get("id")
        face_indices = seed.get("faces") or []
        found = []
        for face in face_indices:
            key = (seed["leaf"], face)
            present = any(
                vertex["id"] == identity
                for vertex in dcel.get(key, {}).get("vertices", [])
            )
            found.append(present)
        count = sum(1 for value in found if value)
        name = "both" if count == 2 else ("one" if count == 1 else "neither")
        bins[name] += 1
        if name != "both":
            items.append(
                {
                    "seed": seed.get("seed_index"),
                    "identity": identity,
                    "leaf": seed.get("leaf"),
                    "faces": face_indices,
                    "present": found,
                }
            )
    return {"bins": bins, "items": items}


def m2_lite(dump: dict) -> dict:
    faces = [
        (face["leaf"], face["face"], face.get("bbox"))
        for face in dump["faces"]
        if face.get("bbox")
    ]
    arcs = set()
    for arc in dump["arcs"]:
        pair = (
            (arc["leaf"], arc["face"]),
            (arc["partner"]["leaf"], arc["partner"]["face"]),
        )
        arcs.add(tuple(sorted(pair)))
    count = 0
    items = []
    for index in range(len(faces)):
        leaf, face, bbox = faces[index]
        for other in range(index + 1, len(faces)):
            other_leaf, other_face, other_bbox = faces[other]
            if leaf == other_leaf:
                continue
            overlap = all(
                bbox["lo"][axis] <= other_bbox["hi"][axis]
                and other_bbox["lo"][axis] <= bbox["hi"][axis]
                for axis in range(3)
            )
            if not overlap:
                continue
            if tuple(sorted(((leaf, face), (other_leaf, other_face)))) in arcs:
                continue
            count += 1
            if len(items) < 50:
                items.append(
                    {
                        "leaf": leaf,
                        "face": face,
                        "other_leaf": other_leaf,
                        "other_face": other_face,
                    }
                )
    return {"count": count, "items": items}


def selftest() -> int:
    left = [(10, (0.0, 0.0, 0.0)), (11, (1.0, 0.0, 0.0)), (12, (2.0, 0.0, 0.0))]
    right = [(10, (0.0, 0.0, 0.0)), (99, (1.0 + 1.0e-13, 0.0, 0.0))]
    # Synthetic dump pieces for the weld rule.
    dump = {
        "tau_in": 0.1,
        "dcel": [
            {
                "leaf": 0,
                "face": 0,
                "vertices": [
                    {"id": identity, "model": list(model)}
                    for identity, model in left
                ],
                "edges": [
                    {"kind": "arc", "from": identity, "to": identity}
                    for identity, _ in left
                ],
            },
            {
                "leaf": 0,
                "face": 1,
                "vertices": [{"id": 10, "model": [0.0, 0.0, 0.0]}],
                "edges": [{"kind": "arc", "from": 10, "to": 10}],
            },
            {
                "leaf": 1,
                "face": 0,
                "vertices": [
                    {"id": identity, "model": list(model)}
                    for identity, model in right
                ],
                "edges": [
                    {"kind": "arc", "from": identity, "to": identity}
                    for identity, _ in right
                ],
            },
        ],
        "seeds": [
            {"seed_index": 0, "id": 10, "leaf": 0, "faces": [0, 1]},
        ],
    }
    w1 = weld_w1(dump)
    w2 = weld_w2(dump)
    checks = [
        ("w1-shared", w1["bins"]["shared"] >= 1),
        ("w1-near", w1["bins"]["near"] == 1),
        ("w1-missing", w1["bins"]["missing"] == 1),
        ("w2-both", w2["bins"]["both"] == 1),
    ]
    return selftest_report("M5", checks)


def measure() -> None:
    dump = load_dump()
    w1 = weld_w1(dump)
    w2 = weld_w2(dump)
    section = {
        "W1": w1,
        "W2": w2,
        "M2_lite": m2_lite(dump),
        "note": "FloatDecided diagnostics; near uses the model tolerance tau_in",
    }
    write_section("M5", section)
    print(f"M5 W1: {w1['bins']}")
    print(f"M5 W2: {w2['bins']}")
    print(f"M5 M2-lite candidate closed loops: {section['M2_lite']['count']}")


if __name__ == "__main__":
    run_cli(selftest, measure)
