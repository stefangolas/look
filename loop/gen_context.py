"""Generate CONTEXT.md for a worker dispatch: a deterministic, prose-free
code bundle built from the packet's own allow lists at dispatch time.

Motivation (session 20): a fresh worker's first turns are a grep/read spiral
reconstructing its local world -- target symbols, callers, trait shapes --
that the orchestrator can compute mechanically. This is compile-time
retrieval instead of agentic retrieval: the worker starts with the 90%
relevant code and spends its turns on the packet's judgement instead.

Rules that keep this honest:
- Only files the packet already names (write_allow/read_allow) are read; no
  speculative traversal.
- No prose, no speculation, no summaries: signatures, doc first-lines,
  caller sites, test names, and (for amendments) diffstats. If it cannot be
  derived from the tree, it does not go in.
- Hard size cap: a bundle larger than the packet is a cost, not a help.
- Regenerated from the tree at every dispatch: it cannot go stale because it
  is never committed (run_packet writes it beside PACKET.md as scaffolding;
  verify.py ignores it by name).

Usage:
    python loop/gen_context.py --packet loop/packets/BG-XXX.md \
        [--worktree loop/slots/N/wt] [--diff-range fc8925f..HEAD]
"""
import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent

MAX_LINES = 400
BRIEF_NAMED_LIMIT = 80       # named lines per cited file
BRIEF_CALLER_LIMIT = 6       # caller sites per named symbol
BRIEF_TRAP_LIMIT = 3         # prior ledger traps, most recent first

# Item signatures worth showing: pub items and impl headers.
ITEM_RE = re.compile(
    r"^\s*(?:#\[[^\]]*\]\s*)*"
    r"(pub(?:\s*\([^)]*\))?\s+)?"
    r"(?:const\s+)?(?:async\s+)?"
    r"(fn|struct|enum|trait|type|const|mod|impl|macro_rules!)\s+"
    r"([A-Za-z_][A-Za-z0-9_]*)"
)
TEST_RE = re.compile(r"^\s*fn\s+([A-Za-z_][A-Za-z0-9_]*)")
SKIP_DIRS = {'target', '.git'}


def read_front_block(packet: Path):
    """The packet's yaml front block fields we need: write_allow/read_allow."""
    text = packet.read_text(encoding='utf-8')
    m = re.search(r"```yaml\n(.*?)```", text, re.S)
    if not m:
        return [], []
    block = m.group(1)
    def grab(key):
        mm = re.search(rf"^{key}:\s*\n((?:\s+-\s+\S+.*\n)+)", block, re.M)
        if not mm:
            return []
        return [l.strip().lstrip('- ').strip() for l in mm.group(1).strip().splitlines()]
    return grab('write_allow'), grab('read_allow')


def signatures(path: Path, limit_per_file=60):
    """(kind, name, line_no, doc_first_line) for pub items and impls."""
    out = []
    doc = ''
    for no, line in enumerate(path.read_text(encoding='utf-8', errors='replace').splitlines(), 1):
        s = line.strip()
        if s.startswith('///'):
            if not doc and len(s) > 4 and not s.startswith('/// @'):
                doc = s.lstrip('/ ')
            continue
        if s.startswith('#[') or not s:
            continue
        m = ITEM_RE.match(line)
        if m:
            pub, kind, name = m.group(1), m.group(2), m.group(3)
            if pub or kind == 'impl':
                out.append((kind, name, no, doc))
                if len(out) >= limit_per_file:
                    break
        doc = ''
    return out


def test_names(path: Path, limit=40):
    names, in_tests = [], False
    for line in path.read_text(encoding='utf-8', errors='replace').splitlines():
        if re.search(r"mod\s+tests", line):
            in_tests = True
        if in_tests:
            m = TEST_RE.match(line)
            if m and m.group(1).endswith(('_test', 'tests')) or (m and ('_' in m.group(1))):
                pass  # keep any fn in the test module, filter below
            if m:
                names.append(m.group(1))
                if len(names) >= limit:
                    break
    return names


def callers(name: str, defining: Path, crate_root: Path, limit=12):
    """File:line sites calling/mentioning `name` outside its defining file."""
    hits = []
    for f in crate_root.rglob('*.rs'):
        if f == defining or any(p in f.parts for p in SKIP_DIRS):
            continue
        try:
            for no, line in enumerate(
                    f.read_text(encoding='utf-8', errors='replace').splitlines(), 1):
                if name in line and ('(' in line or '::' in line or f'name {name}' in line):
                    hits.append((f, no, line.strip()[:100]))
                    if len(hits) >= limit:
                        return hits
        except OSError:
            continue
    return hits


