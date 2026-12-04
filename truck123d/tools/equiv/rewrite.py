"""Equivalent-tree generation: rewrites that keep the denoted solid.

Every rewrite is an identity of regularized Booleans on point sets, so the
rewritten tree must realize to the same solid (symmetric-difference volume
0) and should construct whenever the original does. A rewrite that needs a
box disjoint from, or enclosing, a subtree takes the subtree's bounds from
`bounds(node)`.
"""
from __future__ import annotations

import copy
import json
import random


def boolean(mode, a, b):
    return {"boolean": {"mode": mode, "a": a, "b": b}}


def box_part(lo, hi):
    c = [(l + h) / 2 for l, h in zip(lo, hi)]
    d = [h - l for l, h in zip(lo, hi)]
    return {"part": {"solid": {"kind": "box", "length": d[0], "width": d[1], "height": d[2]},
                     "x": c[0], "y": c[1], "z": c[2]}}


def _plain(node):
    """A boolean node without a result placement (rewrites that move
    operands across a placement would change the solid)."""
    return "boolean" in node and not node.get("placement")


# Each rule: name, applicability test, rewrite. A rule returns a new node
# denoting the same point set as `node`.

def r_self_union(node, ctx):
    return boolean("union", node, copy.deepcopy(node))


def r_self_intersect(node, ctx):
    return boolean("intersect", node, copy.deepcopy(node))


def r_commute(node, ctx):
    b = node["boolean"]
    return boolean(b["mode"], b["b"], b["a"])


def r_subtract_meet(node, ctx):
    """A - B  ->  A - (A & B)"""
    b = node["boolean"]
    return boolean("subtract", b["a"], boolean("intersect", copy.deepcopy(b["a"]), b["b"]))


def r_meet_as_double_subtract(node, ctx):
    """A & B  ->  A - (A - B)"""
    b = node["boolean"]
    return boolean("subtract", b["a"], boolean("subtract", copy.deepcopy(b["a"]), b["b"]))


def r_chain_to_union(node, ctx):
    """(A - B) - C  ->  A - (B | C)"""
    b = node["boolean"]
    inner = b["a"]["boolean"]
    return boolean("subtract", inner["a"], boolean("union", inner["b"], b["b"]))


def r_union_to_chain(node, ctx):
    """A - (B | C)  ->  (A - B) - C"""
    b = node["boolean"]
    tool = b["b"]["boolean"]
    return boolean("subtract", boolean("subtract", b["a"], tool["a"]), tool["b"])


def r_reassociate(node, ctx):
    """(A op B) op C  ->  A op (B op C), op in {union, intersect}"""
    b = node["boolean"]
    inner = b["a"]["boolean"]
    return boolean(b["mode"], inner["a"], boolean(b["mode"], inner["b"], b["b"]))


def r_absorb_union(node, ctx):
    """A  ->  A | (A & X), X any solid (here a box over half of A's bounds)"""
    lo, hi = ctx.bounds(node)
    mid = [(l + h) / 2 for l, h in zip(lo, hi)]
    x = box_part(lo, [mid[0], hi[1], hi[2]])
    return boolean("union", node, boolean("intersect", copy.deepcopy(node), x))


def r_enclosing_meet(node, ctx):
    """A  ->  A & E, E a box strictly enclosing A"""
    lo, hi = ctx.bounds(node)
    pad = [0.1 * (h - l) + 1.0 for l, h in zip(lo, hi)]
    return boolean("intersect", node, box_part([l - p for l, p in zip(lo, pad)],
                                               [h + p for h, p in zip(hi, pad)]))


def r_far_cut(node, ctx):
    """A  ->  A - F, F a box disjoint from A"""
    lo, hi = ctx.bounds(node)
    size = max(h - l for l, h in zip(lo, hi))
    flo = [hi[0] + 0.5 * size + 1.0, lo[1], lo[2]]
    fhi = [flo[0] + 0.25 * size + 1.0, lo[1] + 0.25 * size + 1.0, lo[2] + 0.25 * size + 1.0]
    return boolean("subtract", node, box_part(flo, fhi))


