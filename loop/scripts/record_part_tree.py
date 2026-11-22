"""Record one corpus entry's construction tree WITHOUT building it (F1 parts).

The door dispatches every boolean to the kernel at record time (admission
probe). Here that probe is a no-op and a boolean's facts are answered from
its operands (union = sum of volumes, subtract = 0.999 of A), so the script
takes its authored path; leaves are measured by the kernel. A frame placing a
boolean result is pushed onto its leaves (a rigid motion distributes over
booleans); `Plane(origin=p)` defaults to the XY plane at p, as in build123d.
Recorded trees are checked against OCC per-solid volumes afterwards.

Needs a truck123d.pyd built from this tree first on PYTHONPATH (the installed
one is stale). usage: python record_part_tree.py <module> <entry> <args_json> <out_json>
"""
import json
import os
import sys
import time

# The door of THIS tree by default (a worktree's script must not silently
# record with another checkout's door); RECORD_DOOR overrides.
DOOR_DIR = os.environ.get(
    "RECORD_DOOR",
    os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))), "corpus", "ttc"),
)
# RECORD_SRC: another tree's src (hypercar, falcon_heavy); F1 by default.
SRC = os.environ.get("RECORD_SRC", r"C:\Users\stefa\look\corpus\ttc\trees\f1\src")
sys.path.insert(0, DOOR_DIR)
import door  # noqa: E402

door.ENGINE = "truck"
door._REALIZE = False
import collections, traceback
who = collections.Counter()
queries = {"skipped_admission": 0, "facts": 0, "realize": 0}
real_facts = door._kernel_facts
real_realize = door._kernel_realize


def facts(node, verb=None, carrier=None, phase=None, via=None):
    if phase == "admission" and contains_boolean(node):
        queries["skipped_admission"] += 1
        return None
    queries["facts"] += 1
    who[(verb, carrier, phase, via)] += 1
    return real_facts(node, verb=verb, carrier=carrier, phase=phase, via=via)


def realize(node, **kw):
    queries["realize"] += 1
    return real_realize(node, **kw)


door._kernel_facts = facts

# Record mode: a boolean node's facts are answered from its operands so the
# script takes its authored path (OCC guards: union >= largest operand,
# result valid and non-empty). Leaves are measured by the kernel. Recorded
# trees are verified afterwards against the OCC reference volume.
optimistic = {"boolean": 0}


def node_facts(node):
    if isinstance(node, dict) and "boolean" in node:
        b = node["boolean"]
        fa, fb = node_facts(b["a"]), node_facts(b["b"])
        (amn, amx), (bmn, bmx) = fa["bbox"], fb["bbox"]
        if b["mode"] == "union":
            v = fa["volume"] + fb["volume"]
            box = [[min(x, y) for x, y in zip(amn, bmn)], [max(x, y) for x, y in zip(amx, bmx)]]
        elif b["mode"] == "subtract":
            v = fa["volume"] * 0.999
            box = [amn, amx]
        else:
            box = [[max(x, y) for x, y in zip(amn, bmn)], [min(x, y) for x, y in zip(amx, bmx)]]
            if any(lo > hi for lo, hi in zip(*box)) or not fa.get("solid_count", 1) or not fb.get("solid_count", 1):
                # Disjoint operand boxes prove the intersection empty (as
                # OCC answers it): no solids, so `if shape.solids()` in the
                # source drops it (hypercar hinge: parts wholly outboard of
                # the |y| = 850 clip).
                optimistic["empty_intersect"] = optimistic.get("empty_intersect", 0) + 1
                if os.environ.get("RECORD_DEBUG"):
                    print("EMPTY_INTERSECT a", fa, "b", fb, file=sys.stderr)
                return {"solid_count": 0, "volume": 0.0, "volume_bracket": [0.0, 0.0], "bbox": [amn, amn]}
            v = min(fa["volume"], fb["volume"]) * 0.5
        optimistic["boolean"] += 1
        return {"solid_count": 1, "volume": v, "volume_bracket": [v, v], "bbox": box}
    if isinstance(node, dict) and "group" in node and contains_boolean(node):
        fs = [node_facts(c) for c in node["group"]]
        fs = [f for f in fs if f]
        v = sum(f["volume"] for f in fs)
        box = [[min(f["bbox"][0][i] for f in fs) for i in range(3)],
               [max(f["bbox"][1][i] for f in fs) for i in range(3)]]
        return {"solid_count": len(fs), "volume": v, "volume_bracket": [v, v], "bbox": box}
    if contains_boolean(node):
        raise TypeError("record mode: facts of a boolean under node keys %s" % sorted(node))
    return json.loads(real_facts(node, phase="facts", via="_leaf"))


def contains_boolean(node):
    if isinstance(node, dict):
        return "boolean" in node or any(contains_boolean(v) for v in node.values())
    if isinstance(node, list):
        return any(contains_boolean(v) for v in node)
    return False


real_shape_facts = door._Shape._facts


def shape_facts(self):
    node = self._node()
    if contains_boolean(node):
        return node_facts(node)
    return real_shape_facts(self)


door._Shape._facts = shape_facts

# Placing a boolean result: a rigid motion distributes over booleans,
# F(A op B) = F(A) op F(B), so the frame is pushed onto the operand leaves
# (and composed into any recorded node placement).
import math
pushed = {"placements": 0}
MIRROR = {"x": (-1, 1, 1), "y": (1, -1, 1), "z": (1, 1, -1)}


def mat_from(rec):
    if rec.get("rotation"):
        r = rec["rotation"]
        cols = [r["x_dir"], r["y_dir"], r["z_dir"]]
    else:
        a = math.radians(rec.get("rz", 0.0) or 0.0)
        c, s_ = math.cos(a), math.sin(a)
        cols = [[c, s_, 0.0], [-s_, c, 0.0], [0.0, 0.0, 1.0]]
    return [[cols[j][i] for j in range(3)] for i in range(3)]


