"""Build an LM2500 entry on the OCC engine and write a named, coloured GLB.

usage: python export_lm2500.py ENTRY OUT.glb [--deflection MM] [--angular RAD] [--step OUT.step]
Run from the repository root with corpus/ttc on PYTHONPATH.
"""
import argparse
import json
import sys
import time
from pathlib import Path

import numpy as np
import trimesh
from trimesh.visual.material import PBRMaterial

from OCP.BRep import BRep_Tool
from OCP.BRepBuilderAPI import BRepBuilderAPI_Copy
from OCP.BRepLib import BRepLib_ToolTriangulatedShape
from OCP.BRepMesh import BRepMesh_IncrementalMesh
from OCP.TopAbs import TopAbs_FACE, TopAbs_REVERSED
from OCP.TopExp import TopExp_Explorer
from OCP.TopLoc import TopLoc_Location
from OCP.TopoDS import TopoDS

import door


class MeshFailure(Exception):
    pass


def mesh_of(part, deflection, angular, meshed_per_face):
    """Triangulate every B-rep face with OCC and keep its exact surface normal
    at each vertex. Faces keep their own vertices, so edges between faces stay
    sharp while curved faces shade as the surface they approximate."""
    shape = part.wrapped
    BRepMesh_IncrementalMesh(shape, deflection, False, angular, True)
    points, normals, triangles, bad = [], [], [], []
    explorer = TopExp_Explorer(shape, TopAbs_FACE)
    index = 0
    while explorer.More():
        face = TopoDS.Face_s(explorer.Current())
        explorer.Next()
        location = TopLoc_Location()
        poly = BRep_Tool.Triangulation_s(face, location)
        if poly is None:
            face = TopoDS.Face_s(BRepBuilderAPI_Copy(face).Shape())
            BRepMesh_IncrementalMesh(face, deflection, False, angular, True)
            location = TopLoc_Location()
            poly = BRep_Tool.Triangulation_s(face, location)
            meshed_per_face.add(part.label)
        if poly is None:
            bad.append(index)
            index += 1
            continue
        index += 1
        if not poly.HasNormals():
            BRepLib_ToolTriangulatedShape.ComputeNormals_s(face, poly)
        trsf = location.Transformation()
        flip = face.Orientation() == TopAbs_REVERSED
        base = len(points)
        for k in range(1, poly.NbNodes() + 1):
            node = poly.Node(k).Transformed(trsf)
            points.append((node.X(), node.Y(), node.Z()))
            n = poly.Normal(k).Transformed(trsf)
            normals.append((-n.X(), -n.Y(), -n.Z()) if flip else (n.X(), n.Y(), n.Z()))
        for k in range(1, poly.NbTriangles() + 1):
            a, b, c = poly.Triangle(k).Get()
            if flip:
                b, c = c, b
            triangles.append((base + a - 1, base + b - 1, base + c - 1))
    if bad:
        raise MeshFailure(f"{part.label}: untriangulated faces {bad[:6]}")
    vertices, faces = points, triangles
    rgb = np.array(tuple(part.color)[:3])
    linear = np.where(rgb <= 0.04045, rgb / 12.92, ((rgb + 0.055) / 1.055) ** 2.4)
    material = PBRMaterial(baseColorFactor=np.r_[linear, 1.0],
                           metallicFactor=0.9, roughnessFactor=0.45)
    return trimesh.Trimesh(vertices=vertices, faces=faces, vertex_normals=normals,
                           visual=trimesh.visual.TextureVisuals(material=material),
                           process=False)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("entry")
    ap.add_argument("glb", type=Path)
    ap.add_argument("--deflection", type=float, default=0.05)
    ap.add_argument("--angular", type=float, default=0.035)
    ap.add_argument("--step", type=Path)
    args = ap.parse_args()
    src = Path(__file__).resolve().parent / "src"
    t0 = time.perf_counter()
    model = door.run_entry(str(src), "assembly_lm2500", args.entry, [])
    t_build = time.perf_counter() - t0
    scene = trimesh.Scene()
    triangles = 0
    stored = 0
    seen = set()
    failures = []
    meshed_per_face = set()
    display = np.array(model.display_matrix, dtype=float)
    for part in model.children:
        name = part.label or "part"
        if name in seen:
            raise ValueError(f"duplicate part name {name}")
        seen.add(name)
        instance = getattr(part, "instance", None)
        if instance is None:
            try:
                mesh = mesh_of(part, args.deflection, args.angular, meshed_per_face)
            except MeshFailure as exc:
                failures.append(str(exc))
                continue
            triangles += len(mesh.faces)
            stored += len(mesh.faces)
            scene.add_geometry(mesh, geom_name=name, node_name=name)
            continue
        # One mesh per row, placed once per copy by its rotation about the axis.
        proto, angles = instance
        proto.color = part.color
        proto.label = name
        try:
            mesh = mesh_of(proto, args.deflection, args.angular, meshed_per_face)
        except MeshFailure as exc:
            failures.append(str(exc))
            continue
        stored += len(mesh.faces)
        for k, angle in enumerate(angles):
            a = np.radians(angle)
            rz = np.array([[np.cos(a), -np.sin(a), 0], [np.sin(a), np.cos(a), 0], [0, 0, 1]])
            matrix = np.eye(4)
            matrix[:3, :3] = display @ rz
            node = f"{name} {k + 1}"
            if k == 0:
                scene.add_geometry(mesh, geom_name=name, node_name=node, transform=matrix)
            else:
                scene.graph.update(frame_to=node, frame_from=scene.graph.base_frame,
                                   matrix=matrix, geometry=name)
            triangles += len(mesh.faces)
    t_mesh = time.perf_counter() - t0 - t_build
    if failures:
        print(json.dumps(dict(entry=args.entry, mesh_failures=failures)))
        return 1
    args.glb.parent.mkdir(parents=True, exist_ok=True)
    scene.export(args.glb)
    if args.step:
        from build123d import export_step
        export_step(model, args.step)
    print(json.dumps(dict(entry=args.entry, parts=len(model.children),
                          triangles=triangles, stored_triangles=stored, build_s=round(t_build, 2),
                          mesh_s=round(t_mesh, 2),
                          invalid=[c.label for c in model.children if not c.is_valid],
                          meshed_per_face=sorted(meshed_per_face),
                          glb=str(args.glb))))


if __name__ == "__main__":
    sys.exit(main())