def r_far_union_then_cut(node, ctx):
    """A  ->  (A | F) - F, F a box disjoint from A"""
    lo, hi = ctx.bounds(node)
    size = max(h - l for l, h in zip(lo, hi))
    flo = [lo[0], hi[1] + 0.5 * size + 1.0, lo[2]]
    fhi = [lo[0] + 0.25 * size + 1.0, flo[1] + 0.25 * size + 1.0, lo[2] + 0.25 * size + 1.0]
    far = box_part(flo, fhi)
    return boolean("subtract", boolean("union", node, far), copy.deepcopy(far))


RULES = {
    "self_union": (lambda n: True, r_self_union),
    "self_intersect": (lambda n: True, r_self_intersect),
    "commute": (lambda n: _plain(n) and n["boolean"]["mode"] in ("union", "intersect"), r_commute),
    "subtract_meet": (lambda n: _plain(n) and n["boolean"]["mode"] == "subtract", r_subtract_meet),
    "meet_as_double_subtract": (lambda n: _plain(n) and n["boolean"]["mode"] == "intersect",
                                r_meet_as_double_subtract),
    "chain_to_union": (lambda n: _plain(n) and n["boolean"]["mode"] == "subtract"
                       and _plain(n["boolean"]["a"]) and n["boolean"]["a"]["boolean"]["mode"] == "subtract",
                       r_chain_to_union),
    "union_to_chain": (lambda n: _plain(n) and n["boolean"]["mode"] == "subtract"
                       and _plain(n["boolean"]["b"]) and n["boolean"]["b"]["boolean"]["mode"] == "union",
                       r_union_to_chain),
    "reassociate": (lambda n: _plain(n) and n["boolean"]["mode"] in ("union", "intersect")
                    and _plain(n["boolean"]["a"]) and n["boolean"]["a"]["boolean"]["mode"] == n["boolean"]["mode"],
                    r_reassociate),
    "absorb_union": (lambda n: True, r_absorb_union),
    "enclosing_meet": (lambda n: True, r_enclosing_meet),
    "far_cut": (lambda n: True, r_far_cut),
    "far_union_then_cut": (lambda n: True, r_far_union_then_cut),
}


def solid_nodes(node, path="root"):
    """(path, node) for every node that denotes a solid and may be replaced:
    parts and booleans, not the insides of feature rewrites."""
    out = [(path, node)]
    if "boolean" in node:
        out += solid_nodes(node["boolean"]["a"], path + ".a")
        out += solid_nodes(node["boolean"]["b"], path + ".b")
    elif "group" in node:
        out = []
        for i, c in enumerate(node["group"]):
            out += solid_nodes(c, f"{path}.g{i}")
    return out


def replace(tree, path, new):
    if path == "root":
        return new
    tree = copy.deepcopy(tree)
    parts = path.split(".")[1:]
    node = tree
    for p in parts[:-1]:
        node = node["group"][int(p[1:])] if p.startswith("g") else node["boolean"][p]
    last = parts[-1]
    if last.startswith("g"):
        node["group"][int(last[1:])] = new
    else:
        node["boolean"][last] = new
    return tree


def variants(tree, ctx, count, seed, rules=None, steps=1):
    """`count` rewritten trees, each `steps` random applicable rewrites
    deep. Yields (description, tree)."""
    rng = random.Random(seed)
    names = sorted(rules or RULES)
    seen = set()
    attempts = 0
    while len(seen) < count and attempts < count * 20:
        attempts += 1
        current, trail = tree, []
        for _ in range(steps):
            sites = solid_nodes(current)
            rng.shuffle(sites)
            name = rng.choice(names)
            test, rule = RULES[name]
            site = next(((p, n) for p, n in sites if test(n)), None)
            if site is None:
                continue
            path, node = site
            try:
                current = replace(current, path, rule(copy.deepcopy(node), ctx))
            except Exception:
                continue
            trail.append(f"{name}@{path}")
        if not trail:
            continue
        key = json.dumps(current, sort_keys=True)
        if key in seen:
            continue
        seen.add(key)
        yield " + ".join(trail), current
