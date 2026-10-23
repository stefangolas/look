import json, re, sys

ROWS = [
    ("f1__monocoque", "f1/monocoque"),
    ("f1__engine_cover", "f1/engine_cover"),
    ("hypercar__body", "hypercar/body"),
    ("f1__track_rod_left", "f1/track_rod_left"),
]

def strip_timing(obj):
    """Recursively drop timing-flavored keys for the determinism compare."""
    if isinstance(obj, dict):
        return {k: strip_timing(v) for k, v in obj.items()
                if k.lower() not in ("wall_s", "wall", "duration", "elapsed",
                                     "elapsed_s", "timestamp", "ts", "time_s")}
    if isinstance(obj, list):
        return [strip_timing(x) for x in obj]
    return obj

def find_census(obj, path=""):
    """Yield (path, dict) for anything that looks like a trace census block."""
    hits = []
    if isinstance(obj, dict):
        keys = set(obj.keys())
        if {"crossed_faces", "endpoint_class_histogram"} <= keys or \
           {"exclusion_counts", "tier"} <= keys:
            hits.append((path, obj))
        for k, v in obj.items():
            hits += find_census(v, f"{path}.{k}")
    elif isinstance(obj, list):
        for i, v in enumerate(obj):
            hits += find_census(v, f"{path}[{i}]")
    return hits

for fname, row in ROWS:
    rec = json.load(open(f"loop/results/CENSUS-V7-{fname}.json", encoding="utf-8-sig"))
    runs = rec["runs"]
    assert len(runs) == 2, f"{row}: expected 2 runs, got {len(runs)}"
    p0 = strip_timing(runs[0]["door_refusal_payload"])
    p1 = strip_timing(runs[1]["door_refusal_payload"])
    det = p0 == p1
    print(f"=== {row} ===")
    print(f"  determinism 2x (timing-stripped): {'OK' if det else 'MISMATCH'}")
    if not det:
        s0, s1 = json.dumps(p0, sort_keys=True), json.dumps(p1, sort_keys=True)
        i = next((i for i, (a, b) in enumerate(zip(s0, s1)) if a != b), min(len(s0), len(s1)))
        print(f"    first diff at char {i}: ...{s0[max(0,i-80):i+80]!r}")
        print(f"                              vs ...{s1[max(0,i-80):i+80]!r}")
    # census / witness blocks
    for path, block in find_census(runs[0])[:3]:
        slim = {k: v for k, v in block.items()
                if not isinstance(v, (list, dict)) or k in
                ("endpoint_class_histogram", "endpoint_reason_histogram",
                 "exclusion_counts", "crossed_faces", "tier", "simple_arc_candidates",
                 "simple_arc_candidate_fraction", "maximal_chains", "retained_boxes",
                 "n_seg_certified", "n_seg_unresolved", "n_pairs_certified", "n_pairs_unresolved")}
        print(f"  census block {path}: {json.dumps(slim)[:600]}")
    if not find_census(runs[0]):
        print("  (no census/witness block found in payload)")
