import re, pathlib, json

SRC = pathlib.Path(r"C:\Users\stefa\look\truck123d\src\bd_bridge.rs")
lines = SRC.read_text(encoding="utf-8", errors="replace").splitlines()

top_start = re.compile(r"^(?:pub(?:\([^)]*\))?\s+)?(?:struct|enum|trait|fn|type|const|static|mod|impl)\s+([A-Za-z_][A-Za-z0-9_]*)?")
blocks = []
i, n = 0, len(lines)
while i < n:
    m = top_start.match(lines[i])
    if m:
        name = m.group(1) or "<impl>"
        depth, j, body, started = 0, i, [], False
        while j < n:
            line = lines[j]
            body.append(line)
            depth += line.count("{") - line.count("}")
            if "{" in line: started = True
            if started and depth <= 0: break
            j += 1
        blocks.append((i, name, "\n".join(body)))
        i = j + 1
    else:
        i += 1

top_names = {}
for (start, name, text) in blocks:
    top_names[name] = (start, text)
    if name == "membership":
        for inm in re.findall(r"^(?:pub(?:\([^)]*\))?\s+)?(?:struct|enum|trait|fn|type|const|static)\s+([A-Za-z_][A-Za-z0-9_]*)", text, re.M):
            top_names[f"membership::{inm}"] = (start, text)

# reference graph: block -> set of blocks it mentions (one pass per block)
by_base = {}
for name in top_names:
    by_base.setdefault(name.split("::")[-1], set()).add(name)

graph = {}
for name, (start, text) in top_names.items():
    refs = set()
    for base, cands in by_base.items():
        if base == name.split("::")[-1]:
            continue
        if re.search(rf"\b{base}\b", text):
            refs |= cands
    graph[name] = refs

census = json.loads(pathlib.Path(r"C:\Users\stefa\AppData\Local\Temp\opencode\bd_use_census.json").read_text())
TESTS = pathlib.Path(r"C:\Users\stefa\look\truck123d\tests")

total_now = total_after = 0
print("harness                               refs   closure_lines   vs 25815")
for fname, items in sorted(census["detail"].items()):
    t = (TESTS / fname).read_text(encoding="utf-8", errors="replace")
    if '#[path' not in t or '../src/bd_bridge.rs' not in t:
        continue
    seeds = set()
    for s in items:
        if s == "tests": seeds.add("tests")
        elif s in top_names: seeds.add(s)
        elif f"membership::{s}" in top_names: seeds.add("membership")
    cl, stack = set(seeds), list(seeds)
    while stack:
        cur = stack.pop()
        for nxt in graph.get(cur, ()):
            if nxt not in cl:
                cl.add(nxt); stack.append(nxt)
    covered = sum(top_names[c][1].count("\n") + 1 for c in cl)
    total_now += 25815
    total_after += covered
    print(f"{fname:36s} {len(items):4d}   {covered:7d}       {100*covered/25815:4.0f}%")
print(f"\nTOTAL compile coupling: now ~{total_now} -> after split ~{total_after} lines ({100*(1-total_after/total_now):.0f}% cut)")
