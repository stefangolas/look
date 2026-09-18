"""Make a packet's claims about the repo checkable, and generate the parts of a
packet that are mechanical.

A packet asserts things about the tree -- "circle.rs has 4 matching lines", "this
shard needs 12 contexts" -- and until now nothing checked them at the moment they
mattered. Both halves of that went wrong in session 7 on one packet:

  * three of seven anchor counts were WRONG WHEN WRITTEN, on files unchanged
    since before the packet existed. The worker stops on a mismatch (H-8), which
    is correct and costs a dispatch.
  * `unscaled_legacy_budget` was an estimate ("about 12 here") against a true
    19, so a faithful commit could not pass GATE-4. The worker did the work,
    hit the ceiling, and returned SPEC_GAP -- also correct, also a dispatch.

Neither is a hard problem. Both are commands nobody ran.

    python loop/gen_packet.py --check loop/packets/BG-XXX.md
    python loop/gen_packet.py --check-all
    python loop/gen_packet.py --skeleton loop/surveys/BG-XXX.json --id BG-XXX --crate truck-meshalgo

`--check` executes the packet's `anchors:` block and compares each count, and
checks `unscaled_legacy_budget` against the census. It is wired into
run_packet.py, so a packet whose claims have rotted cannot be dispatched.

`--skeleton` emits the mechanical sections -- front block, anchors table, site
table -- from a REVIEWED survey. It deliberately does not write the prose.
Problem, Decisions-already-made and Stop-conditions are where a packet's value
is, they are what makes a flash-class worker churn instead of design, and
generating them from a template would produce a packet that looks finished and
decides nothing.
"""
import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rustscan  # noqa: E402  -- sibling module, loop/ is not a package

REPO_ROOT = Path(__file__).resolve().parent.parent
BASH = r'C:\Program Files\Git\bin\bash.exe'


def front_block(text):
    m = re.search(r"(?s)```ya?ml\s*\r?\n(.*?)```", text)
    return m.group(1) if m else text


def cited_paths(text):
    """Every path named in the front block's write_allow/read_allow lists."""
    yaml_text = front_block(text)
    paths = []
    for key in ('write_allow', 'read_allow'):
        m = re.search(rf"(?m)^{key}:\s*\n((?:[ \t]+-[ \t]+\S.*(?:\n|$))+)",
                      yaml_text)
        if not m:
            continue
        for line in m.group(1).splitlines():
            line = line.strip()
            if line.startswith('-'):
                rel = line[1:].strip().strip('"\'')
                if rel:
                    paths.append(rel)
    return paths


def path_at_head(rel, root=REPO_ROOT):
    """True when `rel` exists in the tree at HEAD (git), else in the worktree.

    "at HEAD" is the claim the packet makes about the repo; a cited file that
    is not committed is the staleness this lint is for. A non-git root falls
    back to plain file existence so the lint never crashes outside a checkout.
    """
    res = subprocess.run(
        ['git', '-C', str(root), 'cat-file', '-e', f'HEAD:{rel}'],
        capture_output=True, text=True, encoding='utf-8', errors='replace')
    if res.returncode == 0:
        return True
    if not (Path(root) / '.git').exists():
        return (Path(root) / rel).is_file()
    return False


def staleness_warnings(packet_path, root=REPO_ROOT):
    """WARN-only: a cited path that does not exist at HEAD.

    Never a problem (never blocks a dispatch): the packet may be creating a
    file, and blocking on that is a future decision after data. The warning
    makes the stale citation visible to the author at --check time.
    """
    text = Path(packet_path).read_text(encoding='utf-8')
    return [f"cites a path that does not exist at HEAD: {rel}"
            for rel in cited_paths(text) if not path_at_head(rel, root)]


