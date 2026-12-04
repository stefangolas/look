"""Triangle meshes from GLB files: point containment by ray parity and
point-to-mesh distance. numpy only."""
from __future__ import annotations

import json
import struct

import numpy as np

_COMPONENT = {5120: np.int8, 5121: np.uint8, 5122: np.int16, 5123: np.uint16,
              5125: np.uint32, 5126: np.float32}
_WIDTH = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}


def _accessor(gltf, binary, index):
    acc = gltf["accessors"][index]
    view = gltf["bufferViews"][acc["bufferView"]]
    dtype = _COMPONENT[acc["componentType"]]
    width = _WIDTH[acc["type"]]
    start = view.get("byteOffset", 0) + acc.get("byteOffset", 0)
    stride = view.get("byteStride")
    count = acc["count"]
    item = np.dtype(dtype).itemsize * width
    if stride and stride != item:
        raw = np.frombuffer(binary, np.uint8, count=stride * count, offset=start)
        raw = raw.reshape(count, stride)[:, :item].copy()
        return raw.view(dtype).reshape(count, width).astype(np.float64)
    return np.frombuffer(binary, dtype, count=count * width, offset=start).reshape(count, width)


def _quat_matrix(q):
    x, y, z, w = q
    return np.array([
        [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
        [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
        [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
    ])


def _node_matrix(node):
    m = np.eye(4)
    if "matrix" in node:
        return np.asarray(node["matrix"], float).reshape(4, 4).T
    if "scale" in node:
        m = np.diag(list(node["scale"]) + [1.0]) @ m
    if "rotation" in node:
        r = np.eye(4)
        r[:3, :3] = _quat_matrix(node["rotation"])
        m = r @ m
    if "translation" in node:
        t = np.eye(4)
        t[:3, 3] = node["translation"]
        m = t @ m
    return m


def load_glb(path):
    """A list of solids, one per mesh node: each an (T x 3 x 3) triangle
    array in world coordinates. The parts of one result are kept apart so a
    point is inside when it is inside any part."""
    data = open(path, "rb").read()
    magic, _version, _length = struct.unpack_from("<III", data, 0)
    if magic != 0x46546C67:
        raise ValueError(f"{path}: not a GLB file")
    offset, gltf, binary = 12, None, b""
    while offset < len(data):
        size, kind = struct.unpack_from("<II", data, offset)
        chunk = data[offset + 8: offset + 8 + size]
        if kind == 0x4E4F534A:
            gltf = json.loads(chunk)
        elif kind == 0x004E4942:
            binary = chunk
        offset += 8 + size
    solids = []

    def visit(index, parent):
        node = gltf["nodes"][index]
        m = parent @ _node_matrix(node)
        if "mesh" in node:
            tris = []
            for prim in gltf["meshes"][node["mesh"]]["primitives"]:
                if prim.get("mode", 4) != 4:
                    continue
                pos = _accessor(gltf, binary, prim["attributes"]["POSITION"]).astype(np.float64)
                pos = pos @ m[:3, :3].T + m[:3, 3]
                if "indices" in prim:
                    idx = _accessor(gltf, binary, prim["indices"]).reshape(-1).astype(np.int64)
                else:
                    idx = np.arange(len(pos))
                tris.append(pos[idx].reshape(-1, 3, 3))
            if tris:
                solids.append(np.concatenate(tris))
        for child in node.get("children", []):
            visit(child, m)

    scene = gltf["scenes"][gltf.get("scene", 0)]
    for root in scene["nodes"]:
        visit(root, np.eye(4))
    return solids


class MeshSolid:
    """Containment by +z ray parity over one closed triangle mesh, with an
    xy grid over triangle footprints."""

    def __init__(self, tris, grid=96):
        self.tris = tris
        lo = tris.reshape(-1, 3).min(axis=0)
        hi = tris.reshape(-1, 3).max(axis=0)
        self.lo, self.hi = lo, hi
        span = np.maximum(hi[:2] - lo[:2], 1e-12)
        self.grid = grid
        self.cell = span / grid
        tmin = np.floor((tris[:, :, :2].min(axis=1) - lo[:2]) / self.cell).astype(int).clip(0, grid - 1)
        tmax = np.floor((tris[:, :, :2].max(axis=1) - lo[:2]) / self.cell).astype(int).clip(0, grid - 1)
        buckets = {}
        for t, (a, b) in enumerate(zip(tmin, tmax)):
            for i in range(a[0], b[0] + 1):
                for j in range(a[1], b[1] + 1):
                    buckets.setdefault(i * grid + j, []).append(t)
        self.buckets = {k: np.asarray(v) for k, v in buckets.items()}

    def contains(self, p):
        out = np.zeros(len(p), bool)
        inbox = np.all((p >= self.lo) & (p <= self.hi), axis=1)
        idx = np.nonzero(inbox)[0]
        if not len(idx):
            return out
        q = p[idx]
        cij = np.floor((q[:, :2] - self.lo[:2]) / self.cell).astype(int).clip(0, self.grid - 1)
        key = cij[:, 0] * self.grid + cij[:, 1]
        order = np.argsort(key, kind="stable")
        keys, starts = np.unique(key[order], return_index=True)
        ends = list(starts[1:]) + [len(order)]
        for k, s, e in zip(keys, starts, ends):
            tri_ids = self.buckets.get(int(k))
            if tri_ids is None:
                continue
            pts = q[order[s:e]]
            out[idx[order[s:e]]] = self._parity(pts, self.tris[tri_ids])
        return out

    @staticmethod
    def _parity(pts, tris):
        a, b, c = tris[:, 0], tris[:, 1], tris[:, 2]
        px, py = pts[:, 0][:, None], pts[:, 1][:, None]
        d = (b[:, 1] - c[:, 1]) * (a[:, 0] - c[:, 0]) + (c[:, 0] - b[:, 0]) * (a[:, 1] - c[:, 1])
        ok = np.abs(d) > 1e-18
        d = np.where(ok, d, 1.0)
        l1 = ((b[:, 1] - c[:, 1]) * (px - c[:, 0]) + (c[:, 0] - b[:, 0]) * (py - c[:, 1])) / d
        l2 = ((c[:, 1] - a[:, 1]) * (px - c[:, 0]) + (a[:, 0] - c[:, 0]) * (py - c[:, 1])) / d
        l3 = 1.0 - l1 - l2
        hit = ok & (l1 >= 0) & (l2 >= 0) & (l3 >= 0)
        z = l1 * a[:, 2] + l2 * b[:, 2] + l3 * c[:, 2]
        hit &= z > pts[:, 2][:, None]
        return np.count_nonzero(hit, axis=1) % 2 == 1


class MeshSet:
    """Union of several mesh solids (the parts of one result)."""

    def __init__(self, solids):
        self.parts = [MeshSolid(t) for t in solids if len(t)]
        self.tris = np.concatenate([t for t in solids if len(t)]) if self.parts else np.zeros((0, 3, 3))

    def contains(self, p):
        out = np.zeros(len(p), bool)
        for part in self.parts:
            out |= part.contains(p)
        return out

    def bbox(self):
        if not self.parts:
            return None
        return (np.min([m.lo for m in self.parts], axis=0), np.max([m.hi for m in self.parts], axis=0))

    def distance(self, p, cap):
        """Distance from each point to the mesh, saturated at `cap`."""
        tris = self.tris
        tlo, thi = tris.min(axis=1), tris.max(axis=1)
        out = np.full(len(p), cap)
        for i, x in enumerate(p):
            near = np.all((tlo - cap <= x) & (thi + cap >= x), axis=1)
            if near.any():
                out[i] = min(cap, float(np.min(point_triangle_distance(x, tris[near]))))
        return out


def point_triangle_distance(p, tris):
    """Distance from one point to each triangle (Ericson, closest point)."""
    a, b, c = tris[:, 0], tris[:, 1], tris[:, 2]
    ab, ac, ap = b - a, c - a, p - a
    d1, d2 = np.einsum("ij,ij->i", ab, ap), np.einsum("ij,ij->i", ac, ap)
    bp = p - b
    d3, d4 = np.einsum("ij,ij->i", ab, bp), np.einsum("ij,ij->i", ac, bp)
    cp = p - c
    d5, d6 = np.einsum("ij,ij->i", ab, cp), np.einsum("ij,ij->i", ac, cp)
    va = d3 * d6 - d5 * d4
    vb = d5 * d2 - d1 * d6
    vc = d1 * d4 - d3 * d2
    with np.errstate(divide="ignore", invalid="ignore"):
        denom = va + vb + vc
        v = np.where(denom != 0, vb / denom, 0.0)
        w = np.where(denom != 0, vc / denom, 0.0)
    closest = a + ab * v[:, None] + ac * w[:, None]
    # vertex and edge regions
    reg_a = (d1 <= 0) & (d2 <= 0)
    reg_b = (d3 >= 0) & (d4 <= d3)
    reg_c = (d6 >= 0) & (d5 <= d6)
    with np.errstate(divide="ignore", invalid="ignore"):
        t_ab = np.where(d1 - d3 != 0, d1 / (d1 - d3), 0.0)
        t_ac = np.where(d2 - d6 != 0, d2 / (d2 - d6), 0.0)
        t_bc = np.where((d4 - d3) + (d5 - d6) != 0, (d4 - d3) / ((d4 - d3) + (d5 - d6)), 0.0)
    reg_ab = (vc <= 0) & (d1 >= 0) & (d3 <= 0)
    reg_ac = (vb <= 0) & (d2 >= 0) & (d6 <= 0)
    reg_bc = (va <= 0) & ((d4 - d3) >= 0) & ((d5 - d6) >= 0)
    closest = np.where(reg_bc[:, None], b + (c - b) * t_bc[:, None], closest)
    closest = np.where(reg_ac[:, None], a + ac * t_ac[:, None], closest)
    closest = np.where(reg_ab[:, None], a + ab * t_ab[:, None], closest)
    closest = np.where(reg_c[:, None], c, closest)
    closest = np.where(reg_b[:, None], b, closest)
    closest = np.where(reg_a[:, None], a, closest)
    return np.linalg.norm(closest - p, axis=1)
