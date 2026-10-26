#!/usr/bin/env python3
"""claims_check - structural check of the STATE claim register.

ORCHESTRATOR.md "Program epistemics: K1 applied to the loop" defines the
register forms. This script checks STRUCTURE only - it cannot tell whether a
lemma holds or an artifact says what the claim says. It catches the class
where a claim is filed at a strength its certificate does not carry:

- C_FORM        C-n carries ⊢ and a Proven certificate M[...] | R[...] | I[...].
- M_ARTIFACT    an M certificate names an artifact that exists on disk (bare
                names resolve under loop/results/). 2026-10-25: the M1/M2
                probe readings were filed Proven M[stderr of ...] with no
                artifact - console output transcribed into STATE.
- R_FILE        an R certificate names a file that exists; a file changed
                since the certificate's SHA is reported stale (re-read it).
- I_MEET        an inference names its lemma, and a Proven conclusion cites
                no Inconclusive (H) premise - the verdict is the meet.
- D_FORM        D-n carries ✗ and a Disproven counterexample or "by <C/D-n>".
- H_FORM        H-n carries ? with Inconclusive(...) and a falsifier.
- B_PREMISES    B-n premises (after ⇐) resolve; any H premise makes it a bet,
                and the entry must say so.
- IDS           no duplicate ids; every cited id is defined.

Usage: python loop/claims_check.py [STATE.md]   exit 1 on any error.
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SECTION_LABELS = ("**Facts", "**Refuted", "**Open", "**Decisions")
ENTRY = re.compile(r"^([CDHB])-(\d+)\s+(.*)$")
CITE = re.compile(r"\b([CDHB])-(\d+)\b")
FILE_TOKEN = re.compile(r"([\w./\\-]+\.(?:rs|md|py|json|jsonl|toml|log|txt))")


def register_lines(text):
    lines = text.splitlines()
    start = next((i for i, l in enumerate(lines) if l.startswith("## CLAIM REGISTER")), None)
    if start is None:
        return None, []
    out = []
    for l in lines[start:]:
        if l.startswith("**") and not l.startswith(SECTION_LABELS) and out:
            break
        out.append(l)
    return lines[start], out


def parse_entries(lines):
    entries, current, fenced = [], None, False
    for l in lines:
        if l.strip().startswith("```"):
            fenced = not fenced
            current = None
            continue
        if not fenced:
            continue
        m = ENTRY.match(l)
        if m:
            current = {"kind": m.group(1), "id": f"{m.group(1)}-{m.group(2)}", "lines": [m.group(3)]}
            entries.append(current)
        elif current is not None:
            current["lines"].append(l.strip())
    for e in entries:
        e["head"] = e["lines"][0]
        e["body"] = " ".join(e["lines"])
    return entries


def bracketed(body, tag):
    """Every `tag[...]` span, with nested brackets balanced."""
    spans, i = [], 0
    while True:
        i = body.find(tag + "[", i)
        if i < 0:
            return spans
        if i > 0 and (body[i - 1].isalnum() or body[i - 1] == "_"):
            i += 1
            continue
        depth, j = 0, i + len(tag)
        while j < len(body):
            depth += {"[": 1, "]": -1}.get(body[j], 0)
            if depth == 0:
                break
            j += 1
        spans.append(body[i + len(tag) + 1 : j])
        i = j


def git(*args):
    return subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True)


_tracked = None


def resolve(token, results_fallback=False):
    global _tracked
    token = token.replace("\\", "/")
    if (ROOT / token).exists():
        return token, None
    if results_fallback and (ROOT / "loop/results" / token).exists():
        return f"loop/results/{token}", None
    if _tracked is None:
        _tracked = git("ls-files").stdout.splitlines()
    hits = [p for p in _tracked if p == token or p.endswith("/" + token)]
    if len(hits) == 1:
        return hits[0], None
    return None, ("ambiguous: " + ", ".join(hits[:4])) if hits else "not found"


def main():
    path = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "loop/STATE.md"
    header, lines = register_lines(path.read_text(encoding="utf-8"))
    errors, warnings = [], []
    if header is None:
        print(f"claims_check: no '## CLAIM REGISTER' in {path}")
        return 1
    m = re.search(r"All R certificates below are at (\w+)", "\n".join(lines))
    default_r_sha = m.group(1) if m else None

    entries = parse_entries(lines)
    defined = {}
    for e in entries:
        if e["id"] in defined:
            errors.append(f"{e['id']}: IDS duplicate id")
        defined[e["id"]] = e

    def cited_ok(e, ids, rule):
        for kind, num in ids:
            cid = f"{kind}-{num}"
            if cid not in defined:
                errors.append(f"{e['id']}: {rule} cites undefined {cid}")

    for e in entries:
        eid, head, body = e["id"], e["head"], e["body"]
        if e["kind"] == "C":
            if not head.startswith("⊢"):
                errors.append(f"{eid}: C_FORM missing ⊢")
            if "Proven" not in body:
                errors.append(f"{eid}: C_FORM no Proven certificate")
                continue
            cert = body[body.index("Proven") :]
            ms, rs, is_ = bracketed(cert, "M"), bracketed(cert, "R"), bracketed(cert, "I")
            if not (ms or rs or is_):
                errors.append(f"{eid}: C_FORM Proven without M[...] | R[...] | I[...]")
            for span in ms:
                first = re.split(r"[;\s]", span.strip(), maxsplit=1)[0]
                if re.search(r"stderr|stdout|console", first, re.I):
                    errors.append(f"{eid}: M_ARTIFACT console output is not an artifact: {first}")
                    continue
                hit, why = resolve(first, results_fallback=True)
                if hit is None:
                    errors.append(f"{eid}: M_ARTIFACT {first} {why}")
                if ";" not in span:
                    warnings.append(f"{eid}: M_ARTIFACT no command/sha after the artifact")
            for span in rs + [s for i in is_ for s in bracketed(i, "R")]:
                sha = re.search(r"@\s*(\w{7,40})", span)
                sha = sha.group(1) if sha else default_r_sha
                for token in FILE_TOKEN.findall(span):
                    hit, why = resolve(token)
                    if hit is None:
                        errors.append(f"{eid}: R_FILE {token} {why}")
                    elif sha and git("diff", "--quiet", sha, "HEAD", "--", hit).returncode == 1:
                        warnings.append(f"{eid}: R_FILE {hit} changed since {sha} - re-read")
            for span in is_:
                if "lemma" not in span:
                    errors.append(f"{eid}: I_MEET inference names no lemma")
                ids = CITE.findall(span)
                cited_ok(e, ids, "I_MEET")
                for kind, num in ids:
                    if kind == "H":
                        errors.append(f"{eid}: I_MEET Proven conclusion cites Inconclusive H-{num}")
        elif e["kind"] == "D":
            if not head.startswith("✗"):
                errors.append(f"{eid}: D_FORM missing ✗")
            if "Disproven" not in body:
                errors.append(f"{eid}: D_FORM no Disproven counterexample")
            elif not (bracketed(body, "M") or re.search(r"Disproven\s+by\s+[CD]-\d+", body)):
                errors.append(f"{eid}: D_FORM Disproven needs M[...] or 'by C-n'")
            cited_ok(e, CITE.findall(body), "D_FORM")
        elif e["kind"] == "H":
            if head.startswith("?"):
                if "Inconclusive" not in body:
                    errors.append(f"{eid}: H_FORM missing Inconclusive(...)")
                if "falsifier" not in body:
                    errors.append(f"{eid}: H_FORM names no falsifier")
            elif not CITE.search(head):
                errors.append(f"{eid}: H_FORM status note without ? must cite the claim it defers to")
            cited_ok(e, CITE.findall(body), "H_FORM")
        elif e["kind"] == "B":
            if head.startswith("✓"):
                cited_ok(e, CITE.findall(body), "B_PREMISES")
                continue
            if not head.startswith("▷"):
                errors.append(f"{eid}: B_PREMISES missing ▷ (or ✓ when executed)")
            premise_line = next((l for l in e["lines"] if "⇐" in l), None)
            if premise_line is None:
                errors.append(f"{eid}: B_PREMISES no ⇐ premises")
                continue
            ids = CITE.findall(premise_line.split("⇐", 1)[1])
            cited_ok(e, ids, "B_PREMISES")
            if any(k == "H" for k, _ in ids) and "bet" not in body:
                errors.append(f"{eid}: B_PREMISES rests on an H premise but is not marked a bet")

    errors, warnings = list(dict.fromkeys(errors)), list(dict.fromkeys(warnings))
    for w in warnings:
        print("warn ", w)
    for x in errors:
        print("ERROR", x)
    print(f"claims_check: {len(entries)} claims, {len(errors)} errors, {len(warnings)} warnings")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
