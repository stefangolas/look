import re, pathlib, collections, json, hashlib

BRIDGE = pathlib.Path(r"C:\Users\stefa\look\truck123d\src\bd_bridge.rs")
KERN = pathlib.Path(r"C:\Users\stefa\look\vendor\truck")
MIN_TOK = 40          # ignore tiny fns
JACCARD_T = 0.55      # report threshold

def tokenize(text):
    text = re.sub(r"//[^\n]*", " ", text)
    text = re.sub(r"/\*.*?\*/", " ", text, flags=re.S)
    return re.findall(r"[A-Za-z_][A-Za-z0-9_]*|\d+\.\d+|\d+", text)

def extract_fns(path, rel):
    src = path.read_text(encoding="utf-8", errors="replace")
    out = []
    lines = src.splitlines()
    i = 0
    fn_re = re.compile(r"^(?:pub(?:\([^)]*\))?\s+)?fn\s+([a-z_][a-z0-9_]*)")
    while i < len(lines):
        m = fn_re.match(lines[i])
        if m:
            depth, j, started = 0, i, False
            while j < len(lines):
                depth += lines[j].count("{") - lines[j].count("}")
                if "{" in lines[j]: started = True
                if started and depth <= 0: break
                j += 1
            body = "\n".join(lines[i:j+1])
            toks = tokenize(body)
            if len(toks) >= MIN_TOK:
                out.append((m.group(1), rel, i + 1, len(toks), collections.Counter(toks)))
            i = j + 1
        else:
            i += 1
    return out

bridge_fns = extract_fns(BRIDGE, "bd_bridge.rs")
print(f"bridge fns >= {MIN_TOK} tokens: {len(bridge_fns)}")

kernel_fns = []
for rs in KERN.rglob("*.rs"):
    crate = rs.relative_to(KERN).parts[0]
    kernel_fns.extend((n, f"{crate}/{p}", l, t, c) for (n, p, l, t, c) in extract_fns(rs, f"{crate}/{rs.name}"))
print(f"kernel fns >= {MIN_TOK} tokens: {len(kernel_fns)}")

# inverted index on rare tokens for candidate pruning
index = collections.defaultdict(list)
for idx, (_, _, _, _, c) in enumerate(kernel_fns):
    for tok in c:
        index[tok].append(idx)

tok_df = {t: len(ix) for t, ix in index.items()}
rare = {t for t, df in tok_df.items() if df <= 6}

results = []
for (bn, br, bl, bt, bc) in bridge_fns:
    cand = collections.Counter()
    for tok, cnt in bc.items():
        if tok in rare:
            for ix in index[tok]:
                cand[ix] += cnt
    for ix, overlap in cand.most_common(3):
        (kn, kr, kl, kt, kc) = kernel_fns[ix]
        inter = sum((bc & kc).values())
        union = sum((bc | kc).values())
        jac = inter / union if union else 0
        if jac >= JACCARD_T and bn != kn:
            results.append((round(jac, 2), bn, br, bl, bt, kn, kr, kl, kt))

results.sort(reverse=True)
print(f"\n== renamed/near duplicates (Jaccard >= {JACCARD_T}, name differs) ==")
print(f"{'jac':5s} {'bridge fn':38s} {'@line':>6s} {'toks':>6s}  {'kernel fn':38s} {'@line':>6s}  where")
for jac, bn, br, bl, bt, kn, kr, kl, kt in results[:40]:
    print(f"{jac:5.2f} {bn:38s} {bl:6d} {bt:6d}  {kn:38s} {kl:6d}  {kr}")

# also exact-name pairs with their similarity
print("\n== exact-name pairs, with body similarity ==")
kern_by_name = collections.defaultdict(list)
for (kn, kr, kl, kt, kc) in kernel_fns:
    kern_by_name[kn].append((kr, kl, kt, kc))
for bn, br, bl, bt, bc in bridge_fns:
    for (kr, kl, kt, kc) in kern_by_name.get(bn, ()):
        inter = sum((bc & kc).values()); union = sum((bc | kc).values())
        jac = inter / union if union else 0
        print(f"{bn:40s} jac {jac:.2f}  bridge@{bl} ({bt} tok)  vs {kr}:{kl} ({kt} tok)")

json.dump([r for r in results], open(r"C:\Users\stefa\AppData\Local\Temp\opencode\bd_semantic_dupes.json", "w"), indent=1)
