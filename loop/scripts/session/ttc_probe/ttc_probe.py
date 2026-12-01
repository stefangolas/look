"""Probe one upstream text-to-cad part through door (realize path).

usage: python ttc_probe.py <door_dir> <part_py> -> one JSON line on stdout
"""
import importlib.util
import json
import os
import sys
import time
import types
import traceback

door_dir, part_py = sys.argv[1], sys.argv[2]
sys.path.insert(0, door_dir)
import door  # noqa: E402

door.ENGINE = "truck"
door._REALIZE = True
bd = door.install_truck_alias()
sys.modules["build123d"] = bd


def _deco(*a, **k):
    if len(a) == 1 and callable(a[0]) and not k:
        return a[0]
    return lambda fn: fn


class _Any:
    def __init__(self, *a, **k):
        pass

    def __getattr__(self, name):
        return _Any()

    def __call__(self, *a, **k):
        if len(a) == 1 and callable(a[0]) and not k:
            return a[0]
        return _Any()

    def __iter__(self):
        return iter(())


import importlib.abc
import importlib.machinery

_STUB_ROOTS = ("cad", "bd_materials", "threejs_materials")


class _StubFinder(importlib.abc.MetaPathFinder, importlib.abc.Loader):
    def find_spec(self, name, path, target=None):
        if name.split(".")[0] in _STUB_ROOTS and name not in sys.modules:
            return importlib.machinery.ModuleSpec(name, self, is_package=True)
        return None

    def create_module(self, spec):
        m = types.ModuleType(spec.name)
        m.__path__ = []
        m.__getattr__ = lambda attr: _deco if attr in ("model", "memo") else _Any()
        return m

    def exec_module(self, module):
        pass


sys.meta_path.insert(0, _StubFinder())

src = os.path.dirname(os.path.abspath(part_py))
sys.path.insert(0, src)
stem = os.path.splitext(os.path.basename(part_py))[0]
row = {"part": os.path.relpath(part_py, os.path.dirname(os.path.dirname(src))), "ok": False}
t0 = time.time()
try:
    spec = importlib.util.spec_from_file_location(stem, part_py)
    mod = importlib.util.module_from_spec(spec)
    sys.modules[stem] = mod
    spec.loader.exec_module(mod)
    fn = getattr(mod, stem, None)
    if fn is None:
        fns = [v for k, v in vars(mod).items()
               if callable(v) and getattr(v, "__module__", None) == stem and not k.startswith("_")]
        fn = fns[-1]
    shape = fn()
    row["build_s"] = round(time.time() - t0, 2)
    node = shape._node()
    facts = json.loads(door._T123D.bd_realize_facts(json.dumps(node)))
    row.update(ok=True, volume=facts.get("volume"), faces=facts.get("faces"),
               valid=facts.get("valid"), members=facts.get("member_count"))
except BaseException as exc:  # noqa: BLE001
    tb = traceback.extract_tb(exc.__traceback__)
    site = next((f"{os.path.basename(f.filename)}:{f.lineno}" for f in reversed(tb)
                 if not f.filename.endswith("door.py")), "")
    row["error"] = f"{type(exc).__name__}: {str(exc)[:240]}"
    row["site"] = site
row["seconds"] = round(time.time() - t0, 2)
print(json.dumps(row))