def mul(a, b):
    return [[sum(a[i][k] * b[k][j] for k in range(3)) for j in range(3)] for i in range(3)]


def apply_frame(frame, rec):
    F = [[frame.x_dir[i], frame.y_dir[i], frame.z_dir[i]] for i in range(3)]
    t = [rec.get("x", 0.0), rec.get("y", 0.0), rec.get("z", 0.0)]
    t2 = [frame.o[i] + sum(F[i][k] * t[k] for k in range(3)) for i in range(3)]
    R = mat_from(rec)
    m = rec.get("mirror")
    if m:
        S = [[MIRROR[m][i] if i == j else 0.0 for j in range(3)] for i in range(3)]
        R2 = mul(mul(mul(S, F), S), R)
    else:
        R2 = mul(F, R)
    out = dict(rec)
    out["x"], out["y"], out["z"] = t2
    out["rz"] = 0.0
    out["rotation"] = {"x_dir": [R2[i][0] for i in range(3)],
                       "y_dir": [R2[i][1] for i in range(3)],
                       "z_dir": [R2[i][2] for i in range(3)]}
    return out


def push(frame, node):
    if isinstance(node, list):
        return [push(frame, n) for n in node]
    if not isinstance(node, dict):
        return node
    if "part" in node:
        out = dict(node)
        out["part"] = apply_frame(frame, node["part"])
        return out
    if "boolean" in node:
        out = dict(node)
        if node.get("placement"):
            out["placement"] = apply_frame(frame, node["placement"])
        else:
            b = dict(node["boolean"])
            b["a"], b["b"] = push(frame, b["a"]), push(frame, b["b"])
            out["boolean"] = b
        return out
    if "group" in node:
        out = dict(node)
        out["group"] = push(frame, node["group"])
        return out
    raise TypeError("cannot push a frame into node keys %s" % sorted(node))


real_mul = door._Frame.__mul__


def frame_mul(self, other):
    if isinstance(other, door._BooleanResult):
        pushed["placements"] += 1
        res = door._BooleanResult(push(self, other._node()))
        res.label, res.color = other.label, other.color
        return res
    return real_mul(self, other)


door._Frame.__mul__ = frame_mul


def boolean_solids(self):
    """build123d `shape.solids()` on a boolean result: empty when record-mode
    facts prove it empty (disjoint intersect), else the result itself."""
    try:
        facts_here = node_facts(self._node())
        if os.environ.get("RECORD_DEBUG"):
            print("BOOLEAN_SOLIDS", facts_here, file=sys.stderr)
        if facts_here.get("solid_count", 1) == 0:
            return []
    except Exception as exc:
        if os.environ.get("RECORD_DEBUG"):
            print("BOOLEAN_SOLIDS_EXC", repr(exc)[:300], file=sys.stderr)
    return [self]


door._BooleanResult.solids = boolean_solids

# Placing a compound whose children include boolean results (brakes:
# compound_from_instances over prototypes holding `band - drill` booleans):
# a boolean child is placed by the same frame push; parts and nested
# compounds keep the door's own placement copy.


def placed(child, loc):
    if isinstance(child, door._BooleanResult):
        return frame_mul(loc, child)
    if isinstance(child, door.Compound):
        out = door.Compound(label=child.label)
        out.color = child.color
        out._children = [placed(c, loc) for c in child._children]
        return out
    out = child._copy()
    door._locate_in_place(out, loc)
    return out


def leaves_or_booleans(self):
    out = []
    for child in self._children:
        if isinstance(child, door.Compound):
            out.extend(child._leaves_or_booleans())
        else:
            out.append(child)
    return out


real_locate = door.Compound.locate


def compound_locate(self, loc):
    if isinstance(loc, door._Frame) and any(
            isinstance(c, door._BooleanResult) for c in self._leaves_or_booleans()):
        pushed["placements"] += 1
        return placed(self, loc)
    return real_locate(self, loc)


door.Compound._leaves_or_booleans = leaves_or_booleans
door.Compound.locate = compound_locate

# build123d `Plane(origin=p)` is the XY plane at p (z_dir defaults to +Z).
real_plane_init = door.Plane.__init__


def plane_init(self, *args, origin=None, x_dir=None, z_dir=None, **kwargs):
    if not args and origin is not None and z_dir is None and not kwargs:
        z_dir = (0.0, 0.0, 1.0)
        if x_dir is None:
            x_dir = (1.0, 0.0, 0.0)
    return real_plane_init(self, *args, origin=origin, x_dir=x_dir, z_dir=z_dir, **kwargs)


door.Plane.__init__ = plane_init
door._kernel_realize = realize

module, entry, args, out = sys.argv[1], sys.argv[2], json.loads(sys.argv[3]), sys.argv[4]
t0 = time.time()
record = {"module": module, "entry": entry, "args": args}
try:
    obj = door.run_entry(SRC, module, entry, args)
    node = obj._node()
    with open(out, "w", encoding="utf-8") as fh:
        json.dump(node, fh, indent=1)
    record.update(ok=True, booleans=door._count_booleans(node))
except BaseException as exc:  # noqa: BLE001
    traceback.print_exc(limit=-8, file=sys.stderr)
    record.update(ok=False, error=type(exc).__name__, message=str(exc)[:400],
                  payload=getattr(exc, "payload", None))
record.update(optimistic=optimistic["boolean"], pushed=pushed["placements"], seconds=round(time.time() - t0, 2), queries=queries)
record["who"] = [list(k)+[v] for k, v in who.most_common(8)]
print(json.dumps(record, default=str))