def parse_anchors(yaml_text):
    """Anchors live in the front block as a list of {id, cmd, expect} so they can
    be RUN. The markdown table in the body is for a human reader; a table is not
    a thing a script can execute, which is the whole reason the counts rotted.

    anchors:
      - {id: A1, expect: 4, cmd: "grep -cE '...' vendor/truck/.../circle.rs"}

    Anchor kinds (2026-09-14, the staleness fix):
      - `expect: N`  absolute count; checked exactly (legacy; use only for
        counts the packet PROMISES to hold exactly, e.g. files nobody else
        writes).
      - `min: M`     floor; `got >= M` passes. Drift-proof against sibling
        additions, still catches rot (a pattern collapsing below its floor
        means the described structure is gone -> re-scope). The workhorse
        for existence claims on files siblings also land on.
      - `delta: D`   RESERVED (not yet enforced): baseline stamped at
        dispatch, landing must measure baseline + D. For packets promising
        an exact structural delta.
    """
    anchors = []
    for line in yaml_text.splitlines():
        m = re.match(r"\s*-\s*\{(.+)\}\s*$", line)
        if not m:
            continue
        body = m.group(1)
        if 'cmd:' not in body:
            continue
        fields = {}
        for key in ('id', 'expect', 'min', 'delta', 'cmd'):
            mk = re.search(rf"{key}:\s*(\"(?:[^\"\\]|\\.)*\"|'[^']*'|[^,]+?)\s*(?:,|$)", body)
            if mk:
                v = mk.group(1).strip()
                if len(v) >= 2 and v[0] in '"\'' and v[-1] == v[0]:
                    v = v[1:-1]
                fields[key] = v
        if 'cmd' in fields and ('expect' in fields or 'min' in fields):
            anchors.append(fields)
    return anchors


def run_anchor(cmd):
    """Anchors are shell one-liners and run under Git Bash explicitly -- a bare
    `bash` on this host is the WindowsApps WSL stub, which fails with
    execvpe(/bin/bash) and reads as a mismatch rather than a missing shell.
    grep exits 1 on no match, which is a legitimate count of zero, so the exit
    code is not treated as failure."""
    res = subprocess.run([BASH, '-lc', cmd], cwd=str(REPO_ROOT), capture_output=True,
                         text=True, encoding='utf-8', errors='replace')
    got = res.stdout.strip().splitlines()
    if not got:
        return None, res.stderr.strip()
    tail = got[-1].strip()
    if re.fullmatch(r'\d+', tail):
        return int(tail), None
    return None, f"anchor command did not print a bare count, printed {tail[:60]!r}"


def census_functions(fragment):
    res = subprocess.run([sys.executable, str(REPO_ROOT / 'loop' / 'census_tol_sites.py'), fragment],
                         capture_output=True, text=True, encoding='utf-8', errors='replace')
    m = re.search(r"functions with a site under .*?: (\d+)", res.stdout)
    return int(m.group(1)) if m else None


SITE_ROW = re.compile(r"^\|\s*`([^`]+)`\s*\|\s*(\d+)\s*\|")
FILE_HEAD = re.compile(r"^\*\*`([^`]+)`\*\*")

_FN_MAP_CACHE = {}


def _fn_map(path):
    """{lineno: fn def line or None} for a file, via the brace-tracking scanner."""
    key = str(path)
    if key not in _FN_MAP_CACHE:
        try:
            text = path.read_text(encoding='utf-8', errors='replace')
        except OSError:
            _FN_MAP_CACHE[key] = None
            return None
        _FN_MAP_CACHE[key] = {i.lineno: (i.fn_line or None) for i in rustscan.scan(text)}
    return _FN_MAP_CACHE[key]


def _enclosing_fn(path, line):
    """The definition line of the fn containing `line`, or None.

    This used to scan UPWARD for the nearest `fn`, which cannot see that a
    function has closed: a site sitting after a nested helper's closing brace
    was attributed to the helper. `triangulation.rs` has a two-line nested `fn
    end_pts` inside `new_with_join`, and that defect is why
    `BG-TOL-001-MESHALGO` shipped with a budget of 11 against a true 10 -- the
    gate and the claim shared a counter. See `loop/rustscan.py`.
    """
    m = _fn_map(path)
    return None if m is None else m.get(line)


