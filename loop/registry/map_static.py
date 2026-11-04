#!/usr/bin/env python3
"""REP-1: the static map gate.

Runs the landed `loop/assembly/check.py` static level computation over the
realize map and exits nonzero when any built link is below level 2, or when a
map caller/callee symbol does not resolve. Levels are still computed only by
check.py; this tool is the gate, not a second implementation.

Usage: python loop/registry/map_static.py [realize]
"""
import importlib.util
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
CHECK = REPO / "loop" / "assembly" / "check.py"


def load_checker():
    spec = importlib.util.spec_from_file_location("assembly_check", CHECK)
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    spec.loader.exec_module(module)
    return module


def main(argv):
    name = argv[0] if argv else "realize"
    check = load_checker()
    path = REPO / "loop" / "assembly" / f"{name}.yaml"
    if not path.exists():
        print(f"map_static: no map at {path}")
        return 1
    import yaml

    m = yaml.safe_load(path.read_text(encoding="utf-8"))
    index = check.build_index(check.iter_rs_files())
    ok = True
    print(f"map_static: {m.get('pipeline', name)}")
    for link in m.get("links", []):
        if link.get("planned", False):
            continue
        facts = check.compute_link(link, index, None)
        level = facts["level"]
        why = facts.get("why", "")
        mark = "OK"
        if not facts.get("caller_hits", 0):
            mark = "UNRESOLVED-CALLER"
            ok = False
        elif not facts.get("callee_hits", 0):
            mark = "UNRESOLVED-CALLEE"
            ok = False
        elif level < 2:
            mark = "BELOW-LEVEL-2"
            ok = False
        print(f"  {link['id']:<22} level={level} {mark} ({why})")
    if ok:
        print("map_static: every built link is level 2 and every symbol resolves")
    else:
        print("map_static: FAILED")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
