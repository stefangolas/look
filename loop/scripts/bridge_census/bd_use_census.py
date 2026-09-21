import re, json, collections, pathlib

TESTS = pathlib.Path(r"C:\Users\stefa\look\truck123d\tests")
BRIDGE = pathlib.Path(r"C:\Users\stefa\look\truck123d\src\bd_bridge.rs")

files = sorted({p.name for p in TESTS.glob("*.rs") if "bd_bridge" in p.read_text(encoding="utf-8", errors="replace")})

ref_re = re.compile(r"bd_bridge\s*::\s*([A-Za-z_][A-Za-z0-9_]*)")
use_re = re.compile(r"use\s+bd_bridge\s*::\s*\{([^}]*)\}", re.S)
use_single_re = re.compile(r"use\s+bd_bridge\s*::\s*([A-Za-z_][A-Za-z0-9_]*)\s*;")

item_files = collections.defaultdict(set)
detail = {}
for name in files:
    text = (TESTS / name).read_text(encoding="utf-8", errors="replace")
    items = set(ref_re.findall(text))
    for block in use_re.findall(text):
        for part in block.split(","):
            part = part.strip()
            if not part:
                continue
            part = re.sub(r"\s+as\s+\w+$", "", part).strip()
            items.add(part.split("::")[0])
    items |= set(use_single_re.findall(text))
    detail[name] = sorted(items)
    for it in items:
        item_files[it].add(name)

# what bd_bridge defines at top level (pub or not)
src = BRIDGE.read_text(encoding="utf-8", errors="replace")
def_re = re.compile(r"^(?:pub(?:\([^)]*\))?\s+)?(?:struct|enum|trait|fn|type|const|static|mod)\s+([A-Za-z_][A-Za-z0-9_]*)", re.M)
defined = set(def_re.findall(src))

print(f"harnesses: {len(files)}")
print(f"distinct referenced items: {len(item_files)}")
print(f"of which defined in bd_bridge: {len(set(item_files) & defined)}")
print(f"NOT found as top-level defs (submodule paths/aliases): {sorted(set(item_files) - defined)[:20]}")
print()
print("== items by harness coverage ==")
for it, fs in sorted(item_files.items(), key=lambda kv: (-len(kv[1]), kv[0])):
    print(f"{len(fs):3d}  {it}")
print()
print("== per-harness reference counts ==")
for name in files:
    print(f"{len(detail[name]):4d}  {name}")
json.dump({"files": files, "detail": detail}, open(r"C:\Users\stefa\AppData\Local\Temp\opencode\bd_use_census.json", "w"), indent=1)
