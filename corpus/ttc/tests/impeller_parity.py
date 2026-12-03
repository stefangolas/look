"""Cross-engine check on the production example's first suction-side root."""
import json
import math
from pathlib import Path
import struct
import sys

TTC = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(TTC))
import door  # noqa: E402


def root_coupon(bd, request):
    result = bd.variable_fillet(**request)
    wires = []
    for s in result["sections"]:
        angle = s["angle"] / 2
        middle = tuple(
            c + s["circle_radius"] * (a * math.cos(angle) + b * math.sin(angle))
            for c, a, b in zip(s["circle_center"], s["e0"], s["e1"])
        )
        a, b = map(tuple, s["contacts"])
        wires.append(bd.Wire([bd.ThreePointArc(a, middle, b), bd.Edge.make_line(b, a)]))
    part = bd.Solid.make_loft(wires, ruled=True)
    part.label = "Impeller suction-side root coupon"
    part.color = bd.Color(0.78, 0.48, 0.22)
    return part, result


def run(path):
    request = json.loads(
        (TTC.parents[1] / "truck123d/tests/fixtures/impeller_root.json").read_text()
    )
    door.install_cadgen_alias()
    from cadgen import build123d as occ

    reference, ref = root_coupon(occ, request)
    assert reference.is_valid and reference.volume > 0
    end = ref["sections"][-1]
    x, y, z = end["center"]
    third = dict(
        kind="plane",
        origin=[x - end["state"][4], 0, 0],
        normal=[1, 0, 0],
        u_axis=[0, 1, 0],
        v_axis=[0, 0, 1],
    )
    corner = dict(support=third, sign=1, uv=[y, z], at_end=True)
    ref_corner = occ.variable_fillet(**request, corner=corner)["corner"]

    def duct(bd):
        p = [(1, 1, 0), (-1, 1, 0), (-1, -1, 0), (1, -1, 0)]
        face = bd.Face(bd.Wire.make_polygon(p))
        rails = [[(a, b, 0), (a * 1.5, b, 2), (a, b, 4)] for a, b, _ in p]
        return bd.loft(face, rails=rails, centerline=[(0, 0, 0), (0, 0, 2), (0, 0, 4)])

    occ_duct = duct(occ)
    assert abs(occ_duct.volume - 20) < 1e-8
    truck = door.install_truck_alias()
    part, got = root_coupon(truck, request)
    truck_duct = duct(truck)
    facts = json.loads(door._T123D.bd_realize_facts(json.dumps(truck_duct._node())))
    assert facts["valid"] and abs(facts["volume"] - occ_duct.volume) < 1e-8
    coupon = json.loads(door._T123D.bd_realize_facts(json.dumps(part._node())))
    # Truck chords the circular rims. Measure the resulting solid as well as the contacts.
    assert coupon["valid"] and abs(coupon["volume"] / reference.volume - 1) < 0.002
    truck_corner = truck.variable_fillet(**request, corner=corner)["corner"]
    assert math.dist(ref_corner["center"], truck_corner["center"]) < 1e-8
    for a, b in zip(ref_corner["contacts"], truck_corner["contacts"], strict=True):
        assert math.dist(a, b) < 1e-8
    for a, b in zip(got["sections"], ref["sections"], strict=True):
        for i in (0, 1):
            assert math.dist(a["contacts"][i], b["contacts"][i]) < 1e-8
        assert math.dist(a["circle_center"], b["circle_center"]) < 1e-7
    info = json.loads(
        door._T123D.bd_realize_glb(json.dumps(part._node()), str(path))
    )
    raw = path.read_bytes()
    size, kind = struct.unpack_from("<I4s", raw, 12)
    assert kind == b"JSON"
    gltf = json.loads(raw[20 : 20 + size])
    primitive = gltf["meshes"][0]["primitives"][0]
    normals = gltf["accessors"][primitive["attributes"]["NORMAL"]]
    assert (
        normals["count"]
        == gltf["accessors"][primitive["attributes"]["POSITION"]]["count"]
    )
    start = 28 + size + gltf["bufferViews"][normals["bufferView"]]["byteOffset"]
    for vector in struct.iter_unpack("<3f", raw[start : start + normals["count"] * 12]):
        assert abs(math.hypot(*vector) - 1) < 1e-5
    material = gltf["materials"][primitive["material"]]
    color = material["pbrMetallicRoughness"]["baseColorFactor"]
    linear = [((v + 0.055) / 1.055) ** 2.4 for v in (0.78, 0.48, 0.22)]
    assert max(abs(c - e) for c, e in zip(color, linear)) < 0.005, color
    assert info["parts"] == 1 and info["triangles"] > 0
    print(
        json.dumps(
            {
                **info,
                "stations": len(got["sections"]),
                "baseColorFactor": color,
                "occt_volume": reference.volume,
                "guided_duct_facts": facts,
            }
        )
    )


if __name__ == "__main__":
    run(Path(sys.argv[1]))
