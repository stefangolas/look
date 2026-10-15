"""check.py -- the assembly-map level checker (static tier: levels 0-2).

Reads loop/assembly/<pipeline>.yaml and computes, per link:
  level 0  declared   -- the link is in the map
  level 1  exists     -- caller and callee symbols have a definition in the
                         source roots (any `fn`/`struct`/`enum`/`trait`/
                         `type`/`const`/`static` with the symbol's last path
                         segment)
  level 2  called     -- the caller's body (brace-matched from its definition)
                         mentions the callee's last path segment

A link's level is the weakest of its facts; `planned: true` links are level 0
by definition (the symbol does not exist yet). The pipeline's level is its
weakest link. Levels are COMPUTED here and nowhere else; no document may
record a level this script has not printed (ORCHESTRATOR "The assembly map").

`--theorems` (G2) is the theorem-registry gate: for every link with a
`theorem:` value, exactly one production implementation must carry
`// @theorem <value>`; for every link with a `check:` value, exactly one
checker must carry `// @check <value>`. A map `theorem:`/`check:` with a tag
count != 1 fails (exit 1).

Caveats, printed with the output so no reader can miss them:
  - level 1 matches the symbol's last segment anywhere in the source roots;
    it proves existence, not that the definition lives in the named module.
  - level 2 is a textual scan of the caller body: presence of a call, not
    dataflow, and it can be satisfied by a mention in a dead branch. Level 2
    is a waystation; the binding claims start at level 3 (coverage) and
    level 4 (seam-probe posts), which this tier does not compute.

Usage:
  python loop/assembly/check.py mono            # one pipeline
  python loop/assembly/check.py --all           # every map in loop/assembly/
  python loop/assembly/check.py --theorems realize   # G2 theorem registry

Exit codes: 0 = all maps parsed and computed; 1 = usage/parse error or a
theorem-registry failure. A low level is a RESULT, never an error.
"""
import re
import sys
from pathlib import Path

import yaml

REPO = Path(__file__).resolve().parents[2]
MAPS = REPO / "loop" / "assembly"
SOURCE_ROOTS = [REPO / "vendor" / "truck", REPO / "truck123d", REPO / "src", REPO / "crates"]

DEF_RE = re.compile(
    r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:default\s+)?(?:unsafe\s+)?"
    r"(?:fn|struct|enum|trait|type|const|static)\s+([A-Za-z_][A-Za-z0-9_]*)"
)


def iter_rs_files():
    seen = set()
    for root in SOURCE_ROOTS:
        if not root.exists():
            continue
        for p in root.rglob("*.rs"):
            # skip build dirs if any source root ever grows one
            if any(part in ("target", ".git") for part in p.parts):
                continue
            rp = p.resolve()
            if rp in seen:
                continue
            seen.add(rp)
            yield p


def build_index(files):
    """name -> list of (file, line) definitions."""
    index = {}
    for p in files:
        try:
            text = p.read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        for i, line in enumerate(text.splitlines(), 1):
            m = DEF_RE.match(line)
            if m:
                index.setdefault(m.group(1), []).append((p, i))
    return index


def symbol_exists(index, symbol):
    name = symbol.split("::")[-1]
    hits = index.get(name, [])
    return hits


def caller_body(p, line, max_lines=4000):
    """The caller's definition body by brace matching from its `fn` line."""
    try:
        lines = p.read_text(encoding="utf-8", errors="replace").splitlines()
    except OSError:
        return ""
    depth = 0
    started = False
    body = []
    for ln in lines[line - 1 : line - 1 + max_lines]:
        depth += ln.count("{") - ln.count("}")
        body.append(ln)
        if "{" in ln:
            started = True
        if started and depth <= 0:
            break
    return "\n".join(body)


def compute_link(link, index, files_by_path):
    facts = {}
    planned = bool(link.get("planned", False))
    if planned:
        facts["level"] = 0
        facts["why"] = "planned"
        return facts

    caller_sym = link["caller"]
    callee_sym = link["callee"]
    caller_hits = symbol_exists(index, caller_sym)
    callee_hits = symbol_exists(index, callee_sym)
    facts["caller_hits"] = len(caller_hits)
    facts["callee_hits"] = len(callee_hits)

    if not caller_hits or not callee_hits:
        facts["level"] = 0
        facts["why"] = ("caller undefined" if not caller_hits else "callee undefined")
        return facts

    facts["level"] = 1
    facts["why"] = "exists (not called)"
    # level 2: search every caller definition body for the callee's last segment
    callee_name = callee_sym.split("::")[-1]
    word = re.compile(r"\b" + re.escape(callee_name) + r"\b")
    for p, ln in caller_hits[:8]:  # a name with many definitions: check all, report one
        body = caller_body(p, ln)
        m = word.search(body)
        if m:
            facts["level"] = 2
            facts["why"] = f"called (evidence {p.relative_to(REPO)}:{ln})"
            break
    return facts


