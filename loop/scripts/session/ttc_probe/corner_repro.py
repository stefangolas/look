import json, sys
sys.path.insert(0, r"C:\Users\stefa\look\loop\slots\10\wt\corpus\ttc")
import door
door.ENGINE = "truck"; door._REALIZE = True
bd = door.install_truck_alias()
A = (bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)
def base(): return bd.Box(80, 50, 8, align=A)
def back(): return bd.Pos(0, 21, 8) * bd.Box(80, 8, 50, align=A)
def gusset(x0):
    face = bd.Plane.YZ * bd.Polygon((17.0, 8.0), (-13.0, 8.0), (17.0, 38.0))
    return bd.Pos(x0, 0, 0) * bd.extrude(face, 8.0)
def box_in_corner(): return bd.Pos(0, 12, 8) * bd.Box(8, 10, 10, align=A)
cases = {
    "L": lambda: base() + back(),
    "L+gusset": lambda: (base() + back()) + gusset(-24),
    "base+gusset": lambda: base() + gusset(-24),
    "back+gusset": lambda: back() + gusset(-24),
    "L+cornerbox": lambda: (base() + back()) + box_in_corner(),
    "base+cornerbox": lambda: base() + box_in_corner(),
}
for name, make in cases.items():
    try:
        f = json.loads(door._T123D.bd_realize_facts(json.dumps(make()._node())))
        print(name, "OK", round(f["volume"], 4))
    except Exception as e:
        print(name, "ERR", str(e)[:160])
