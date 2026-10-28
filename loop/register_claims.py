"""register_claims - splice an adjudication's claim block into STATE's register.

Usage: python loop/register_claims.py loop/adjudications/<ID>.claims.md

The claims file is one fenced block (``` ... ```) whose lines are register
entries in the claims_check grammar: ^([CDHB])-(\\d+)\\s+(.*)$ - C/D/H/B ids
local to the block, each with its verdict line (Proven M[...]/R[...],
Disproven M[...], or Inconclusive(...) + falsifier).

The tool:
  1. parses the block with the SAME grammar claims_check uses;
  2. splices each entry into the matching register section (C -> Facts,
     D -> Refuted, H -> Open, B -> Decisions), before the register end;
  3. renumbers ids to the register's next free per-kind id (the block's
     local ids are recorded in the entry text via the source tag);
  4. runs the structural check in-process and RESTORES STATE on any error.

Id renumbering: the claims file may use placeholder ids (C-90, D-90, ...);
the tool maps them to the register's next free id per kind and prints the
mapping. Cross-entry citations in prose must use the printed mapping.
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
STATE = ROOT / "loop" / "STATE.md"
SECTION_LABELS = ("**Facts", "**Refuted", "**Open", "**Decisions")
KIND_SECTION = {"C": "**Facts", "D": "**Refuted", "H": "**Open", "B": "**Decisions"}
ENTRY = re.compile(r"^([CDHB])-(\d+)\s+(.*)$")


def parse_register(text):
    lines = text.splitlines()
    start = next((i for i, l in enumerate(lines) if l.startswith("## CLAIM REGISTER")), None)
    if start is None:
        raise SystemExit(f"no '## CLAIM REGISTER' in {STATE}")
    out = []
    for l in lines[start:]:
        if l.startswith("**") and not l.startswith(SECTION_LABELS) and out:
            break
        out.append(l)
    return start, out


def parse_block(path):
    lines = Path(path).read_text(encoding="utf-8").splitlines()
    fenced, entries, current = False, [], None
    for l in lines:
        if l.strip().startswith("```"):
            fenced = not fenced
            current = None
            continue
        if not fenced:
            continue
        m = ENTRY.match(l)
        if m:
            current = {"kind": m.group(1), "local": int(m.group(2)), "lines": [m.group(3)]}
            entries.append(current)
        elif current is not None:
            current["lines"].append(l.strip())
    if not entries:
        raise SystemExit(f"no register entries found in {path} (entries must be inside a fenced block)")
    for e in entries:
        e["head"] = e["lines"][0]
        e["body"] = " ".join(e["lines"])
    return entries


def next_ids(reg_lines):
    used = {"C": set(), "D": set(), "H": set(), "B": set()}
    fenced = False
    for l in reg_lines:
        if l.strip().startswith("```"):
            fenced = not fenced
            continue
        if fenced:
            m = ENTRY.match(l)
            if m:
                used[m.group(1)].add(int(m.group(2)))
    return {k: (max(v) + 1 if v else 1) for k, v in used.items()}


def splice(reg_lines, entries, ids):
    # sections inside reg_lines: each SECTION_LABELS line starts a section;
    # the register ends at the first non-exempt bold line.
    SECTION = ("**Facts", "**Refuted", "**Open", "**Decisions")
    end = len(reg_lines)
    for i, l in enumerate(reg_lines):
        if i > 2 and l.startswith("**") and not l.startswith(SECTION):
            end = i
            break
    starts = {}
    for i, l in enumerate(reg_lines[:end]):
        for label in SECTION:
            if l.startswith(label):
                starts[label] = i
                break
    section_ends = {}
    for label, s in starts.items():
        nxt = [i for i, l in enumerate(reg_lines[s + 1:end], s + 1) if l.startswith(SECTION)]
        section_ends[label] = min(nxt) if nxt else end
    KIND_OF_LABEL = {"**Facts": "C", "**Refuted": "D", "**Open": "H", "**Decisions": "B"}
    by_section = {}
    for e in entries:
        by_section.setdefault(e["kind"], []).append(e)
    mapping = {}
    for e in entries:
        new_id = ids[e["kind"]]
        ids[e["kind"]] += 1
        new_ref = f"{e['kind']}-{new_id}"
        mapping[(e["kind"], e["local"])] = new_ref
        # rewrite block-local citations in the entry's own text
        old_ref = f"{e['kind']}-{e['local']}"
        if old_ref != new_ref:
            e["head"] = re.sub(rf"\b{re.escape(old_ref)}\b", new_ref, e["head"])
            e["lines"] = [re.sub(rf"\b{re.escape(old_ref)}\b", new_ref, l) for l in e["lines"]]
    # apply citations of OTHER block entries too
    for e in entries:
        for (kind, local), new in mapping.items():
            old_ref = f"{kind}-{local}"
            if old_ref != new:
                e["head"] = re.sub(rf"\b{re.escape(old_ref)}\b", new, e["head"])
                e["lines"] = [re.sub(rf"\b{re.escape(old_ref)}\b", new, l) for l in e["lines"]]
    # insert into the LAST section first so earlier offsets stay valid
    for label in sorted(starts, key=lambda lb: -section_ends[lb]):
        kind = KIND_OF_LABEL[label]
        if kind not in by_section:
            continue
        sec_end = section_ends[label]
        # the entries must sit INSIDE a fenced block (parse_entries only reads
        # fenced lines): insert before the section's last closing fence; if the
        # section has no fence, wrap the entries in one.
        fence_close = None
        depth = 0
        for i in range(starts[label], sec_end):
            if reg_lines[i].strip().startswith("```"):
                depth += 1
                if depth % 2 == 0:
                    fence_close = i
        entry_lines = []
        for e in by_section[kind]:
            new_id = mapping[(e["kind"], e["local"])]
            entry_lines.append(f"{new_id}  {e['head']}")
            for extra in e["lines"][1:]:
                entry_lines.append(f"       {extra}")
        if fence_close is None:
            # no fence in the section: wrap the entries in one
            reg_lines[sec_end:sec_end] = ["```"] + entry_lines + ["```", ""]
        else:
            # inside the section's existing fence: entries ONLY - an extra
            # fence line would close the block and unfence the entries
            reg_lines[fence_close:fence_close] = entry_lines
    return reg_lines, mapping


def main():
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    src = Path(sys.argv[1])
    text = STATE.read_text(encoding="utf-8")
    start, reg_lines = parse_register(text)
    entries = parse_block(src)
    ids = next_ids(reg_lines)
    # splice() grows reg_lines in place; take the span length first, or the
    # slice below overwrites as many lines after the register as it inserted.
    reg_len = len(reg_lines)
    new_reg, mapping = splice(reg_lines, entries, ids)
    lines = text.splitlines()
    lines[start:start + reg_len] = new_reg
    candidate = "\n".join(lines) + "\n"
    # structural self-check: reuse claims_check's own parse + main against a
    # temp copy of STATE so an invalid candidate never touches the real file.
    sys.path.insert(0, str(ROOT / "loop"))
    import claims_check as cc

    tmp = ROOT / "loop" / "STATE.candidate.md"
    tmp.write_text(candidate, encoding="utf-8", newline="")
    try:
        import io
        import contextlib
        buf = io.StringIO()
        sys_argv = sys.argv
        sys.argv = ["claims_check", str(tmp)]
        try:
            with contextlib.redirect_stdout(buf), contextlib.redirect_stderr(buf):
                cc.main()
        except SystemExit as e:
            if e.code not in (0, None):
                print(f"candidate register FAILED claims_check (exit {e.code}); STATE untouched:")
                print(buf.getvalue()[:2000])
                raise SystemExit(1)
        finally:
            sys.argv = sys_argv
        err_lines = [l for l in buf.getvalue().splitlines() if l.strip().startswith("ERROR")]
        if err_lines:
            print(f"candidate register has {len(err_lines)} structural ERRORs; STATE untouched:")
            for l in err_lines[:10]:
                print(" ", l)
            raise SystemExit(1)
        print(buf.getvalue().strip().splitlines()[-1])
    finally:
        tmp.unlink(missing_ok=True)
    STATE.write_text(candidate, encoding="utf-8", newline="")
    print(f"registered {len(entries)} claims from {src.name}:")
    for (kind, local), new in sorted(mapping.items()):
        print(f"  {kind}-{local} -> {new}")


if __name__ == "__main__":
    main()
