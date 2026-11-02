"""M4: the minimal inconsistent R4 cycle at the first conflict.

Builds a parity union-find over the same R4 adjacency edges as `fragment_graph`
(so the witness does not depend on BFS order), finds the first inconsistent
cycle for the conflicting side bit, and bins each cycle edge by the
reconstruction provenance the identity audit records.
"""

from __future__ import annotations

from common import load_dump, run_cli, selftest_report, write_section


class ParityDsu:
    def __init__(self, size: int):
        self.parent = list(range(size))
        self.parity = [0] * size
        self.edge = [None] * size

    def find(self, node: int):
        if self.parent[node] == node:
            return node, 0
        root, parity = self.find(self.parent[node])
        self.parity[node] ^= parity
        self.parent[node] = root
        return root, self.parity[node]

    def union(self, left: int, right: int, flip: int, record):
        root_left, parity_left = self.find(left)
        root_right, parity_right = self.find(right)
        if root_left == root_right:
            return parity_left ^ parity_right ^ flip != 0
        if root_left <= root_right:
            self.parent[root_right] = root_left
            self.parity[root_right] = parity_left ^ parity_right ^ flip
            self.edge[root_right] = record
        else:
            self.parent[root_left] = root_right
            self.parity[root_left] = parity_left ^ parity_right ^ flip
            self.edge[root_left] = record
        return False


def shortest_path(edges: list, start: int, goal: int):
    """A shortest edge list from `start` to `goal` in the accepted graph."""
    adjacency = {}
    for edge in edges:
        adjacency.setdefault(edge["fragment"], []).append((edge["neighbor"], edge))
        adjacency.setdefault(edge["neighbor"], []).append((edge["fragment"], edge))
    queue = [start]
    previous = {start: None}
    while queue:
        node = queue.pop(0)
        if node == goal:
            path = []
            current = goal
            while previous[current] is not None:
                parent, edge = previous[current]
                path.append(edge)
                current = parent
            path.reverse()
            return path
        for neighbor, edge in adjacency.get(node, []):
            if neighbor in previous:
                continue
            previous[neighbor] = (node, edge)
            queue.append(neighbor)
    return None


def owner_of_fragment(dump: dict) -> dict:
    return {fragment["id"]: fragment.get("leaf") for fragment in dump["fragments"]}


def conflict_bit(dump: dict) -> int:
    r4 = dump.get("r4") or {}
    conflict = r4.get("conflict") or {}
    left = conflict.get("left_labels") or []
    right = conflict.get("right_labels") or []
    incoming = conflict.get("incoming_labels") or []
    for bit in range(max(len(left), len(right), len(incoming))):
        existing = right[bit] if bit < len(right) else None
        proposed = incoming[bit] if bit < len(incoming) else None
        if existing is not None and proposed is not None and existing != proposed:
            return bit
    return 1 if len(left) > 1 else 0


def edge_flip(edge: dict, bit: int, owners: dict) -> int:
    owner = owners.get(edge["fragment"], 0)
    return 1 if edge.get("kind") == "trace" and owner != bit else 0


def bin_edge(edge: dict, slit_cells: set) -> str:
    if edge.get("relabel_case") == "bits_miss":
        return "W-RELABEL"
    if edge.get("local_fallback"):
        return "W-FALLBACK"
    if edge.get("rebuild_fallback"):
        return "W-REBUILD"
    cell = tuple(edge.get("cell") or ())
    if cell in slit_cells or any(
        cell and (cell[0] in pair or cell[1] in pair) for pair in slit_cells
    ):
        return "W-SLIT"
    source_before = edge.get("source_before")
    source_after = edge.get("source_after")
    if source_before in (None, source_after) and (
        (edge.get("kind") == "trace") == (source_after == "trace")
    ):
        return "W-CLEAN"
    return "W-OUT"