def packet_contexts(text):
    """Distinct functions holding a live site in the packet's table.

    Resolved against the tree, not against the table's text. Two reasons, both
    paid for. Keying on the function NAME undercounts: truck-stepio's
    `src/out/geometry.rs` has five distinct `fmt` impls each holding a site and
    they collapse to one, which is the same defect that made that crate read 11
    contexts instead of 15. And keying on the table's own formatting is
    brittle -- BG-TOL-001-MESHALGO's generated table states the class in the row
    while BG-TOL-001-STEPIO's states it in the section heading, so a regex
    tuned to one silently counts zero rows in the other and reports a budget
    mismatch that is the parser's, not the packet's.

    Resolving (file, line) to the enclosing fn's definition line handles both,
    and checks something extra for free: a table line that lands outside any
    function does not resolve, so an invented line number cannot pad a budget.
    """
    allow = re.findall(r"^\s*-\s*(vendor/\S+\.rs)\s*$", text, re.M)
    paths = [REPO_ROOT / a for a in allow]
    fns, unresolved, current = set(), [], None
    seen_table = False
    for line in text.splitlines():
        stripped = line.strip()
        # Sites listed after this heading are declared NOT migration work.
        if re.match(r"^#+\s*(not in this packet|excluded)", stripped, re.I):
            break
        m_file = FILE_HEAD.match(stripped)
        if m_file:
            name = m_file.group(1).lstrip('`').strip().lstrip('/')
            # The suffix must land on a path boundary. Without the '/', a
            # heading of `curve.rs` also matches `polyline_curve.rs`, the two
            # candidates make it ambiguous, and every row under that heading is
            # then SILENTLY DROPPED from the budget -- BG-TOL-001-SMALL read 6
            # contexts against a true 7 and BG-TOL-001-GEOM-DECORATORS 12
            # against 14. Dropping a row is worse than miscounting one: an
            # invented line number under an ambiguous heading was never checked
            # against the tree at all, which is the one thing this function
            # exists to do.
            cands = [p for p in paths
                     if p.as_posix() == name or p.as_posix().endswith('/' + name)]
            current = cands[0] if len(cands) == 1 else None
            if current is None and cands:
                unresolved.append(f"ambiguous file heading `{name}` "
                                  f"({len(cands)} files in write_allow match it)")
            continue
        m = SITE_ROW.match(stripped)
        if not m or current is None:
            continue
        seen_table = True
        fn_line = _enclosing_fn(current, int(m.group(2)))
        if fn_line is None:
            unresolved.append(f"{current.name}:{m.group(2)}")
        else:
            fns.add((str(current), fn_line))
    if not seen_table:
        # `unresolved`, not `[]`. When every row sits under an ambiguous file
        # heading there is no table to count AND a reason why, and returning the
        # reason as an empty list reports only "no readable site table" -- true,
        # unhelpful, and pointing at the wrong thing to fix.
        return None, unresolved
    return len(fns), unresolved


