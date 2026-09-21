import re, pathlib, collections, json

SRC = pathlib.Path(r"C:\Users\stefa\look\truck123d\src\bd_bridge.rs")
lines = SRC.read_text(encoding="utf-8", errors="replace").splitlines()

# --- parse top-level blocks with brace depth tracking ---
top_start = re.compile(r"^(?:pub(?:\([^)]*\))?\s+)?(?:struct|enum|trait|fn|type|const|static|mod|impl)\s+([A-Za-z_][A-Za-z0-9_]*)?")
blocks = []  # (start_line_0based, name, kind, text)
i, n = 0, len(lines)
while i < n:
    m = top_start.match(lines[i])
    if m:
        kind = lines[i].split()[0].lstrip("pub()").strip() or "impl"
        name = m.group(1) or ""
        depth, j, body = 0, i, []
        started = False
        while j < n:
            line = lines[j]
            body.append(line)
            depth += line.count("{") - line.count("}")
            if "{" in line:
                started = True
            if started and depth <= 0:
                break
            if not started and ";" in line and kind in ("type", "const", "static", "use"):
                break
            j += 1
        blocks.append((i, name or f"<anon {kind}>", kind, "\n".join(body)))
        i = j + 1
    else:
        i += 1

print(f"top-level blocks: {len(blocks)}")

# --- symbol table: names defined in the bridge (top level + inside inline mods) ---
top_names = {}
for (start, name, kind, text) in blocks:
    top_names[name] = (start, kind, text)
    if kind == "mod":
        inner = re.findall(r"^(?:pub(?:\([^)]*\))?\s+)?(?:struct|enum|trait|fn|type|const|static)\s+([A-Za-z_][A-Za-z0-9_]*)", text, re.M)
        for inm in inner:
            top_names[f"{name}::{inm}"] = (start, f"mod-item", text)
# also impl blocks belong to their type
impl_re = re.compile(r"^impl(?:<[^>]*>)?\s+(?:&?\w+\s+for\s+)?([A-Za-z_][A-Za-z0-9_]*)")
for (start, name, kind, text) in blocks:
    if kind == "impl" or lines[start].startswith("impl"):
        m = impl_re.match(lines[start])
        if m and m.group(1) in top_names:
            top_names[m.group(1)] = (top_names[m.group(1)][0], "type+impls", top_names[m.group(1)][2] + "\n" + text)

word_re = {name: re.compile(rf"\b{re.escape(name.split('::')[-1])}\b") for name in top_names}

# --- closure from the 20 census seeds ---
census = json.loads(pathlib.Path(r"C:\Users\stefa\AppData\Local\Temp\opencode\bd_use_census.json").read_text())
seeds = set()
for items in census["detail"].values():
    seeds |= set(items)
seeds.discard("tests")
seeds = {s for s in seeds if s in top_names or f"membership::{s}" in top_names}
seed_resolved = set()
for s in seeds:
    if s in top_names:
        seed_resolved.add(s)
    elif f"membership::{s}" in top_names:
        seed_resolved.add("membership")  # item inside the mod -> pull the mod
print(f"resolved seeds: {sorted(seed_resolved)}")

closure = set(seed_resolved)
changed = True
while changed:
    changed = False
    for name in list(closure):
        text = top_names[name][2]
        for other in top_names:
            base = other.split("::")[-1]
            if other in closure or base in ("Member", "T"):
                continue
            if base != name.split("::")[-1] and word_re[other].search(text):
                closure.add(other)
                changed = True

# --- size accounting ---
closure_blocks = {}
for name in closure:
    s, kind, text = top_names[name]
    closure_blocks.setdefault(s, []).append(name)
total_lines = sum(text.count("\n") + 1 for name in closure for text in [top_names[name][2]])
# dedupe overlapping blocks (type+impls concatenated same start)
seen_starts = {}
for name in closure:
    s = top_names[name][0]
    seen_starts[s] = True
# count actual file lines covered by closure blocks (by span)
covered = 0
for (start, name, kind, text) in blocks:
    if name in closure or any(f"membership::{name}" == c for c in closure):
        covered += text.count("\n") + 1
print(f"closure size: {len(closure)} items, ~{covered} lines of {len(lines)} ({100*covered/len(lines):.0f}%)")
print()
print("== biggest closure blocks ==")
rows = []
for (start, name, kind, text) in blocks:
    if name in closure:
        rows.append((text.count("\n") + 1, name, kind, start + 1))
for ln, name, kind, start in sorted(rows, reverse=True)[:25]:
    print(f"{start:6d}  {ln:6d} ln  {kind:8s} {name}")