# ---------------------------------------------------------------------------
# READ_BRIEF (gen_context v2): a compressed, per-packet extraction computed at
# dispatch time. All of it comes from the actual tree and ledger -- never
# hand-written, never stored in the packet. It is advisory: the packet text and
# the tree remain the obligations, and the brief prints that caveat.
# ---------------------------------------------------------------------------
PY_TEST_RE = re.compile(r"^\s*(?:async\s+)?def\s+(test[A-Za-z0-9_]*)")


def read_packet_fields(packet: Path):
    """(write_allow, read_allow, tests_required, anchor_cmds) from the block."""
    text = packet.read_text(encoding='utf-8')
    m = re.search(r"```ya?ml\s*\n(.*?)```", text, re.S)
    block = m.group(1) if m else ''

    def block_list(key):
        mm = re.search(rf"^{key}:\s*\n((?:[ \t]+-[ \t]+\S.*(?:\n|$))+)", block, re.M)
        if not mm:
            return []
        return [l.strip()[1:].strip() for l in mm.group(1).splitlines()
                if l.strip().startswith('-')]

    def flow_or_block(key):
        mm = re.search(rf"^{key}:\s*\[(.*?)\]", block, re.M)
        if mm:
            return [x.strip().strip('"\'') for x in mm.group(1).split(',')
                    if x.strip()]
        return block_list(key)

    anchors = []
    for line in block.splitlines():
        mm = re.match(r"\s*-\s*\{(.+)\}\s*$", line)
        if not mm or 'cmd:' not in mm.group(1):
            continue
        cm = re.search(r"cmd:\s*(\"(?:[^\"\\]|\\.)*\"|'[^']*'|[^,}]+)",
                       mm.group(1))
        if cm:
            anchors.append(cm.group(1).strip().strip('"\''))
    return (block_list('write_allow'), block_list('read_allow'),
            flow_or_block('tests_required'), anchors)


def anchor_pattern(cmd):
    """(pattern, path) named by an anchor's grep one-liner, or (None, None)."""
    m = re.search(r"grep\b[^'\"]*['\"]([^'\"]+)['\"]\s+(\S+)\s*$", cmd)
    if not m:
        return None, None
    return m.group(1), m.group(2)


def anchor_symbols(cmd, limit=4):
    """Identifier tokens an anchor names (def/fn/... or underscored symbols)."""
    pattern, _ = anchor_pattern(cmd)
    if not pattern:
        return []
    toks = re.findall(r"[A-Za-z_][A-Za-z0-9_]*", pattern)
    kw = {'def', 'fn', 'struct', 'enum', 'trait', 'impl', 'type', 'const',
          'mod', 'pub', 'class'}
    out = []
    for i, tok in enumerate(toks):
        keep = ('_' in tok and len(tok) >= 3) or (i > 0 and toks[i - 1].lower() in kw)
        if keep and tok not in out and tok.lower() not in kw:
            out.append(tok)
        if len(out) >= limit:
            break
    return out


def anchor_matches(cmd, root):
    """(path, [(lineno, text)]) for an anchor's pattern, read from the tree.

    Reuses the packet's own anchor grep: the pattern that proves the anchor
    count also names the exact lines the worker should read.
    """
    pattern, rel = anchor_pattern(cmd)
    if not pattern or not rel:
        return None, []
    rel = rel.replace('\\', '/')
    f = root / rel
    if not f.is_file():
        return rel, []
    try:
        rx = re.compile(pattern)
    except re.error:
        return rel, []
    hits = []
    for no, line in enumerate(
            f.read_text(encoding='utf-8', errors='replace').splitlines(), 1):
        if rx.search(line):
            hits.append((no, line.strip()))
    return rel, hits


def module_header(path: Path, limit=8):
    """The first docstring/comment lines of a file (module doc header)."""
    try:
        text = path.read_text(encoding='utf-8', errors='replace')
    except OSError:
        return []
    m = re.match(r'\s*("""|\'\'\')(.*?)\1', text, re.S)
    if m:
        return [l.strip() for l in m.group(2).strip().splitlines()[:limit]
                if l.strip()]
    out = []
    for line in text.splitlines():
        s = line.strip()
        if not s:
            if out:
                break
            continue
        if s.startswith(('//', '#')):
            out.append(line.rstrip())
            if len(out) >= limit:
                break
        else:
            break
    return out