def check(packet_path, quiet=False):
    """Returns a list of problems; empty means the packet's claims still hold."""
    text = Path(packet_path).read_text(encoding='utf-8')
    yaml_text = front_block(text)
    problems = []

    anchors = parse_anchors(yaml_text)
    if not anchors:
        # Not an error. Most packets predate the machine-readable block, and a
        # missing block is reported rather than treated as a pass, because
        # "nothing to check" and "checked, fine" are different facts.
        if not quiet:
            print(f"  no runnable `anchors:` block -- {Path(packet_path).name} is unchecked, not checked")
    for a in anchors:
        got, err = run_anchor(a['cmd'])
        if 'min' in a:
            # Floor anchor: drift-proof against sibling additions, catches
            # rot below the floor. See parse_anchors' kind table.
            if err:
                problems.append(f"{a.get('id','?')}: {err}")
                continue
            if got is None:
                problems.append(f"{a.get('id','?')}: anchor produced no count  [{a['cmd'][:70]}]")
                continue
            floor = int(a['min'])
            if got < floor:
                problems.append(
                    f"{a.get('id','?')}: floor {floor}, tree has {got}  "
                    f"[{a['cmd'][:70]}] -- the described structure is gone; re-scope")
            elif not quiet:
                print(f"  {a.get('id','?'):4} {got:>4} >= {floor}  ok")
            continue
        want = int(a['expect'])
        if err:
            problems.append(f"{a.get('id','?')}: {err}")
        elif got != want:
            problems.append(f"{a.get('id','?')}: expected {want}, tree has {got}  [{a['cmd'][:70]}]")
        elif not quiet:
            print(f"  {a.get('id','?'):4} {want:>4}  ok")

    m_budget = re.search(r"(?m)^unscaled_legacy_budget:\s*(\d+)", yaml_text)
    m_frag = re.search(r"(?m)^census_fragment:\s*(\S+)", yaml_text)
    if m_budget:
        declared = int(m_budget.group(1))
        # The budget is one context per function that actually RECEIVES a
        # `ToleranceCtx::unscaled_legacy()`, and that is a property of this
        # packet's site table, not of the census. The census counts every
        # function holding a grep hit, including ones whose only hits the
        # packet legitimately excludes -- a `use` import, a spatial-hash bucket
        # pitch, a `const` item, a deferred degree-2 area test. Checking the
        # declared budget against the census therefore rejects correct packets
        # by construction: BG-TOL-001-MESHALGO's skeleton emitted 16 from the
        # survey's live rows while the census measured 20, and `--check`
        # rejected `--skeleton`'s own output on the same survey. The census is
        # a real bound in one direction only -- a packet cannot need more
        # contexts than there are functions with a site -- so it stays, as a
        # ceiling.
        counted, unresolved = packet_contexts(text)
        if unresolved:
            problems.append(
                'site table line(s) that land outside any function: '
                + ', '.join(unresolved[:6]))
        if counted is None:
            problems.append(
                f"unscaled_legacy_budget is {declared} but the packet has no readable "
                "site table (`| `fn` | line | code | class |` rows); the budget is "
                "unverifiable. An estimate here costs a whole dispatch.")
        elif declared != counted:
            problems.append(
                f"unscaled_legacy_budget is {declared}, the packet's own site table "
                f"holds live sites in {counted} distinct function(s). The budget is one "
                "context per function with a migrated site.")
        elif not quiet:
            print(f"  budget {declared} == site table {counted}  ok")
        if m_frag:
            # A shard can span two crates -- BG-TOL-001-SMALL covers truck-polymesh
            # and truck-geotrait -- and checking its whole budget against one
            # crate's ceiling compares a number against the wrong thing. Comma-
            # separated fragments are summed.
            frags = [f.strip() for f in m_frag.group(1).split(',') if f.strip()]
            counts = [census_functions(f) for f in frags]
            measured = None if any(c is None for c in counts) else sum(counts)
            if measured is None:
                problems.append(f"census produced no count for fragment {m_frag.group(1)!r}")
            elif max(declared, counted or 0) > measured:
                # Report against the larger of the two: a declared budget above
                # the ceiling is a defect even when the site table also
                # disagrees, and printing "25 <= ceiling 20  ok" because the
                # comparison silently used `counted` is how a green line comes
                # to state something false.
                over = max(declared, counted or 0)
                problems.append(
                    f"unscaled_legacy_budget {declared} (site table {counted}) exceeds the "
                    f"census ceiling {measured} for {m_frag.group(1)!r}: {over} is more "
                    "context(s) than there are functions with a site at all.")
            elif not quiet and counted is not None:
                gap = measured - counted
                note = "" if not gap else f"  ({gap} function(s) excluded by this packet)"
                print(f"  budget {declared} <= census ceiling {measured}  ok{note}")
        elif not quiet:
            print("  no `census_fragment:` -- budget checked against the site table only")

    # Staleness lint (WARN only, never a problem): a cited allow-list path that
    # is not present at HEAD. A packet creating a new file is expected to warn;
    # the point is to surface a stale citation without blocking dispatch.
    for warning in staleness_warnings(packet_path):
        if not quiet:
            print(f"  WARN {warning}")

    return problems


