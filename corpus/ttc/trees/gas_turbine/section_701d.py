"""Make a longitudinal display section of an engine GLB in the display frame."""
import argparse

import numpy as np
import trimesh
from trimesh.visual import TextureVisuals
from trimesh.visual.material import PBRMaterial


def section_scene(scene):
    # Offset slightly from the shaft centre to avoid coincident symmetry faces.
    origin = (0, -0.137, 0)
    normal = (0, 1, 0)
    result = trimesh.Scene()
    cut_material = PBRMaterial(baseColorFactor=[182, 98, 56, 255],
                               metallicFactor=0.28, roughnessFactor=0.63)
    retained = {}
    for name in scene.graph.nodes_geometry:
        matrix, key = scene.graph[name]
        source = scene.geometry[key]
        y = source.vertices @ matrix[1, :3] + matrix[1, 3]
        if y.max() <= origin[1]:
            continue
        if y.min() >= origin[1]:
            if key in retained:
                result.graph.update(frame_to=name, matrix=matrix, geometry=retained[key])
            else:
                result.add_geometry(source, geom_name=key, node_name=name, transform=matrix)
                retained[key] = result.graph[name][1]
            continue
        mesh = source.copy()
        mesh.apply_transform(matrix)
        material = mesh.visual.material
        mesh.visual = trimesh.visual.ColorVisuals()
        mesh.merge_vertices()
        section = mesh.section(normal, origin)
        if section is not None:
            planar, back = section.to_2D()
            caps = []
            for polygon in planar.polygons_full:
                xy, faces = trimesh.creation.triangulate_polygon(polygon, engine="earcut")
                cap = trimesh.Trimesh(vertices=np.column_stack([xy, np.zeros(len(xy))]),
                                      faces=faces, process=False)
                if not np.isclose(cap.area, polygon.area, rtol=1e-5):
                    raise ValueError(f"Section area mismatch for {name}")
                cap.apply_transform(back)
                if cap.face_normals[:, 1].sum() > 0:
                    cap.invert()
                caps.append(cap)
            if caps:
                cap = trimesh.util.concatenate(caps)
                cap.visual = TextureVisuals(material=cut_material)
                result.add_geometry(cap, geom_name=f"{name} section", node_name=f"{name} section")
        mesh = mesh.slice_plane(origin, normal)
        mesh.visual = TextureVisuals(material=material)
        result.add_geometry(mesh, geom_name=name, node_name=name)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("engine_glb")
    parser.add_argument("output_glb")
    args = parser.parse_args()
    source = trimesh.load_scene(args.engine_glb, process=False)
    section_scene(source).export(args.output_glb)