def search_root(rel, wt: Path):
    """The directory a caller grep should search for a cited file."""
    rel_posix = rel.replace('\\', '/')
    m = re.match(r"(vendor/truck/[^/]+)/src", rel_posix)
    if m:
        return wt / m.group(1)
    if rel_posix.startswith('loop/'):
        return wt / 'loop'
    return wt


def brief_callers(name, defining: Path, root: Path, limit=BRIEF_CALLER_LIMIT):
    """One grep hop: sites mentioning `name` outside its defining file."""
    hits = []
    ext = defining.suffix
    for f in sorted(root.rglob('*' + ext)):
        if f == defining or any(p in f.parts for p in SKIP_DIRS):
            continue
        try:
            for no, line in enumerate(
                    f.read_text(encoding='utf-8', errors='replace').splitlines(), 1):
                if name in line:
                    hits.append((f, no, line.strip()[:100]))
                    if len(hits) >= limit:
                        return hits
        except OSError:
            continue
    return hits


def suite_test_names(path: Path):
    """Test function names in a suite: Python `def test_*`, else Rust tests."""
    names = []
    for line in path.read_text(encoding='utf-8', errors='replace').splitlines():
        m = PY_TEST_RE.match(line)
        if m:
            names.append(m.group(1))
            if len(names) >= 40:
                break
    return names or test_names(path)


def ledger_traps(write_allow, root: Path, limit=BRIEF_TRAP_LIMIT):
    """fault_note of the most recent prior packets whose writes overlap ours.

    The ledger carries the fault note but not the write set; the registry
    (PACKETS.jsonl) carries the write set. Joining the two by packet id yields
    the traps a worker on this write set is most likely to repeat.
    """
    ours = set(write_allow)
    if not ours:
        return []
    registry = {}
    try:
        reg = (root / 'loop' / 'PACKETS.jsonl').read_text(encoding='utf-8-sig')
        for line in reg.splitlines():
            line = line.strip()
            if line:
                row = json.loads(line)
                registry[row.get('id')] = set(row.get('writes') or [])
    except (OSError, ValueError):
        return []
    try:
        ledger = (root / 'loop' / 'LEDGER.jsonl').read_text(encoding='utf-8-sig')
    except OSError:
        return []
    found = []
    for line in ledger.splitlines():
        line = line.strip()
        if not line:
            continue
        try:
            row = json.loads(line)
        except ValueError:
            continue
        note = row.get('fault_note') or row.get('fault_notes')
        if not note:
            continue
        pid = row.get('id')
        if not (registry.get(pid, set()) & ours):
            continue
        stamp = row.get('timestamp') or row.get('ts') or ''
        found.append((str(stamp), str(pid or '?'), str(note), row.get('fault', '')))
    found.sort(key=lambda t: (t[0], t[1]), reverse=True)
    return found[:limit]


def build_brief(packet: Path, wt: Path):
    """The four READ_BRIEF sections, deterministically extracted from the tree."""
    write_allow, _read_allow, tests, anchor_cmds = read_packet_fields(packet)
    lines = [
        '## READ_BRIEF (extracted context; verify against the tree)',
        'Advisory only: the packet text and the tree are the obligations. This',
        'brief was extracted at dispatch time and may be incomplete or stale.',
        '### D. READ ORDER',
        'PACKET.md -> this READ_BRIEF -> the named lines below -> read_allow specs.',
        '',
    ]

    # (a) named lines: anchor greps + yaml-named symbols, per write_allow file.
    lines.append('### A. NAMED LINES (anchor + yaml symbols, module header)')
    named_tests = [t for t in tests if not (wt / t).is_file()]
    for rel in write_allow:
        key = rel.replace('\\', '/')
        f = wt / rel
        lines.append(f'#### {key}')
        if not f.is_file():
            lines.append('(MISSING at dispatch time)')
            lines.append('')
            continue
        header = module_header(f)
        if header:
            lines.append('module: ' + ' / '.join(header[:3]))
        hits = {}
        file_cmds = []
        for cmd in anchor_cmds:
            arel, ahits = anchor_matches(cmd, wt)
            if arel != key:
                continue
            file_cmds.append(cmd)
            for no, text in ahits:
                hits[no] = text
        for name in named_tests:
            for no, line in enumerate(
                    f.read_text(encoding='utf-8', errors='replace').splitlines(), 1):
                if name in line:
                    hits[no] = line.strip()
        for no in sorted(hits)[:BRIEF_NAMED_LIMIT]:
            lines.append(f'L{no:<5} {hits[no][:110]}')
        for cmd in file_cmds:
            for sym in anchor_symbols(cmd):
                for cfile, cno, ctext in brief_callers(sym, f, search_root(key, wt)):
                    cpath = cfile.relative_to(wt).as_posix()
                    lines.append(f'caller {sym}  {cpath}:{cno}  {ctext}')
        lines.append('')

    # (b) test inventory of every tests_required/named suite.
    lines.append('### B. TEST INVENTORY')
    suites = tests or [t for t in write_allow
                       if 'test' in Path(t).name.lower()]
    if not suites:
        lines.append('(the packet names no tests_required suite)')
    for entry in suites:
        f = wt / entry
        if f.is_file():
            names = suite_test_names(f)
            lines.append(f'{entry}: ' + (', '.join(names) if names
                                         else '(no test functions found)'))
        else:
            lines.append(f'{entry}: (named test, no file at dispatch time)')
    lines.append('')

    # (c) ledger trap mining: prior fault notes on an overlapping write set.
    lines.append('### C. PRIOR TRAPS (overlapping write sets, most recent)')
    traps = ledger_traps(write_allow, wt)
    if not traps:
        lines.append('(no prior fault_note overlaps this write set)')
    for stamp, pid, note, fault in traps:
        tag = f' [{fault}]' if fault else ''
        lines.append(f'- {pid}{tag} ({stamp}): {note}')
    lines.append('')
    return lines