def _heading(f):
    """A file heading `packet_contexts` can resolve unambiguously.

    A bare basename cannot: `curve.rs` matches `polyline_curve.rs` too, and an
    ambiguous heading silently drops every row beneath it from the budget.
    """
    return f.replace('vendor/truck/', '')


def skeleton(survey_path, pid, crate):
    doc = json.loads(Path(survey_path).read_text(encoding='utf-8'))
    sites = doc['sites'] if isinstance(doc, dict) else doc

    # `action: fixme` is a row that is REAL, whose class may even be known, and
    # that a shard still must not rewrite -- a generic bound it cannot widen, a
    # degree-2 quantity, a dimension neither predicate models. It was the open
    # question after BG-TOL-001-MESHALGO, whose six deferrals had to be written
    # by hand into a section the budget parser stops at. A deferral costs no
    # context: a FIXME is a comment.
    deferred = [s for s in sites if s.get('action') == 'fixme']
    live = [s for s in sites
            if s.get('classification') in ('model', 'param') and s.get('action') != 'fixme']
    excluded = [s for s in sites
                if s.get('classification') == 'excluded' and s.get('action') != 'fixme']
    files = sorted({s['file'] for s in live} | {s['file'] for s in deferred})
    low = [s for s in sites if s.get('confidence') == 'low']

    # The budget is resolved against the TREE, by the same code `--check` uses.
    # Keying it on (file, symbol) here while `--check` resolved (file, line) to
    # an enclosing fn is how the two halves came to disagree, and a disagreement
    # between them means no survey-derived packet can be dispatched at all.
    fns = set()
    for s in live:
        fl = _enclosing_fn(REPO_ROOT / s['file'], int(s['line']))
        fns.add((s['file'], fl if fl is not None else f"?{s['symbol']}"))

    print(f"# WORK PACKET {pid} — Stage-A tolerance migration, {crate}\n")
    print("<!-- SKELETON. The prose is not generated and must be written: Problem,")
    print("     Decisions-already-made, Template, Forbidden, Stop conditions. Copy")
    print("     BG-TOL-001-SHAPEOPS.md. A packet without them makes the worker design. -->\n")
    print("```yaml")
    print(f"id:          {pid}")
    print("contract:    [BG-TOL-001]")
    print("class:       wide-mechanical")
    print(f"crates:      [{crate}]")
    print("depends_on:  [BG-TOL-001-TYPE, BG-TOL-001-TYPE-r2, BG-TOL-001-TYPE-r3]")
    print("write_allow:")
    for f in files:
        print(f"  - {f}")
    print(f"  - vendor/truck/{crate}/tests/tolerance_{crate.replace('truck-', '')}.rs")
    print("read_allow:\n  - vendor/truck/truck-base/src/tolerance.rs")
    print("tests_required:")
    print(f"  - every_migrated_{crate.replace('truck-', '')}_site_is_marked")
    print("budget:      {turns: 70, ctx_tokens: 150000}")
    print(f"census_fragment: {crate}")
    print(f"unscaled_legacy_budget: {len(fns)}")
    print("anchors:")
    for i, f in enumerate(files, 1):
        rel = f.replace('\\', '/')
        cmd = f"grep -cE '\\\\.near\\\\(|so_small\\\\(|TOLERANCE' {rel}"
        got, _ = run_anchor(cmd)
        print(f"  - {{id: A{i}, expect: {got}, cmd: \"{cmd}\"}}")
    print("```\n")
    print(f"## The sites — {len(live)} migrate, {len(fns)} contexts\n")
    print("Line numbers are provenance for a human reader; locate by the enclosing symbol.\n")
    for f in files:
        rows = [x for x in live if x['file'] == f]
        if not rows:
            continue
        print(f"**`{f.split('/')[-1]}`**\n")
        print("| enclosing fn | line | code | class and why | write instead |")
        print("|---|---|---|---|---|")
        for s in rows:
            expr = str(s['expression']).replace('|', '\\|').strip()
            # A row a human has reviewed carries the decision in `review`, and a
            # worker that cannot see it will relitigate what the review settled.
            # `confidence: low` is a question; a review is its answer, so the
            # flag is dropped once one exists.
            note = s.get('review')
            flag = (f" **REVIEWED — {note}**" if note else
                    ' **(low confidence — REVIEW)**' if s.get('confidence') == 'low' else '')
            rw = str(s.get('proposed_rewrite') or '').replace('|', '\\|').strip()
            rw = f"`{rw}`" if rw else '(see the decisions above)'
            print(f"| `{s['symbol']}` | {s['line']} | `{expr}` | **`{s['classification']}`**"
                  f" — {s.get('reason', '')}{flag} | {rw} |")
        print()

    # Everything below is after the heading `packet_contexts` stops at, so no
    # row here can pad a budget. That is deliberate and load-bearing.
    if deferred:
        print(f"## Not in this packet — {len(deferred)} deferrals: a FIXME and nothing else\n")
        print("These sites are real and their line numbers resolve. You **leave the code")
        print("exactly as it is** and add one marker comment on the line above each. Do")
        print("not introduce a `ToleranceCtx` for a function that has only deferrals —")
        print("a FIXME is a comment and costs no context.\n")
        for f in sorted({s['file'] for s in deferred}):
            print(f"**`{f.split('/')[-1]}`**\n")
            print("| enclosing fn | line | code | marker |")
            print("|---|---|---|---|")
            for s in [x for x in deferred if x['file'] == f]:
                expr = str(s['expression']).replace('|', '\\|').strip()
                code = s.get('reason_code', 'DEFERRED')
                print(f"| `{s['symbol']}` | {s['line']} | `{expr}` | "
                      f"`// FIXME(BG-TOL-001, {code})` — {s.get('reason', '')} |")
            print()
    if excluded:
        print(f"## Not in this packet — {len(excluded)} excluded, no marker\n")
        for s in excluded:
            print(f"- `{s['file'].split('/')[-1]}:{s['line']}` — {s.get('reason','')}")
        print()
    if low:
        print(f"<!-- {len(low)} low-confidence row(s) above. Review each against the")
        print("     source before dispatching; that is the half V10 cannot check. -->")


