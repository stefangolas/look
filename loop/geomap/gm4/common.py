"""Shared helpers for the GM-4 measurement scripts.

Every script reads only `loop/geomap/cache/f1__monocoque/gm4_dump.json.gz`, writes
its own section of `loop/geomap/f1__monocoque/gm4.json`, and has a
`--selftest` that bins hand-made records before any real data enters a claim.

Nothing here certifies: every value is a FloatDecided diagnostic.
"""

from __future__ import annotations

import gzip
import json
import math
import os
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
DUMP = os.path.join(ROOT, "loop", "geomap", "cache", "f1__monocoque", "gm4_dump.json.gz")
OUTPUT = os.path.join(ROOT, "loop", "geomap", "f1__monocoque", "gm4.json")

# The kernel's exact point tolerance (`face_arrangement::POINT_TOL`).
POINT_TOL = 1.0e-12


def load_dump(path: str = DUMP) -> dict:
    with gzip.open(path, "rt", encoding="utf-8") as handle:
        return json.load(handle)


def load_output() -> dict:
    if os.path.exists(OUTPUT):
        with open(OUTPUT, "r", encoding="utf-8") as handle:
            return json.load(handle)
    return {}


def write_section(name: str, section) -> None:
    document = load_output()
    document[name] = section
    with open(OUTPUT, "w", encoding="utf-8") as handle:
        json.dump(document, handle, indent=1, sort_keys=True)
        handle.write("\n")


def dist(a, b) -> float:
    return math.sqrt(sum((x - y) ** 2 for x, y in zip(a, b)))


def dist2(a, b) -> float:
    return math.hypot(a[0] - b[0], a[1] - b[1])


def point_segment_distance_2d(a, b, p) -> float:
    ax, ay = a
    bx, by = b
    px, py = p
    dx, dy = bx - ax, by - ay
    length2 = dx * dx + dy * dy
    if length2 <= 0.0:
        return math.hypot(px - ax, py - ay)
    t = max(0.0, min(1.0, ((px - ax) * dx + (py - ay) * dy) / length2))
    return math.hypot(px - (ax + dx * t), py - (ay + dy * t))


def nearest_side(loop_uv, uv):
    """The loop-side index nearest `uv`, and its parameter-space distance."""
    if not loop_uv or len(loop_uv) < 2:
        return None, None
    best = (None, float("inf"))
    for index in range(len(loop_uv)):
        gap = point_segment_distance_2d(
            loop_uv[index], loop_uv[(index + 1) % len(loop_uv)], uv
        )
        if gap < best[1]:
            best = (index, gap)
    return best


def face_index(dump: dict) -> dict:
    """(leaf, face) -> face record for faces that carry a chart."""
    return {
        (face["leaf"], face["face"]): face
        for face in dump["faces"]
        if face.get("loop_uv") is not None and "edges" in face
    }


def face_kind(dump: dict, leaf: int, face: int):
    for item in dump["faces"]:
        if item["leaf"] == leaf and item["face"] == face:
            return item.get("kind")
    return None


def distance_bin(distance, tau: float) -> str:
    """Atlas §10e.3 distance bins in units of tau_in."""
    if distance is None:
        return "null"
    if not math.isfinite(distance):
        return "OUT"
    ratio = distance / tau if tau > 0 else float("inf")
    if ratio < 2.0**-20:
        return "[0,2^-20)"
    exponents = [-20, -19, -18, -17, -16, -15, -14, -13, -12, -11, -10,
                 -9, -8, -7, -6, -5, -4, -3, -2, -1]
    for exponent in exponents:
        lower = 2.0**exponent
        upper = 2.0 ** (exponent + 1)
        if lower <= ratio < upper:
            if exponent == -2:
                return "AMBIG [0.25,0.5)"
            if exponent == -1:
                return "[0.5,1)"
            return f"[2^{exponent},2^{exponent + 1})"
    if ratio < 2.0:
        return "[1,2)"
    if ratio < 4.0:
        return "[2,4)"
    for exponent in range(2, 9):
        lower = 2.0**exponent
        upper = 2.0 ** (exponent + 1)
        if lower <= ratio < upper:
            return f"[2^{exponent},2^{exponent + 1})"
    return "OUT"


def angle_bin(angle) -> str:
    if angle is None:
        return "null"
    if angle < 1.0:
        return "AMBIG [0,1)"
    if angle < 10.0:
        return "[1,10)"
    if angle < 45.0:
        return "[10,45)"
    if angle <= 90.0:
        return "[45,90]"
    return "OUT"


def identity_bin(equal, position_gap=None) -> str:
    if equal:
        return "equal"
    if position_gap is not None and math.isfinite(position_gap) and position_gap <= POINT_TOL:
        return "AMBIG"
    return "unequal"


def selftest_report(name: str, checks: list) -> int:
    failed = [label for label, ok in checks if not ok]
    if failed:
        print(f"{name} SELFTEST FAIL: {', '.join(failed)}")
        return 1
    print(f"{name} selftest: {len(checks)} controls pass")
    return 0


def run_cli(selftest, measure):
    if "--selftest" in sys.argv:
        sys.exit(selftest())
    measure()
