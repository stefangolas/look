"""Flush box-on-box union (dfm tray) through door's realize path."""
import json
import sys

sys.path.insert(0, r"C:\Users\stefa\look\loop\slots\10\wt\corpus\ttc")
import door  # noqa: E402

door.ENGINE = "truck"
door._REALIZE = True
bd = door.install_truck_alias()


def box(x, y, z, at=(0, 0, 0)):
    return bd.Pos(*at) * bd.Box(x, y, z, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))


cases = {
    "base+wall": lambda: box(80, 60, 3) + box(0.8, 60, 22, (39.6, 0, 3)),
    "base+wall_inset_y": lambda: box(80, 60, 3) + box(0.8, 50, 22, (39.6, 0, 3)),
    "base+wall_inset_x": lambda: box(80, 60, 3) + box(0.8, 60, 22, (30, 0, 3)),
    "base+wall_both_inset": lambda: box(80, 60, 3) + box(0.8, 50, 22, (30, 0, 3)),
}
for name, make in cases.items():
    try:
        shape = make()
        facts = json.loads(door._T123D.bd_realize_facts(json.dumps(shape._node())))
        print(name, "OK", facts["volume"])
    except Exception as exc:  # noqa: BLE001
        print(name, "ERR", str(exc))