def main():
    # --skeleton writes em dashes; on Windows stdout defaults to the console
    # codepage and `--check` then dies with UnicodeDecodeError reading back
    # the file `--skeleton` just produced. Producer-side fix.
    try:
        sys.stdout.reconfigure(encoding='utf-8')
    except (AttributeError, OSError):
        pass
    ap = argparse.ArgumentParser()
    ap.add_argument('--check')
    ap.add_argument('--check-all', action='store_true')
    ap.add_argument('--skeleton')
    ap.add_argument('--id')
    ap.add_argument('--crate')
    args = ap.parse_args()

    if args.skeleton:
        if not (args.id and args.crate):
            sys.exit("--skeleton needs --id and --crate")
        skeleton(args.skeleton, args.id, args.crate)
        return

    targets = []
    if args.check_all:
        targets = sorted((REPO_ROOT / 'loop' / 'packets').glob('*.md'))
    elif args.check:
        targets = [Path(args.check)]
    else:
        sys.exit("nothing to do: pass --check, --check-all or --skeleton")

    failed = 0
    for t in targets:
        print(f"{t.name}:")
        problems = check(t)
        for p in problems:
            print(f"  MISMATCH {p}")
        if problems:
            failed += 1
    if failed:
        print(f"\n{failed} packet(s) with stale claims. A mismatch is a stop condition (H-8), "
              "not a nuisance: fix the packet, or the tree moved and the packet must be re-scoped.")
        sys.exit(1)
    print("\nall checked claims hold.")


if __name__ == '__main__':
    main()