def analyze(dump: dict, edges: list) -> dict:
    bit = conflict_bit(dump)
    owners = owner_of_fragment(dump)
    dsu = ParityDsu(len(dump["fragments"]))
    accepted = []
    cycle = None
    for edge in edges:
        inconsistent = dsu.union(
            edge["fragment"],
            edge["neighbor"],
            edge_flip(edge, bit, owners),
            edge,
        )
        if inconsistent:
            path = shortest_path(accepted, edge["fragment"], edge["neighbor"])
            if path is not None:
                cycle = path + [edge]
            break
        accepted.append(edge)
    slit_drops = (dump.get("identity_audit") or {}).get("slit_drops") or []
    slit_cells = {
        (item.get("id_a"), item.get("id_b"))
        for item in slit_drops
    }
    if cycle is None:
        return {"bit": bit, "cycle": [], "candidate_edges": [], "witness": "none"}
    rows = []
    candidates = []
    for edge in cycle:
        name = bin_edge(edge, slit_cells)
        row = {
            "fragment": edge.get("fragment"),
            "neighbor": edge.get("neighbor"),
            "cell": edge.get("cell"),
            "kind": edge.get("kind"),
            "source_before": edge.get("source_before"),
            "source_after": edge.get("source_after"),
            "relabel_case": edge.get("relabel_case"),
            "local_fallback": edge.get("local_fallback"),
            "rebuild_fallback": edge.get("rebuild_fallback"),
            "bin": name,
        }
        rows.append(row)
        if name != "W-CLEAN":
            candidates.append(row)
    if not candidates:
        witness = "W-CLEAN"
    else:
        witness = candidates[0]["bin"]
    return {
        "bit": bit,
        "cycle": rows,
        "candidate_edges": candidates,
        "witness": witness,
        "cycle_parity": sum(edge_flip(edge, bit, owners) for edge in cycle) % 2,
    }


def selftest() -> int:
    def edge(fragment, neighbor, kind="authored", **overrides):
        record = {
            "fragment": fragment,
            "neighbor": neighbor,
            "kind": kind,
            "cell": [fragment, neighbor],
            "source_before": "face_boundary",
            "source_after": "face_boundary",
            "relabel_case": None,
            "local_fallback": False,
            "rebuild_fallback": False,
        }
        record.update(overrides)
        return record

    dump = {
        "r4": {
            "conflict": {
                "left_labels": [False, True],
                "right_labels": [False, False],
                "incoming_labels": [False, True],
            }
        },
        "fragments": [{"id": index, "leaf": 0} for index in range(4)],
        "identity_audit": {"slit_drops": []},
    }
    edges = [
        edge(0, 1, "trace", source_before="trace", source_after="trace"),
        edge(1, 2),
        edge(2, 3, relabel_case="bits_miss"),
        edge(3, 0),
    ]
    result = analyze(dump, edges)
    checks = [
        ("cycle-found", len(result["cycle"]) == 4),
        ("parity", result["cycle_parity"] == 1),
        ("exactly-wrong-edge", len(result["candidate_edges"]) == 1),
        (
            "wrong-edge-bin",
            result["candidate_edges"]
            and result["candidate_edges"][0]["bin"] == "W-RELABEL",
        ),
        ("witness", result["witness"] == "W-RELABEL"),
    ]
    return selftest_report("M4", checks)


def measure() -> None:
    dump = load_dump()
    edges = ((dump.get("identity_audit") or {}).get("r4_graph") or {}).get("edges") or []
    edges = sorted(
        edges,
        key=lambda edge: (
            edge.get("fragment", 0),
            edge.get("neighbor", 0),
            tuple(edge.get("cell") or ()),
            edge.get("kind") or "",
        ),
    )
    result = analyze(dump, edges)
    result["note"] = "FloatDecided diagnostics; parity union-find over fragment_graph"
    write_section("M4", result)
    print(
        f"M4: bit={result['bit']} cycle={len(result['cycle'])} "
        f"witness={result['witness']}"
    )
    for row in result["cycle"]:
        print(
            f"  edge {row['fragment']}->{row['neighbor']} {row['kind']} "
            f"{row['bin']} cell={row['cell']}"
        )


if __name__ == "__main__":
    run_cli(selftest, measure)
