import json, math, sys
sys.path.insert(0, r"C:\Users\stefa\look\loop\slots\10\wt\corpus\ttc")
import door
door.ENGINE = "truck"; door._REALIZE = True
bd = door.install_truck_alias()
def vol(face, h=2.0):
    p = bd.extrude(face, h)
    return json.loads(door._T123D.bd_realize_facts(json.dumps(p._node())))["volume"]
cases = [
    ("plain circle 1.5", lambda: bd.Circle(1.5), 2 * math.pi * 1.5 ** 2),
    ("plain rounded rect", lambda: bd.RectangleRounded(4.5, 3.5, 0.75), 2 * ((4.5 * 3.5) - (4 - math.pi) * 0.75 ** 2)),
    ("rect grow round", lambda: bd.offset(bd.Rectangle(4, 3), 0.5), 2 * (12 + 14 * 0.5 + math.pi * 0.25)),
    ("rect grow miter", lambda: bd.offset(bd.Rectangle(4, 3), 0.5, kind=bd.Kind.INTERSECTION), 2 * 5 * 4),
    ("rect shrink", lambda: bd.offset(bd.Rectangle(4, 3), -0.5), 2 * 3 * 2),
    ("rounded rect grow", lambda: bd.offset(bd.RectangleRounded(4, 3, 0.5), 0.25),
        2 * ((4.5 * 3.5) - (4 - math.pi) * 0.75 ** 2)),
    ("circle shrink", lambda: bd.offset(bd.Circle(2.0), -0.5), 2 * math.pi * 1.5 ** 2),
    ("plate with hole grow", lambda: bd.offset(bd.Rectangle(4, 3) - bd.Circle(0.5), 0.25),
        2 * (12 + 14 * 0.25 + math.pi * 0.0625 - math.pi * 0.0625)),
    ("plain plate, hole r.25", lambda: bd.RectangleRounded(4.5, 3.5, 0.25) - bd.Circle(0.25),
        2 * (12 + 14 * 0.25 + math.pi * 0.0625 - math.pi * 0.0625)),
]
for name, make, exact in cases:
    try:
        v = vol(make())
        print(f"{name:22s} {'OK ' if abs(v - exact) <= 1e-6 * exact else 'BAD'} {v:.9f} exact {exact:.9f}")
    except Exception as e:
        print(f"{name:22s} ERR {str(e)[:150]}")