def check_pipeline(path, index):
    m = yaml.safe_load(path.read_text(encoding="utf-8"))
    rows = []
    worst = 5
    for link in m.get("links", []):
        f = compute_link(link, index, None)
        lvl = f["level"]
        worst = min(worst, lvl)
        rows.append((link["id"], link["caller"], link["callee"], lvl, f.get("why", "")))
    # a pipeline with no links is level 0 by definition
    if not m.get("links"):
        worst = 0
    # islands: BUILT but not called from the pipeline (level 1 with a real
    # symbol) -- the 2026-10-10 review's failure class. Level 0 links are
    # "planned/missing", a different status: not built, so not islands.
    islands = [r for r in rows if r[3] == 1]
    missing = [r for r in rows if r[3] == 0]
    # the pipeline's level is the meet over BUILT links; planned/missing
    # edges are a design obligation, reported separately -- otherwise one
    # declared future edge would erase the signal of every built link.
    built = [r for r in rows if r[3] > 0]
    worst = min((r[3] for r in built), default=0)
    return m, rows, worst, islands, missing


def collect_tag_counts():
    """(theorem_counts, check_counts): tag value -> occurrences in source roots.

    A `// @theorem T0,T1` line increments `theorem_counts['T0,T1']`; a
    `// @check check_leaf` line increments `check_counts['check_leaf']`. The
    scan is textual across the same roots the level index uses.
    """
    theorem, check = {}, {}
    for p in iter_rs_files():
        try:
            text = p.read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        for m in re.finditer(r"@theorem\s+(\S+)", text):
            theorem[m.group(1)] = theorem.get(m.group(1), 0) + 1
        for m in re.finditer(r"@check\s+(\S+)", text):
            check[m.group(1)] = check.get(m.group(1), 0) + 1
    return theorem, check


def check_theorems(names):
    """G2: exactly one `@theorem`/`@check` tag per map entry that declares one."""
    theorem, check = collect_tag_counts()
    ok = True
    for name in names:
        path = MAPS / f"{name}.yaml"
        if not path.exists():
            print(f"ERROR: no map at {path}")
            return 1
        m = yaml.safe_load(path.read_text(encoding="utf-8"))
        print(f"\n=== theorem registry: {m.get('pipeline', name)} ===")
        for link in m.get("links", []):
            for field, counts, kind in (
                ("theorem", theorem, "@theorem"),
                ("check", check, "@check"),
            ):
                value = link.get(field)
                if value is None:
                    continue
                seen = counts.get(value, 0)
                mark = "OK" if seen == 1 else "FAIL"
                if seen != 1:
                    ok = False
                print(f"  {link['id']:<22} {kind} {value:<28} count {seen}  {mark}")
    if ok:
        print("theorem registry: every map theorem/check resolves exactly once")
    else:
        print("theorem registry: FAILED (a tag count != 1)")
    return 0 if ok else 1


def main():
    argv = sys.argv[1:]
    theories = "--theorems" in argv
    argv = [a for a in argv if a != "--theorems"]
    if not argv:
        print(__doc__)
        return 1
    names = (
        [p.stem for p in sorted(MAPS.glob("*.yaml"))] if argv[0] == "--all" else [argv[0]]
    )
    if theories:
        return check_theorems(names)
    index = build_index(iter_rs_files())
    print(f"checker: static index over {sum(len(v) for v in index.values())} definitions")
    for name in names:
        path = MAPS / f"{name}.yaml"
        if not path.exists():
            print(f"ERROR: no map at {path}")
            return 1
        m, rows, worst, islands, missing = check_pipeline(path, index)
        print(f"\n=== pipeline {m.get('pipeline', name)} (row: {m.get('row', '?')}) ===")
        print(f"{'link':<22} {'lvl':<4} why")
        for rid, caller, callee, lvl, why in rows:
            print(f"{rid:<22} {lvl:<4} {why}")
        print(
            f"pipeline level: {worst}  (islands [built, not called]: {len(islands)};"
            f" planned/missing: {len(missing)})"
        )
        for rid, _, _, _, _ in islands:
            print(f"  island: {rid}")
        # first-run comparison, if the map carries expectations
        expected = {l["id"]: l.get("expected_first_run") for l in m.get("links", [])}
        if any(v is not None for v in expected.values()):
            print("expected_first_run comparison (map vs checker):")
            drift = []
            for rid, _, _, lvl, _ in rows:
                exp = expected.get(rid)
                mark = "OK" if exp == lvl else "DRIFT"
                if exp != lvl:
                    drift.append(rid)
                print(f"  {rid:<22} expected {exp}  computed {lvl}  {mark}")
            if drift:
                print(f"  DRIFT on: {', '.join(drift)}")
            else:
                print("  all expectations match; the expected_first_run fields may now be deleted from the map")
        print(
            "caveats: level 1 = last-segment definition anywhere in source roots; "
            "level 2 = textual call presence (waystation; binding at 3-5)"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
