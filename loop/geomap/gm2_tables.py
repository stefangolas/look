"""GM-2B: convert the layered `gm4/2` dumps into geomap-1 tables.

    python loop/geomap/gm2_tables.py --all
    python loop/geomap/gm2_tables.py --row f1/monocoque

Reads `loop/geomap/cache/<row>/gm2b_dump.json.gz`, writes
`loop/geomap/<row>/` (CSV tables + meta.json + REPORT.md). Standard library
only; the report is produced by the existing `geomap.py report`.
"""

from __future__ import annotations

import csv
import gzip
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
GEOMAP = ROOT / "loop" / "geomap"
CACHE = GEOMAP / "cache"
sys.path.insert(0, str(GEOMAP))
import geomap  # noqa: E402


def row_dir(row: str) -> str:
    return row.replace("/", "__")


def write_csv(path: Path, rows: list[dict], columns: list[str]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8", newline="") as handle:
        writer = csv.DictWriter(handle, fieldnames=columns, extrasaction="ignore")
        writer.writeheader()
        for row in rows:
            writer.writerow(
                {
                    column: (
                        ""
                        if row.get(column) is None
                        else int(row[column])
                        if isinstance(row.get(column), bool)
                        else row[column]
                    )
                    for column in columns
                }
            )


def bit(value) -> int | None:
    return None if value is None else int(bool(value))


def flat_pairs(dump: dict) -> list[dict]:
    contact = (dump.get("layers") or {}).get("contact") or {}
    return ((contact.get("pairs") or {}).get("records")) or []


def face_tables(dump: dict) -> tuple[list[dict], list[dict], list[dict]]:
    tau = dump.get("tau_in") or 1.0
    vertices = {(v["leaf"], v["v"]): v.get("stored") for v in dump.get("vertices") or []}
    arcs = dump.get("arcs") or []
    fragments = dump.get("fragments") or []
    dcel = dump.get("dcel") or []
    crossed = {(item.get("leaf"), item.get("face")) for item in dcel}
    for arc in arcs:
        crossed.add((arc.get("leaf"), arc.get("face")))
        partner = arc.get("partner") or {}
        crossed.add((partner.get("leaf"), partner.get("face")))
    arc_count: dict[tuple, int] = {}
    for arc in arcs:
        key = (arc.get("leaf"), arc.get("face"))
        arc_count[key] = arc_count.get(key, 0) + 1
    piece: dict[tuple, dict] = {}
    for fragment in fragments:
        key = (fragment.get("leaf"), fragment.get("face"))
        item = piece.setdefault(key, {"count": 0, "area": None})
        item["count"] += 1
        area = fragment.get("area_model")
        if area is not None:
            item["area"] = area if item["area"] is None else min(item["area"], area)

    faces = []
    for face in dump.get("faces") or []:
        key = (face.get("leaf"), face.get("face"))
        loop = face.get("loop") or []
        pieces = piece.get(key) or {}
        faces.append(
            {
                "leaf": face.get("leaf"),
                "face": face.get("face"),
                "signature": f"{face.get('kind')}|{face.get('d4')}",
                "kind": face.get("kind"),
                "net": bit(face.get("kind") == "net"),
                "trim_vertex_count": len(loop),
                "trim_is_simple_ok": bit(len(loop) == len(set(loop))) if loop else None,
                "bbox_vs_net_hull": face.get("net_hull_excess"),
                "crossed": bit(key in crossed),
                "arcs_count": arc_count.get(key, 0),
                "pieces_count": pieces.get("count", 0),
                "min_piece_area": pieces.get("area"),
                "proxy_deviation": face.get("proxy_deviation"),
                "degeneracy": face.get("degeneracy"),
            }
        )

    edges = []
    for edge in dump.get("shared_edges") or []:
        leaf = edge.get("leaf")
        v0, v1 = edge.get("v0"), edge.get("v1")
        a, b = vertices.get((leaf, v0)), vertices.get((leaf, v1))
        length = None
        if a is not None and b is not None:
            length = sum((x - y) ** 2 for x, y in zip(a, b)) ** 0.5
        gap = edge.get("side_gap_surface_to_surface")
        faces_ = edge.get("faces") or []
        edges.append(
            {
                "leaf": leaf,
                "edge_v0": v0,
                "edge_v1": v1,
                "signature": "->".join(str(value) for value in faces_),
                "face_a": faces_[0] if len(faces_) > 0 else None,
                "face_b": faces_[1] if len(faces_) > 1 else None,
                "side_gap": gap,
                "side_gap_ok": None if gap is None else bit(gap <= tau),
                "length": length,
            }
        )

    leaves = []
    face_by_leaf: dict[int, int] = {}
    edge_by_leaf: dict[int, int] = {}
    vertex_by_leaf: dict[int, int] = {}
    for face in dump.get("faces") or []:
        leaf = face.get("leaf")
        face_by_leaf[leaf] = face_by_leaf.get(leaf, 0) + 1
    for edge in dump.get("shared_edges") or []:
        leaf = edge.get("leaf")
        edge_by_leaf[leaf] = edge_by_leaf.get(leaf, 0) + 1
    for vertex in dump.get("vertices") or []:
        leaf = vertex.get("leaf")
        vertex_by_leaf[leaf] = vertex_by_leaf.get(leaf, 0) + 1
    for leaf in dump.get("leaves") or []:
        index = leaf.get("leaf")
        v = vertex_by_leaf.get(index, 0)
        e = edge_by_leaf.get(index, 0)
        f = face_by_leaf.get(index, 0)
        leaves.append(
            {
                "leaf": index,
                "signature": f"digest={leaf.get('name')}",
                "faces_count": f,
                "edges_count": e,
                "vertices_count": v,
                "euler": v - e + f,
                "closed_ok": bit(f > 0),
            }
        )
    return faces, edges, leaves


def tree_rows(dump: dict) -> list[dict]:
    out = []
    for leaf in dump.get("leaves") or []:
        index = leaf.get("leaf")
        name = leaf.get("name")
        raw = leaf.get("raw_name")
        out.append(
            {
                "node": index,
                "op": "leaf",
                "leaf": index,
                "digest": name,
                "duplicate_of": None if raw == name else raw,
            }
        )
    return out


def pair_rows(dump: dict) -> list[dict]:
    out = []
    for record in flat_pairs(dump):
        pair = record.get("pair") or [None, None, None, None]
        out.append(
            {
                "pair_left_leaf": pair[0],
                "pair_left_face": pair[1],
                "pair_right_leaf": pair[2],
                "pair_right_face": pair[3],
                "identity": f"{pair[0]}:{pair[1]}-{pair[2]}:{pair[3]}",
                "signature": record.get("signature"),
                "outcome": record.get("outcome"),
                "cause": record.get("cause"),
                "min_gap": record.get("min_gap"),
                "min_gap_tau": record.get("min_gap_tau"),
                "normal_angle_deg": record.get("normal_angle_deg"),
                "near_miss": bit(record.get("near_miss")),
            }
        )
    return out


def arc_rows(dump: dict) -> list[dict]:
    out = []
    for arc in dump.get("arcs") or []:
        partner = arc.get("partner") or {}
        left = arc.get("residual_left")
        right = arc.get("residual_right")
        gap = None if left is None and right is None else max(
            value for value in (left, right, 0.0) if value is not None
        )
        out.append(
            {
                "arc": arc.get("id"),
                "pair_left_leaf": arc.get("leaf"),
                "pair_left_face": arc.get("face"),
                "pair_right_leaf": partner.get("leaf"),
                "pair_right_face": partner.get("face"),
                "signature": "slit" if arc.get("slit") else "arc",
                "seed_start": (arc.get("end_seeds") or [None, None])[0],
                "seed_end": (arc.get("end_seeds") or [None, None])[1],
                "length": arc.get("length"),
                "two_sided_gap": gap,
            }
        )
    return out


def seed_rows(dump: dict) -> list[dict]:
    out = []
    for seed in dump.get("seeds") or []:
        edge = seed.get("edge") or [None, None]
        raw_partner = seed.get("partner_leaf_face")
        if isinstance(raw_partner, dict):
            partner = raw_partner
        elif isinstance(raw_partner, list) and len(raw_partner) >= 2:
            partner = {"leaf": raw_partner[0], "face": raw_partner[1]}
        else:
            partner = {}
        signature = "ssi_seed"
        if seed.get("in_sliver"):
            signature += "|in_sliver"
        if seed.get("bulge_toward_partner"):
            signature += "|bulge"
        out.append(
            {
                "seed": seed.get("seed_index", seed.get("id")),
                "leaf": seed.get("leaf"),
                "edge_v0": edge[0],
                "edge_v1": edge[1],
                "other_leaf": partner.get("leaf"),
                "other_face": partner.get("face"),
                "tau": seed.get("tau_along_edge"),
                "degree": seed.get("degree"),
                "side_gap": seed.get("chord_distance"),
                "signature": signature,
            }
        )
    return out


def fragment_rows(dump: dict) -> list[dict]:
    out = []
    for fragment in dump.get("fragments") or []:
        labels = fragment.get("labels") or {}
        sample = fragment.get("sample") or [None, None, None]
        out.append(
            {
                "fragment": fragment.get("id"),
                "leaf": fragment.get("leaf"),
                "face": fragment.get("face"),
                "signature": (
                    "conflict"
                    if labels.get("conflict")
                    else "pip_unanimous"
                    if labels.get("pip_unanimous")
                    else "pip_split"
                ),
                "area": fragment.get("area_model"),
                "seed_x": sample[0],
                "seed_y": sample[1],
                "seed_z": sample[2],
                "seed_inside_ok": bit(labels.get("pip_unanimous")),
            }
        )
    return out


def adjacency_rows(dump: dict) -> list[dict]:
    graph = (dump.get("identity_audit") or {}).get("r4_graph") or {}
    out = []
    for edge in graph.get("edges") or []:
        out.append(
            {
                "fragment": edge.get("fragment"),
                "fragment_b": edge.get("neighbor"),
                "signature": edge.get("kind"),
                "shared_cell": edge.get("source"),
                "shared_v0": (edge.get("cell") or [None, None])[0],
                "shared_v1": (edge.get("cell") or [None, None])[1],
            }
        )
    return out


def witness_rows(row: str, dump: dict) -> list[dict]:
    witness = dump.get("witness")
    if not witness:
        return []
    out = []
    for event in witness.get("events") or []:
        out.append(
            {
                "row": row,
                "site": event.get("site"),
                "what": event.get("what"),
                "count": event.get("count"),
                "kind": "event",
            }
        )
    for margin in witness.get("margins") or []:
        out.append(
            {
                "row": row,
                "site": margin.get("site"),
                "what": "margin",
                "bins": json.dumps(margin.get("bins")),
                "decisions": margin.get("decisions"),
                "min_cliff": margin.get("min_cliff"),
                "kind": "margin",
            }
        )
    return out


def reference(row: str) -> dict | None:
    names = [row.split("/")[-1], row.replace("/", "_"), row.replace("/", "__")]
    for name in names:
        path = ROOT / "corpus" / "ttc" / "reference" / f"{name}.json"
        if path.exists():
            try:
                return json.loads(path.read_text(encoding="utf-8"))
            except (OSError, json.JSONDecodeError):
                return None
    return None


def convert(row: str) -> bool:
    source = CACHE / row_dir(row) / "gm2b_dump.json.gz"
    if not source.exists():
        print(f"GM-2B skip {row}: no dump at {source}")
        return False
    with gzip.open(source, "rt", encoding="utf-8") as handle:
        dump = json.load(handle)
    out = GEOMAP / row_dir(row)
    out.mkdir(parents=True, exist_ok=True)

    faces, edges, leaves = face_tables(dump)
    tables = {
        "faces": (
            faces,
            [
                "leaf", "face", "signature", "kind", "net", "trim_vertex_count",
                "trim_is_simple_ok", "bbox_vs_net_hull", "crossed", "arcs_count",
                "pieces_count", "min_piece_area", "proxy_deviation", "degeneracy",
            ],
        ),
        "edges": (
            edges,
            [
                "leaf", "edge_v0", "edge_v1", "signature", "face_a", "face_b",
                "side_gap", "side_gap_ok", "length",
            ],
        ),
        "leaves": (
            leaves,
            [
                "leaf", "signature", "faces_count", "edges_count", "vertices_count",
                "euler", "closed_ok",
            ],
        ),
        "tree": (tree_rows(dump), ["node", "op", "leaf", "digest", "duplicate_of"]),
        "pairs": (
            pair_rows(dump),
            [
                "identity", "pair_left_leaf", "pair_left_face", "pair_right_leaf",
                "pair_right_face", "signature", "outcome", "cause", "min_gap",
                "min_gap_tau", "normal_angle_deg", "near_miss",
            ],
        ),
        "arcs": (
            arc_rows(dump),
            [
                "arc", "pair_left_leaf", "pair_left_face", "pair_right_leaf",
                "pair_right_face", "signature", "seed_start", "seed_end", "length",
                "two_sided_gap",
            ],
        ),
        "seeds": (
            seed_rows(dump),
            [
                "seed", "leaf", "edge_v0", "edge_v1", "other_leaf", "other_face",
                "tau", "degree", "side_gap", "signature",
            ],
        ),
        "fragments": (
            fragment_rows(dump),
            [
                "fragment", "leaf", "face", "signature", "area", "seed_x", "seed_y",
                "seed_z", "seed_inside_ok",
            ],
        ),
        "adjacency": (
            adjacency_rows(dump),
            [
                "fragment", "fragment_b", "signature", "shared_cell", "shared_v0",
                "shared_v1",
            ],
        ),
        "witness": (
            witness_rows(row, dump),
            ["row", "site", "what", "count", "kind", "bins", "decisions", "min_cliff"],
        ),
    }
    for name, (rows, columns) in tables.items():
        write_csv(out / f"{name}.csv", rows, columns)

    status = dump.get("layer_status") or {}
    meta = {
        "schema": "geomap-1",
        "dump_schema": dump.get("schema"),
        "packet": "GM-2B",
        "row": row,
        "command": "cargo test --profile quick -p truck123d --test geomap_rows -- --ignored --nocapture",
        "tau_in": dump.get("tau_in"),
        "units": "model",
        "layer_status": status,
        "layers": {
            name: bool((status.get(name) or {}).get("reached"))
            for name in ("input", "contact", "split", "handoff")
        },
        "reference": reference(row),
        "population_note": "full per-entity tables from the layered gm4/2 dump; witness.csv carries WIT-1 events and margins",
    }
    (out / "meta.json").write_text(json.dumps(meta, indent=1) + "\n", encoding="utf-8")
    geomap.report(str(out))
    print(f"GM-2B wrote {out}")
    return True


def all_rows() -> list[str]:
    path = GEOMAP / "rows.json"
    document = json.loads(path.read_text(encoding="utf-8"))
    return [entry["row"] for entry in document.get("rows") or [] if entry.get("tree") is not None]


def main(argv: list[str]) -> int:
    if "--all" in argv:
        rows = all_rows()
    elif "--row" in argv:
        index = argv.index("--row")
        rows = [argv[index + 1]]
    else:
        print(__doc__)
        return 2
    converted = [row for row in rows if convert(row)]
    print(f"GM-2B converted {len(converted)}/{len(rows)} rows")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
