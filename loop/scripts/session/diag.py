"""Query a decision log written by LOOK_DIAG (one JSON record per line).

usage:
  python diag.py summary LOG            records per stage/rule/outcome; refusal cells
  python diag.py id LOG ID [ID ...]     every record naming ID, in order
                                        (ID: full hex, or short hex for a seed: 0x1b9)
  python diag.py refusal LOG [N]        each refusal cell (R3 unpaired, R6 bad edge,
                                        R6 repair merges) with its ids' histories
  python diag.py bins LOG [RULE]        gap histogram per rule x outcome, in units of
                                        scale (1 + max |coordinate|)
  python diag.py time LOG [N]           wall time of timed records (phases, stages,
                                        per-edge work): totals per rule and label,
                                        and the N most expensive single records

With mem.py: `python mem.py EXE MEMBER LOOK_DIAG=1` writes
work/<member>.<exe>.diag.jsonl and prints its path.

Bins (per unit of scale; fixed, so runs compare):
  exact <= 1e-9 < solver <= 1e-7 < snapped <= 1e-6 (the band) < near <= 1e-4
  < far; `none` when the record has no gap or no point.
"""
import json
import sys
from collections import Counter, defaultdict

BINS = [("exact", 1e-9), ("solver", 1e-7), ("snapped", 1e-6), ("near", 1e-4)]


def load(path):
    out = []
    with open(path, encoding="utf-8", errors="replace") as f:
        for line in f:
            line = line.strip()
            if line:
                try:
                    out.append(json.loads(line))
                except json.JSONDecodeError:
                    pass
    return out


def norm_id(text):
    v = int(text, 16) if text.lower().startswith("0x") else int(text)
    if v < 0x2000_0000_0000_0000:  # a short number names a seed
        v |= 0x4000_0000_0000_0000
    return f"{v:#x}"


def bin_of(r):
    if r.get("gap") is None or not r.get("scale"):
        return "none"
    x = r["gap"] / r["scale"]
    for name, top in BINS:
        if x <= top:
            return name
    return "far"


def fmt(r):
    parts = [f"#{r['seq']}", f"{r['stage']}.{r['rule']}"]
    if r.get("outcome"):
        parts.append(r["outcome"])
    if r.get("names"):
        parts.append("[" + ", ".join(r["names"]) + "]")
    if r.get("edge"):
        e = r["edge"]
        parts.append(f"edge {e[0]}:{e[1]}-{e[2]}")
    if r.get("face"):
        parts.append(f"face {r['face'][0]}:{r['face'][1]}")
    if r.get("gap") is not None:
        allow = r.get("allow")
        parts.append(f"gap {r['gap']:.3e}" + (f" vs {r.get('allow_name')} {allow:.1e}" if allow is not None else ""))
        parts.append(f"({bin_of(r)})")
    if r.get("text"):
        parts.append("- " + r["text"])
    return " ".join(parts)


def summary(recs):
    c = Counter((r["stage"], r["rule"], r.get("outcome", "")) for r in recs)
    print(f"{len(recs)} records")
    for (stage, rule, outcome), n in sorted(c.items()):
        print(f"  {n:7d}  {stage}.{rule} {outcome}")
    refusals = [r for r in recs if r["stage"] in ("R3", "R6")]
    if refusals:
        print(f"\n{len(refusals)} refusal/repair records; `diag.py refusal LOG` for histories")


def history(recs, wanted):
    for r in recs:
        if wanted & set(r.get("ids", [])):
            print("  " + fmt(r))


def refusal(recs, limit):
    cells = [r for r in recs if r["stage"] in ("R3", "R6")]
    if not cells:
        print("no refusal cells or repairs recorded")
        return
    for r in cells[:limit]:
        print(fmt(r))
        for i, name in zip(r.get("ids", []), r.get("names", [])):
            print(f"  -- {name} ({i})")
            for h in recs:
                if h is not r and i in h.get("ids", []) and h["stage"] not in ("R3", "R6"):
                    print("     " + fmt(h))
        print()
    if len(cells) > limit:
        print(f"... {len(cells) - limit} more (pass N)")


def bins(recs, rule):
    table = defaultdict(Counter)
    for r in recs:
        if rule and r["rule"] != rule:
            continue
        table[(f"{r['stage']}.{r['rule']}", r.get("outcome", ""))][bin_of(r)] += 1
    cols = [b for b, _ in BINS] + ["far", "none"]
    print(f"{'rule':40s} {'outcome':24s} " + " ".join(f"{c:>8s}" for c in cols))
    for (name, outcome), counts in sorted(table.items()):
        print(f"{name:40s} {outcome:24s} " + " ".join(f"{counts.get(c, 0):8d}" for c in cols))


def time_report(recs, limit):
    timed = [r for r in recs if r.get("ms") is not None]
    if not timed:
        print("no timed records (run with LOOK_DIAG and the timed phases)")
        return
    groups = defaultdict(lambda: [0.0, 0, 0.0])
    for r in timed:
        label = r.get("text", "").split(" ")[0] if r["rule"] in ("stage", "table", "edge_lists") else ""
        key = f"{r['stage']}.{r['rule']}" + (f" {label}" if label else "")
        g = groups[key]
        g[0] += r["ms"]
        g[1] += 1
        g[2] = max(g[2], r["ms"])
    print(f"{'phase':52s} {'total s':>9s} {'count':>7s} {'max ms':>9s}")
    for key, (total, count, worst) in sorted(groups.items(), key=lambda kv: -kv[1][0]):
        print(f"{key:52s} {total / 1e3:9.2f} {count:7d} {worst:9.1f}")
    print()
    print(f"{limit} most expensive single records:")
    for r in sorted(timed, key=lambda r: -r["ms"])[:limit]:
        print(f"  {r['ms']:9.1f} ms  " + fmt(r))


def main(argv):
    if len(argv) < 3:
        print(__doc__)
        return 2
    cmd, path = argv[1], argv[2]
    recs = load(path)
    if cmd == "summary":
        summary(recs)
    elif cmd == "id":
        history(recs, {norm_id(x) for x in argv[3:]})
    elif cmd == "refusal":
        refusal(recs, int(argv[3]) if len(argv) > 3 else 20)
    elif cmd == "time":
        time_report(recs, int(argv[3]) if len(argv) > 3 else 15)
    elif cmd == "bins":
        bins(recs, argv[3] if len(argv) > 3 else None)
    else:
        print(__doc__)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
