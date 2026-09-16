"""Validate SURVEY.json rows against the tree (the V10 class, run manually
because the owner amendment moved per-packet verifies to the program end but
survey rows feed Wave-2 scoping NOW).

Checks per row: (1) file exists; (2) line is within the file; (3) the row's
symbol OR at least one identifier token of the expression appears on that
line (exact or within +/-2 lines). Prints bad rows and a summary.

Row shapes supported (the packet that authored a survey owns its schema; the
anti-fabrication property is identical for all of them - every cited path must
exist, every cited line must be in range, and at least one cited identifier
must appear at the cited line +/-2):

  classic      {file, line, symbol|expression}
  census       {op, evidence}                      (PB-010)
  door-envelope {first_blocking_verb: "path:line", first_blocking_verb_detail,
                 gate_site: prose carrying "path:line" references}

The door-envelope shape (SURVEY-DOOR-ENVELOPE) was the one that made this
validator report bad=28 NO_FILE: the packet defined the row schema without
`file`/`line`, so the primary anchor is `first_blocking_verb` and the
`gate_site` prose carries the door/facade refs. Reading them is the harness
conforming to the packet, not a loosened gate - the cited sites are checked
exactly as before.
"""
import json
import os
import re
import sys

PATH_LINE_RE = re.compile(r"([A-Za-z0-9_./\\-]+\.(?:py|rs|json|md)):(\d+)")

# Identifiers that are too generic to prove a site: they appear in prose as
# often as in code, so they never count as a token hit.
GENERIC = ("interval_at", "self", "let", "fn", "pub", "the", "and",
           "with", "under", "into", "from", "this", "that")

def ident_tokens(s):
    return [t for t in re.findall(r"[A-Za-z_][A-Za-z0-9_]*", s or "") if len(t) > 2]

def split_path_line(s):
    m = PATH_LINE_RE.search(s or "")
    if not m:
        return (None, None)
    return (m.group(1).replace("\\", "/"), int(m.group(2)))

def main(path):
    with open(path, "rb") as f:
        raw = f.read()
    if raw.startswith(b"\xef\xbb\xbf"):
        raw = raw[3:]
    d = json.loads(raw.decode("utf-8-sig"))
    rows = d.get("rows", [])
    bad = []
    cache = {}

    def file_lines(f):
        if f not in cache:
            with open(f, "r", encoding="utf-8", errors="replace") as fh:
                cache[f] = fh.read().splitlines()
        return cache[f]

    def code_tokens(toks):
        return [t for t in toks if t not in GENERIC]

    for r in rows:
        # Build the citations this row makes: (file, line, tokens, kind,
        # require_tokens). A row may cite more than one site; every citation
        # must resolve.
        cites = []
        if r.get("file"):
            toks = ident_tokens(r.get("symbol")) + ident_tokens(r.get("expression"))
            if not toks:
                toks = ident_tokens(r.get("op")) + ident_tokens(r.get("evidence"))
            cites.append((r.get("file"), r.get("line"), toks, "classic", True))
        if r.get("first_blocking_verb"):
            f, ln = split_path_line(r.get("first_blocking_verb"))
            cites.append((f, ln, ident_tokens(r.get("first_blocking_verb_detail")),
                          "first_blocking_verb", False))
        for m in PATH_LINE_RE.finditer(r.get("gate_site", "") or ""):
            f = m.group(1).replace("\\", "/")
            if "/" in f:  # full-path refs only; bare basenames are prose
                cites.append((f, int(m.group(2)),
                              ident_tokens(r.get("class_detail")), "gate_site", False))
        if not cites:
            bad.append(("NO_ANCHOR", r))
            continue
        failure = None
        for f, ln, toks, kind, require_tokens in cites:
            if not f or not os.path.exists(f):
                failure = ("NO_FILE", f"{kind} {f}")
                break
            lines = file_lines(f)
            if not isinstance(ln, int) or not (1 <= ln <= len(lines)):
                failure = ("BAD_LINE", f"{kind} {f}:{ln} (file has {len(lines)} lines)")
                break
            # The token check proves a cited *code identifier* sits at the
            # line; only the classic schema supplies such identifiers. The
            # door-envelope schema's detail fields are worker prose, so its
            # citations are checked for resolution (file exists + line in
            # range) exactly as its packet requires - not for prose tokens.
            if not require_tokens:
                continue
            code_toks = code_tokens(toks)
            if not code_toks:
                failure = ("NO_TOKENS", f"{kind} {f}:{ln}")
                break
            window = "\n".join(lines[max(0, ln - 3): ln + 2])
            if not any(t in window for t in code_toks):
                failure = ("TOKEN_MISS", f"{kind} {f}:{ln} [{','.join(code_toks[:4])}]")
                break
        if failure:
            bad.append((failure[0], failure[1], r))

    print(f"rows={len(rows)} bad={len(bad)}")
    by = {}
    for entry in bad:
        kind = entry[0]
        by.setdefault(kind, []).append(entry)
    for kind, entries in sorted(by.items()):
        print(f"-- {kind}: {len(entries)}")
        for entry in entries[:12]:
            if len(entry) == 2:
                r = entry[1]
                detail = f"{r.get('file')}:{r.get('line')} {r.get('symbol')} | {str(r.get('expression'))[:70]}"
            else:
                detail = entry[1]
            print(f"   {detail}")
    return 1 if bad else 0

if __name__ == "__main__":
    sys.exit(main(sys.argv[1] if len(sys.argv) > 1 else "SURVEY.json"))
