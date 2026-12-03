import json, math, sys
sys.path.insert(0, r"C:\Users\stefa\look\loop\slots\10\wt\corpus\ttc")
import door
door.ENGINE = "truck"; door._REALIZE = True
bd = door.install_truck_alias()
def vol(shape):
    return json.loads(door._T123D.bd_realize_facts(json.dumps(shape._node())))["volume"]
pts = [(0, 0), (2, 0), (2, .8), (4, .8), (4, 0), (6, 0), (6, 2), (4, 2), (4, 1.2), (2, 1.2), (2, 2), (0, 2)]
dumb = bd.Face(bd.Wire.make_polygon(pts, close=True))
halves = bd.offset(dumb, -0.3)
print("dumbbell faces:", len(halves) if isinstance(halves, list) else 1)
us = math.sqrt(0.05); F = lambda u: u / 2 * math.sqrt(max(0.09 - u * u, 0)) + 0.045 * math.asin(u / 0.3)
half = 1.96 + 0.4 * (0.3 - us) - 2 * (F(0.3) - F(us))
v = vol(bd.extrude(halves, 1.0))
print("dumbbell prisms volume", v, "exact", 2 * half, "rel", abs(v - 2 * half) / (2 * half))
sq = bd.Rectangle(4, 4) - bd.Circle(1.0)
v1 = vol(bd.extrude(bd.offset(sq, 0.5, kind=bd.Kind.INTERSECTION), 1.0))
print("plate miter grow", v1, "exact", 25 - math.pi * 0.25)
