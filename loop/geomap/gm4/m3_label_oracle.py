"""M3: the label oracle.

For every fragment compare the three independent labels: the production R4
propagation (`propagated`), the 3-axis point-in-solid against the other leaf
(`pip_axes`), and the OCC reference STL (`occ_stl`). Bins A..F, OUT.
"""

from __future__ import annotations

from common import load_dump, run_cli, selftest_report, write_section


def bin_fragment(fragment: dict) -> str:
    labels = fragment.get("labels") or {}
    axes = labels.get("pip_axes") or []
    pip = labels.get("pip_unanimous")
    occ = labels.get("occ_stl")
    propagated = labels.get("propagated")
    owner = fragment.get("leaf")
    other = 1 - owner if owner in (0, 1) else None
    prop = None
    if propagated is not None and other is not None and other < len(propagated):
        prop = propagated[other]
    defined_axes = [value for value in axes if value is not None]
    split = bool(defined_axes) and any(value != defined_axes[0] for value in defined_axes)
    if split:
        return "D"
    if occ is None:
        return "E"
    if prop is None:
        return "F"
    if pip is None:
        return "OUT"
    if pip == occ == prop:
        return "A"
    if pip == occ and prop != pip:
        return "B"
    if pip != occ:
        return "C"
    return "OUT"


def selftest() -> int:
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
        ("A", bin_fragment(fragment()) == "A"),
        (
            "B",
            bin_fragment(fragment(labels={"propagated": [True, False]})) == "B",
        ),
        ("C", bin_fragment(fragment(labels={"occ_stl": False})) == "C"),
        ("D", bin_fragment(fragment(labels={"pip_axes": [True, False, True]})) == "D"),
        ("E", bin_fragment(fragment(labels={"occ_stl": None})) == "E"),
        ("F", bin_fragment(fragment(labels={"propagated": [True, None]})) == "F"),
        (
            "OUT",
            bin_fragment(fragment(labels={"pip_unanimous": None})) == "OUT",
        ),
    ]
    return selftest_report("M3", checks)


def measure() -> None:
    dump = load_dump()
    over_tau_faces = set()
    over_tau_edges = set()
    for edge in dump["shared_edges"]:
        gap = edge.get("side_gap_surface_to_surface")
        if gap is None or gap <= dump["tau_in"]:
            continue
        over_tau_edges.add((edge["leaf"], edge["v0"], edge["v1"]))
        for face in edge.get("faces") or []:
            over_tau_faces.add((edge["leaf"], face))
    bins = ["A", "B", "C", "D", "E", "F", "OUT"]
    summary = {
        name: {"count": 0, "area_model": 0.0, "faces": []}
        for name in bins
    }
    touching = {}
    for fragment in dump["fragments"]:
        name = bin_fragment(fragment)
        item = summary[name]
        item["count"] += 1
        item["area_model"] += fragment.get("area_model") or 0.0
        key = (fragment.get("leaf"), fragment.get("face"))
        if key not in item["faces"]:
            item["faces"].append(key)
        if name in ("B", "C"):
            hit = key in over_tau_faces
            if not hit:
                for edge in over_tau_edges:
                    if edge[0] != fragment.get("leaf"):
                        continue
                    if edge[1] in (fragment.get("id"),):
                        hit = True
            touching.setdefault(name, []).append(
                {
                    "fragment": fragment.get("id"),
                    "leaf": key[0],
                    "face": key[1],
                    "touches_over_tau_shared_edge": hit,
                }
            )
    for name in bins:
        summary[name]["faces"].sort()
    conflict = (dump.get("r4") or {}).get("conflict") or {}
    conflict_fragments = {conflict.get("left"), conflict.get("right")}
    for step in (conflict.get("path_left") or []) + (conflict.get("path_right") or []):
        conflict_fragments.add(step.get("fragment"))
    list_b = [item["fragment"] for item in touching.get("B", [])]
    list_c = [item["fragment"] for item in touching.get("C", [])]
    section = {
        "bins": summary,
        "face_list_B": list_b,
        "face_list_C": list_c,
        "over_tau_shared_edges": len(over_tau_edges),
        "B_or_C_touch_over_tau": {
            "B": any(item["touches_over_tau_shared_edge"] for item in touching.get("B", [])),
            "C": any(item["touches_over_tau_shared_edge"] for item in touching.get("C", [])),
        },
        "conflict_fragments": sorted(
            value for value in conflict_fragments if value is not None
        ),
        "B_outside_conflict": [
            fragment for fragment in list_b if fragment not in conflict_fragments
        ],
        "C_outside_conflict": [
            fragment for fragment in list_c if fragment not in conflict_fragments
        ],
        "note": "FloatDecided diagnostics; occ_stl uses the REF-1 1e-3 tolerance",
    }
    write_section("M3", section)
    for name in bins:
        print(f"M3 {name}: {summary[name]['count']} area={summary[name]['area_model']:.6f}")
    print(f"M3 B/C touch over-tau shared edges: {section['B_or_C_touch_over_tau']}")


if __name__ == "__main__":
    run_cli(selftest, measure)