def generate(packet: Path, wt: Path, diff_range=None, out=None) -> Path:
    """Write <wt>/CONTEXT.md (or `out`) and return its path."""
    write_allow, read_allow = read_front_block(packet)

    lines = ['# CONTEXT.md - mechanically generated from the tree at dispatch time.',
             '# Signatures, callers, tests only. No claims. Regenerated per dispatch.',
             '']
    lines += build_brief(packet, wt)

    def emit_file(rel, role):
        f = wt / rel
        if not f.is_file():
            lines.append(f'## {role}: {rel} (MISSING at dispatch time)')
            lines.append('')
            return []
        lines.append(f'## {role}: {rel}')
        sigs = signatures(f)
        if sigs:
            for kind, name, no, doc in sigs:
                d = f' - {doc[:88]}' if doc else ''
                lines.append(f'L{no:<5} {kind:<8} {name}{d}')
        tests = test_names(f)
        if tests:
            lines.append(f'tests: {", ".join(tests)}')
        lines.append('')
        return [name for _, name, _, _ in sigs if _ is not None]

    defined = []
    for rel in write_allow:
        defined += emit_file(rel, 'WRITE')
    for rel in read_allow:
        emit_file(rel, 'READ')

    # Direct callers of the names the packet will define/touch, inside the
    # affected crates only (crate root guessed from the allow-list paths).
    crate_roots = {}
    for rel in write_allow + read_allow:
        m = re.match(r"(vendor/truck/[^/]+)/src", rel.replace('\\', '/'))
        if m:
            crate_roots.setdefault(m.group(1), wt / m.group(1))
    if defined and crate_roots:
        lines.append('## CALLER SITES (grep of defining names outside their file)')
        shown = 0
        for name in defined:
            for root in crate_roots.values():
                for f, no, txt in callers(name, wt / 'x', root):
                    rel = f.relative_to(wt)
                    lines.append(f'{name}  {rel}:{no}  {txt}')
                    shown += 1
        if not shown:
            lines.append('(none found - likely a new module)')
        lines.append('')

    if diff_range:
        lines.append(f'## AMENDMENT DIFF {diff_range}')
        for cmd in (['git', 'log', '--oneline', diff_range],
                    ['git', 'diff', '--stat', diff_range]):
            res = subprocess.run(cmd, capture_output=True, text=True,
                                 encoding='utf-8', errors='replace')
            lines += res.stdout.strip().splitlines()[:40]
        lines.append('')

    if len(lines) > MAX_LINES:
        lines = lines[:MAX_LINES] + [f'... (truncated at {MAX_LINES} lines)']

    out_path = Path(out) if out else wt / 'CONTEXT.md'
    out_path.write_text('\n'.join(lines) + '\n', encoding='utf-8', newline='\n')
    return out_path


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--packet', required=True)
    ap.add_argument('--worktree', default=str(REPO_ROOT))
    ap.add_argument('--diff-range', help='e.g. fc8925f..HEAD for amendments')
    ap.add_argument('--out', help='default: <worktree>/CONTEXT.md')
    args = ap.parse_args()
    out = generate(Path(args.packet), Path(args.worktree), args.diff_range, args.out)
    write_allow, read_allow = read_front_block(Path(args.packet))
    print(f'{out}: {len(write_allow)} write + {len(read_allow)} read files')


if __name__ == '__main__':
    main()
