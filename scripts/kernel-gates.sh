#!/usr/bin/env bash
# Kernel gates. Enforce H-1/H-3/H-4, unscaled_legacy ratchet, and N1-N3
# determinism invariants on NEW/changed kernel code relative to a baseline ref.
#
# Paths covered:
#   - GATE-1..GATE-3: vendor/truck/** (H-1, H-3, H-4)
#   - GATE-4:         vendor/truck/*/src/* (unscaled_legacy ratchet)
#   - GATE-5 (N1):    vendor/truck/truck-shapeops/, vendor/truck/truck-certified/,
#                     truck123d/src/ (no par_iter().sum() / unordered parallel reductions)
#   - GATE-6 (N2/N3): vendor/truck/truck-shapeops/, vendor/truck/truck-certified/,
#                     truck123d/src/ (no nondeterministic HashMap/FxHashMap/HashSet/
#                     FxHashSet/hashbrown iteration without sorting or BTreeMap/BTreeSet)
#   - GATE-7:         vendor/truck/*/src/*.rs, truck123d/src/*.rs
#                     (.expect() ceiling ratchet anchored at 73173529)
#   - GATE-8:         vendor/truck/*/src/*.rs, truck123d/src/*.rs
#                     (#[allow(...)] / #![allow(...)] ceiling ratchet anchored at 73173529)
#
# Every gate is diff-based against a baseline ref, so pre-existing violations
# in the baseline are never flagged.
#
# Self-removing vendoring exclusion:
#   While the baseline ref does NOT contain vendor/truck/ (the P-1 vendoring
#   commit has not yet landed there), the whole vendored tree is an upstream
#   snapshot being moved in, not new kernel code, so the gates are no-ops.
#   Once the baseline contains vendor/truck/, the exclusion disappears and
#   kernel edits to the tree are gated normally.
#
# Usage: kernel-gates.sh <baseline-ref>
#   baseline-ref: commit the diff is computed against (merge-base for PRs,
#                 the pushed-to HEAD's parent for push builds).
#
# Exit code 0 = gates pass; 1 = a gate failed; 2 = usage error.
set -euo pipefail

base="${1:-}"
if [ -z "$base" ] || ! git rev-parse --verify "$base" >/dev/null 2>&1; then
    echo "usage: kernel-gates.sh <baseline-ref>" >&2
    exit 2
fi

# The kernel tree is vendor/truck/. Only gateable once the baseline contains it
# (i.e. the vendoring move has landed); before that the tree is an upstream
# snapshot being moved in, not new kernel code, and the gates are no-ops.
if ! git cat-file -e "$base:vendor/truck" 2>/dev/null; then
    echo "kernel-gates: baseline does not contain vendor/truck/ (vendoring not landed); gates are no-ops."
    exit 0
fi

# Added lines in kernel *.rs files relative to the baseline. Filters out the
# '+++ b/path' headers git emits. Pass --skip-tests to omit pure test files
# (*_tests.rs, */tests.rs).
added_rs_lines() {
    local skip_tests=0
    if [ "${1:-}" = "--skip-tests" ]; then
        skip_tests=1
    fi
    git diff --unified=0 "$base"...HEAD -- 'vendor/truck' \
        | awk -v skip_tests="$skip_tests" '
            /^\+\+\+ b\// {
                path = substr($0, 7)
                keep = (path ~ /^vendor\/truck\/.*\.rs$/)
                if (keep && skip_tests && (path ~ /_tests\.rs$/ || path ~ /\/tests\.rs$/)) {
                    keep = 0
                }
                next
            }
            /^\+\+\+ / { keep = 0; next }
            keep && /^\+/ { print }
          '
}

# Kernel .rs files newly added relative to the baseline (not present in base
# tree).
new_rs_files() {
    # NOTE (session 42): the previous pathspec form
    # `git diff -- vendor/truck -- '*.rs'` does NOT filter — the second
    # `--` is not a second separator, so every new vendor file (including
    # data files like proptest-regressions/*.txt) leaked into GATE-1 and
    # misfired on non-Rust content. Filter the extension explicitly.
    git diff --name-status -M "$base"...HEAD -- 'vendor/truck' \
        | awk -F'\t' '
            $1 ~ /^A/ && $2 ~ /\.rs$/ { print $2 }
            $1 ~ /^R/ && $3 ~ /\.rs$/ { print $3 "\t" $2 }
          ' \
        | while IFS= read -r entry; do
            case "$entry" in
                *$'\t'*)
                    # Rename destination (session 46): absent at base by
                    # definition, but a rename whose SOURCE existed at base
                    # is relocated baseline code, not new code — GATE-1's own
                    # header disclaims pre-existing baseline content, and
                    # BG-CK-P0-CRATE's 53 moved modules (252 grandfathered
                    # unwraps) must not be force-fitted with an H-1 deny
                    # their source never carried.
                    f=${entry%%$'\t'*}; src=${entry#*$'\t'}
                    if git cat-file -e "$base:$src" 2>/dev/null; then
                        continue
                    fi
                    printf '%s\n' "$f"
                    ;;
                *)
                    f=$entry
                    if ! git cat-file -e "$base:$f" 2>/dev/null; then
                        printf '%s\n' "$f"
                    fi
                    ;;
            esac
        done
}

fail=0

# ---------------------------------------------------------------------------
# Gate 1 (P-3): every NEW kernel module declares the H-1 lint denials.
# The deny attribute is the per-module contract; clippy enforces it once
# declared. `#[allow]` must carry an inline justification comment on the same
# line or immediately above it.
# ---------------------------------------------------------------------------
if new=$(new_rs_files); then
    if [ -n "$new" ]; then
        while IFS= read -r f; do
            case "$f" in
                *_tests.rs|*/tests.rs) continue ;;
            esac
            if ! grep -q 'clippy::unwrap_used' "$f"; then
                echo "GATE-1: new kernel module $f does not deny clippy::unwrap_used (H-1)." >&2
                fail=1
            fi
        done <<<"$new"
    fi
fi

# ---------------------------------------------------------------------------
# Gate 2 (H-3): no bare absolute length literals in added kernel predicate
# lines. Catches the S-2 class: a literal 1e-6-class tolerance compared
# against a model-space length. Dimensionless comparisons are permitted and
# must name the quantity in a comment; lines may opt out with a `// H-3`
# marker.
# ---------------------------------------------------------------------------
literals=$(added_rs_lines --skip-tests | grep -E '[^a-zA-Z0-9_]1(\.0+)?e-0?[0-9]+' || true)
if [ -n "$literals" ]; then
    # Drop lines that carry an explicit H-3 opt-out comment.
    allowed=$(printf '%s\n' "$literals" | grep '// H-3' || true)
    violations=$(comm -23 <(printf '%s\n' "$literals" | sort -u) <(printf '%s\n' "$allowed" | sort -u) || true)
    if [ -n "$violations" ]; then
        echo "GATE-2 (H-3): bare absolute length literal in added kernel code:" >&2
        printf '%s\n' "$violations" >&2
        echo "  Move the comparison through ToleranceCtx, or mark the line '// H-3'." >&2
        fail=1
    fi
fi

# ---------------------------------------------------------------------------
# Gate 3 (H-4): no debug_new and no cfg!(debug_assertions)-dependent semantics
# in added kernel lines. The audit (F-7) bans the debug-vs-release validity
# split.
# ---------------------------------------------------------------------------
debug_hits=$(added_rs_lines | grep -E '\bdebug_new\b|cfg!\(debug_assertions\)' || true)
if [ -n "$debug_hits" ]; then
    echo "GATE-3 (H-4): debug_new or cfg!(debug_assertions) in added kernel code:" >&2
    printf '%s\n' "$debug_hits" >&2
    fail=1
fi

# ---------------------------------------------------------------------------
# Gate 4 (BG-TOL-001): the unscaled_legacy ratchet.
#
# ToleranceCtx::unscaled_legacy() is the Stage-A migration scaffold: it returns
# model_scale = 1.0, so a site migrated onto it keeps the legacy absolute
# tolerance and buys only the model/param judgement. Stage B replaces each one
# with a context carrying a real model scale. BG-TOL-001 is not discharged
# until none are left.
#
# A scaffold nobody removes is a permanent absolute tolerance -- the exact bug
# the item exists to kill -- so the count is ratcheted rather than trusted. It
# may never exceed the recorded ceiling, and the ceiling only ever moves down,
# which a Stage-B packet does explicitly in the same commit that removes the
# calls. Banning the constructor outright is not an option: that would ban
# Stage A, which is the only shardable way to make the judgement at all.
#
# Counted in production sources only (vendor/truck/*/src/**), excluding the
# file that defines it -- its own definition, doc comments and unit tests are
# not debt. Whole-tree at HEAD, deliberately not diff-scoped: the quantity
# under control is the total, and a diff-scoped version could not see a packet
# that added ten calls while another removed ten. HEAD, not the worktree, for
# the same reason the other gates read commits: V4 runs after the worker has
# committed, and an uncommitted call site is V0's business, not this gate's.
# ---------------------------------------------------------------------------
ceiling_file="scripts/unscaled_legacy_ceiling.txt"
if [ -f "$ceiling_file" ]; then
    ceiling=$(tr -cd '0-9' <"$ceiling_file")
    : "${ceiling:=0}"
    # `|| true` is load-bearing under `set -o pipefail`: git grep exits 1 when
    # it matches nothing, which is the healthy state here, and without it the
    # whole script died silently on a clean tree -- exit 1, no output, every
    # earlier gate unreported.
    legacy_count=$( { git grep -oh 'unscaled_legacy(' HEAD -- 'vendor/truck/*/src/*' \
        ':(exclude)vendor/truck/truck-base/src/tolerance.rs' 2>/dev/null || true; } | wc -l | tr -d ' ')
    : "${legacy_count:=0}"
    if [ "$legacy_count" -gt "$ceiling" ]; then
        echo "GATE-4 (BG-TOL-001): $legacy_count unscaled_legacy() call sites, ceiling is $ceiling." >&2
        echo "  unscaled_legacy is Stage-A scaffolding carrying the legacy absolute tolerance." >&2
        echo "  If this packet is a Stage-A migration shard, raise the ceiling in $ceiling_file" >&2
        echo "  in the same commit and say in the message how many sites it covers." >&2
        echo "  Otherwise thread a real model_scale instead -- the ceiling is not a target." >&2
        fail=1
    else
        echo "kernel-gates: GATE-4 unscaled_legacy $legacy_count/$ceiling."
    fi
fi

# ---------------------------------------------------------------------------
# Gate 5 (N1) & Gate 6 (N2/N3): determinism gates on added/changed diff hunks
# across vendor/truck/truck-shapeops/, vendor/truck/truck-certified/, and
# truck123d/src/.
# ---------------------------------------------------------------------------
if ! python3 - "$base" <<'PYEOF'
import bisect
import re
import subprocess
import sys

base_ref = sys.argv[1]

TARGET_PREFIXES = (
    "vendor/truck/truck-shapeops/",
    "vendor/truck/truck-certified/",
    "truck123d/src/",
)
DIAGNOSTIC_ONLY_N2_N3_EXEMPT = {
    "vendor/truck/truck-shapeops/src/boolean/provenance.rs",
}

HASH_BASE = {"HashMap", "FxHashMap", "HashSet", "FxHashSet"}
BTREE_BASE = {"BTreeMap", "BTreeSet"}
PAR_STARTERS = {
    "par_iter", "par_iter_mut", "into_par_iter",
    "par_chunks", "par_chunks_exact", "par_chunks_mut", "par_chunks_exact_mut",
    "par_rchunks", "par_rchunks_exact", "par_rchunks_mut", "par_rchunks_exact_mut",
    "par_windows", "par_bridge", "par_lines", "par_split", "par_split_inclusive",
    "face_par_iter", "face_par_iter_mut", "face_into_par_iter",
    "edge_par_iter", "edge_par_iter_mut", "edge_into_par_iter",
    "vertex_par_iter",
}
PAR_REDUCTIONS = {"sum", "product", "reduce", "reduce_with", "try_reduce", "try_reduce_with"}
PAR_CONSUMERS = PAR_REDUCTIONS | {
    "collect", "for_each", "for_each_with", "for_each_init",
    "count", "any", "all", "find_any", "find_first", "find_last", "min", "max",
}
HASH_ITER_METHODS = {
    "iter", "keys", "values", "values_mut", "into_iter", "into_keys", "into_values", "drain",
}
SORT_METHODS = {
    "sort", "sort_unstable", "sort_by", "sort_by_key",
    "sort_unstable_by", "sort_unstable_by_key",
}
SAFE_QUERY_METHODS = {"any", "all", "count"}


def strip_rust_comments_and_strings(src: str) -> str:
    n = len(src)
    out = list(src)
    i = 0
    while i < n:
        ch = src[i]
        if ch == "/" and i + 1 < n and src[i + 1] == "/":
            out[i] = " "
            out[i + 1] = " "
            i += 2
            while i < n and src[i] != "\n":
                out[i] = " "
                i += 1
            continue
        if ch == "/" and i + 1 < n and src[i + 1] == "*":
            depth = 1
            out[i] = " "
            out[i + 1] = " "
            i += 2
            while i < n and depth > 0:
                if src[i] == "/" and i + 1 < n and src[i + 1] == "*":
                    depth += 1
                    out[i] = " "
                    out[i + 1] = " "
                    i += 2
                elif src[i] == "*" and i + 1 < n and src[i + 1] == "/":
                    depth -= 1
                    out[i] = " "
                    out[i + 1] = " "
                    i += 2
                else:
                    if src[i] != "\n":
                        out[i] = " "
                    i += 1
            continue
        if ch == "r" and (
            i == 0
            or not (src[i - 1].isalnum() or src[i - 1] == "_")
            or (
                i >= 1
                and src[i - 1] in "bc"
                and (i == 1 or not (src[i - 2].isalnum() or src[i - 2] == "_"))
            )
        ):
            j = i + 1
            hashes = 0
            while j < n and src[j] == "#":
                hashes += 1
                j += 1
            if j < n and src[j] == '"':
                j += 1
                while j < n:
                    if src[j] == '"':
                        k = j + 1
                        h = 0
                        while k < n and h < hashes and src[k] == "#":
                            h += 1
                            k += 1
                        if h == hashes:
                            for p in range(i + 1 + hashes + 1, j):
                                if out[p] != "\n":
                                    out[p] = " "
                            j = k
                            break
                    j += 1
                i = j
                continue
        if ch == '"':
            j = i + 1
            while j < n:
                if src[j] == "\\":
                    if j + 1 < n:
                        if out[j] != "\n":
                            out[j] = " "
                        if out[j + 1] != "\n":
                            out[j + 1] = " "
                        j += 2
                        continue
                if src[j] == '"':
                    j += 1
                    break
                if out[j] != "\n":
                    out[j] = " "
                j += 1
            i = j
            continue
        if ch == "'" and i + 2 < n:
            if src[i + 1] == "\\":
                end = src.find("'", i + 2)
                if end != -1 and end - i <= 12 and "\n" not in src[i:end]:
                    for p in range(i + 1, end):
                        out[p] = " "
                    i = end + 1
                    continue
            elif src[i + 2] == "'" and src[i + 1] != "\n":
                out[i + 1] = " "
                i += 3
                continue
        i += 1
    return "".join(out)


def tokenize_rust(stripped: str):
    line_starts = [0]
    for idx, ch in enumerate(stripped):
        if ch == "\n":
            line_starts.append(idx + 1)

    def line_of(pos: int) -> int:
        return bisect.bisect_right(line_starts, pos)

    tokens = []
    n = len(stripped)
    i = 0
    while i < n:
        ch = stripped[i]
        if ch.isspace():
            i += 1
            continue
        if ch.isalpha() or ch == "_":
            j = i + 1
            while j < n and (stripped[j].isalnum() or stripped[j] == "_"):
                j += 1
            tokens.append(("IDENT", stripped[i:j], i, j, line_of(i)))
            i = j
            continue
        if ch.isdigit():
            j = i + 1
            while j < n and (stripped[j].isalnum() or stripped[j] in "_."):
                j += 1
            tokens.append(("NUM", stripped[i:j], i, j, line_of(i)))
            i = j
            continue
        two = stripped[i:i + 2]
        if two in ("::", "->", "=>", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "==", "!=", "<=", ">=", "&&", "||", ".."):
            tokens.append(("OP", two, i, i + 2, line_of(i)))
            i += 2
            continue
        tokens.append(("OP", ch, i, i + 1, line_of(i)))
        i += 1

    match_pair = {}
    stack = []
    pairs = {"(": ")", "{": "}", "[": "]"}
    for idx, tok in enumerate(tokens):
        t = tok[1]
        if t in pairs:
            stack.append((idx, pairs[t]))
        elif t in (")", "}", "]"):
            if stack and stack[-1][1] == t:
                open_idx, _ = stack.pop()
                match_pair[open_idx] = idx
                match_pair[idx] = open_idx
    return tokens, match_pair


def skip_turbofish(tokens, match_pair, idx: int) -> int:
    n = len(tokens)
    if idx + 1 < n and tokens[idx][1] == "::" and tokens[idx + 1][1] == "<":
        depth = 1
        j = idx + 2
        while j < n and depth > 0:
            t = tokens[j][1]
            if t in ("(", "{", "[") and j in match_pair:
                j = match_pair[j] + 1
                continue
            if t == "<":
                depth += 1
            elif t == ">":
                depth -= 1
            j += 1
        return j
    return idx


def check_n1(path: str, src_lines: list[str], tokens, match_pair, added_lines: set[int]):
    violations = []
    seen_lines = set()
    n = len(tokens)
    scopes = [set()]

    def is_par_var(name: str) -> bool:
        return any(name in sc for sc in reversed(scopes))

    i = 0
    while i < n:
        t = tokens[i][1]
        if t == "{" and i in match_pair:
            scopes.append(set())
            i += 1
            continue
        if t == "}":
            if len(scopes) > 1:
                scopes.pop()
            i += 1
            continue

        if t == "let" and i + 2 < n:
            q = i + 2 if tokens[i + 1][1] == "mut" else i + 1
            if q < n and tokens[q][0] == "IDENT":
                vname = tokens[q][1]
                eq = q + 1
                while eq < n and tokens[eq][1] not in ("=", ";"):
                    if tokens[eq][1] in ("(", "{", "[") and eq in match_pair:
                        eq = match_pair[eq] + 1
                        continue
                    eq += 1
                if eq < n and tokens[eq][1] == "=":
                    semi = eq + 1
                    while semi < n and tokens[semi][1] != ";":
                        if tokens[semi][1] in ("(", "{", "[") and semi in match_pair:
                            semi = match_pair[semi] + 1
                            continue
                        semi += 1
                    has_par = False
                    consumed = False
                    p = eq + 1
                    while p < semi:
                        if tokens[p][1] == "." and p + 1 < semi and tokens[p + 1][0] == "IDENT":
                            mn = tokens[p + 1][1]
                            if mn in PAR_STARTERS:
                                has_par = True
                            elif has_par and mn in PAR_CONSUMERS:
                                consumed = True
                            a = skip_turbofish(tokens, match_pair, p + 2)
                            if a < semi and tokens[a][1] == "(" and a in match_pair:
                                p = match_pair[a] + 1
                                continue
                        p += 1
                    if has_par and not consumed:
                        scopes[-1].add(vname)

        if t == "." and i + 2 < n and tokens[i + 1][0] == "IDENT" and tokens[i + 1][1] in PAR_STARTERS:
            j = skip_turbofish(tokens, match_pair, i + 2)
            if j < n and tokens[j][1] == "(" and j in match_pair:
                k = match_pair[j] + 1
                while k + 1 < n and tokens[k][1] == "." and tokens[k + 1][0] == "IDENT":
                    m_tok = tokens[k + 1]
                    m_name = m_tok[1]
                    m_end = skip_turbofish(tokens, match_pair, k + 2)
                    if m_end < n and tokens[m_end][1] == "(" and m_end in match_pair:
                        call_close = match_pair[m_end]
                    else:
                        break
                    if m_name in PAR_REDUCTIONS:
                        if any(tokens[p][4] in added_lines for p in range(i, call_close + 1)):
                            ln = m_tok[4]
                            if ln not in seen_lines:
                                seen_lines.add(ln)
                                violations.append((path, ln, src_lines[ln - 1].strip()))
                        break
                    k = call_close + 1

        if tokens[i][0] == "IDENT" and is_par_var(tokens[i][1]) and i + 2 < n and tokens[i + 1][1] == ".":
            k = i + 1
            while k + 1 < n and tokens[k][1] == "." and tokens[k + 1][0] == "IDENT":
                m_tok = tokens[k + 1]
                m_name = m_tok[1]
                m_end = skip_turbofish(tokens, match_pair, k + 2)
                if m_end < n and tokens[m_end][1] == "(" and m_end in match_pair:
                    call_close = match_pair[m_end]
                else:
                    break
                if m_name in PAR_REDUCTIONS:
                    if any(tokens[p][4] in added_lines for p in range(i, call_close + 1)):
                        ln = m_tok[4]
                        if ln not in seen_lines:
                            seen_lines.add(ln)
                            violations.append((path, ln, src_lines[ln - 1].strip()))
                    break
                k = call_close + 1

        if t == "ParallelIterator" and i + 2 < n and tokens[i + 1][1] == "::" and tokens[i + 2][1] in PAR_REDUCTIONS:
            ln = tokens[i][4]
            if ln in added_lines and ln not in seen_lines:
                seen_lines.add(ln)
                violations.append((path, ln, src_lines[ln - 1].strip()))

        i += 1

    return violations


def classify_type_tokens(type_toks, hash_names: set[str], btree_names: set[str]) -> str:
    i = 0
    m = len(type_toks)
    while i < m:
        t = type_toks[i][1]
        if t in ("&", "mut"):
            i += 1
        elif t == "'" and i + 1 < m:
            i += 2
        else:
            break
    head = None
    while i < m:
        t = type_toks[i][1]
        if t == "::":
            i += 1
            continue
        if type_toks[i][0] == "IDENT":
            head = t
            i += 1
            if i < m and type_toks[i][1] == "::":
                continue
        break
    if head in hash_names:
        return "HASH"
    if head in btree_names:
        return "BTREE"
    if head == "Vec":
        return "VEC"
    return "OTHER"


def find_file_types_and_aliases(tokens, match_pair):
    hash_names = set(HASH_BASE)
    btree_names = set(BTREE_BASE)
    n = len(tokens)
    for i in range(n - 3):
        if tokens[i][1] == "as" and tokens[i + 1][0] == "IDENT" and i >= 1 and tokens[i - 1][0] == "IDENT":
            orig = tokens[i - 1][1]
            alias = tokens[i + 1][1]
            if orig in HASH_BASE:
                hash_names.add(alias)
            elif orig in BTREE_BASE:
                btree_names.add(alias)
        elif tokens[i][1] == "type" and tokens[i + 1][0] == "IDENT":
            alias = tokens[i + 1][1]
            j = i + 2
            while j < n and tokens[j][1] not in ("=", ";"):
                j += 1
            if j < n and tokens[j][1] == "=":
                k = j + 1
                while k < n and tokens[k][1] != ";":
                    k += 1
                kind = classify_type_tokens(tokens[j + 1:k], hash_names, btree_names)
                if kind == "HASH":
                    hash_names.add(alias)
                elif kind == "BTREE":
                    btree_names.add(alias)

    field_kinds = {}
    i = 0
    while i < n - 2:
        if tokens[i][1] == "struct" and tokens[i + 1][0] == "IDENT":
            j = i + 2
            while j < n and tokens[j][1] not in ("{", ";", "("):
                j += 1
            if j < n and tokens[j][1] == "{" and j in match_pair:
                close = match_pair[j]
                p = j + 1
                while p < close:
                    if tokens[p][1] == "#" and p + 1 < close and tokens[p + 1][1] == "[" and (p + 1) in match_pair:
                        p = match_pair[p + 1] + 1
                        continue
                    if tokens[p][1] in ("pub", "crate", "super"):
                        if p + 1 < close and tokens[p + 1][1] == "(" and (p + 1) in match_pair:
                            p = match_pair[p + 1] + 1
                            continue
                        p += 1
                        continue
                    if tokens[p][0] == "IDENT" and p + 1 < close and tokens[p + 1][1] == ":":
                        fname = tokens[p][1]
                        q = p + 2
                        while q < close and tokens[q][1] != ",":
                            if tokens[q][1] in ("(", "{", "[") and q in match_pair:
                                q = match_pair[q] + 1
                                continue
                            if tokens[q][1] == "<":
                                d = 1
                                q += 1
                                while q < close and d > 0:
                                    if tokens[q][1] == "<":
                                        d += 1
                                    elif tokens[q][1] == ">":
                                        d -= 1
                                    q += 1
                                continue
                            q += 1
                        kind = classify_type_tokens(tokens[p + 2:q], hash_names, btree_names)
                        field_kinds.setdefault(fname, set()).add(kind)
                        p = q + 1
                        continue
                    p += 1
                i = close + 1
                continue
        i += 1

    hash_fields = {f for f, ks in field_kinds.items() if ks == {"HASH"}}
    btree_fields = {f for f, ks in field_kinds.items() if ks == {"BTREE"}}

    hash_fns = set()
    btree_fns = set()
    for i in range(n - 4):
        if tokens[i][1] == "fn" and tokens[i + 1][0] == "IDENT":
            fname = tokens[i + 1][1]
            j = i + 2
            while j < n and tokens[j][1] not in ("(", "{", ";"):
                if tokens[j][1] == "<":
                    d = 1
                    j += 1
                    while j < n and d > 0:
                        if tokens[j][1] == "<":
                            d += 1
                        elif tokens[j][1] == ">":
                            d -= 1
                        j += 1
                    continue
                j += 1
            if j < n and tokens[j][1] == "(" and j in match_pair:
                p = match_pair[j] + 1
                if p < n and tokens[p][1] == "->":
                    q = p + 1
                    while q < n and tokens[q][1] not in ("{", ";", "where"):
                        q += 1
                    kind = classify_type_tokens(tokens[p + 1:q], hash_names, btree_names)
                    if kind == "HASH":
                        hash_fns.add(fname)
                    elif kind == "BTREE":
                        btree_fns.add(fname)

    return hash_names, btree_names, hash_fields, btree_fields, hash_fns, btree_fns


def lookup_var(scopes, name: str) -> str:
    for sc in reversed(scopes):
        if name in sc:
            return sc[name]
    return "OTHER"


def classify_rhs_expr(rhs_toks, scopes, hash_names, btree_names, hash_fields, btree_fields, hash_fns, btree_fns) -> str:
    if not rhs_toks:
        return "OTHER"
    for idx in range(len(rhs_toks) - 3):
        if rhs_toks[idx][1] == "collect" and rhs_toks[idx + 1][1] == "::" and rhs_toks[idx + 2][1] == "<":
            d = 1
            q = idx + 3
            while q < len(rhs_toks) and d > 0:
                if rhs_toks[q][1] == "<":
                    d += 1
                elif rhs_toks[q][1] == ">":
                    d -= 1
                q += 1
            k = classify_type_tokens(rhs_toks[idx + 3:q - 1], hash_names, btree_names)
            if k != "OTHER":
                return k
    i = 0
    while i < len(rhs_toks):
        if rhs_toks[i][0] == "IDENT":
            ident = rhs_toks[i][1]
            if i + 1 < len(rhs_toks) and rhs_toks[i + 1][1] == "::":
                if ident in hash_names:
                    return "HASH"
                if ident in btree_names:
                    return "BTREE"
                if ident == "Vec":
                    return "VEC"
                i += 2
                continue
            if i + 1 < len(rhs_toks) and rhs_toks[i + 1][1] == "(":
                if ident in hash_fns:
                    return "HASH"
                if ident in btree_fns:
                    return "BTREE"
            if ident == "vec" and i + 1 < len(rhs_toks) and rhs_toks[i + 1][1] == "!":
                return "VEC"
        break
    if len(rhs_toks) >= 4 and rhs_toks[0][0] == "IDENT" and rhs_toks[1][1] == "." and rhs_toks[2][1] == "entry":
        if lookup_var(scopes, rhs_toks[0][1]) == "BTREE":
            return "BTREE"
    return "OTHER"


def check_n2_n3(path: str, src_lines: list[str], tokens, match_pair, added_lines: set[int]):
    if path in DIAGNOSTIC_ONLY_N2_N3_EXEMPT:
        return []
    hash_names, btree_names, hash_fields, btree_fields, hash_fns, btree_fns = find_file_types_and_aliases(tokens, match_pair)
    n = len(tokens)
    scopes = [{}]
    violations = []
    seen_lines = set()
    pending_params = {}
    handled_for_tokens = set()

    def is_hash_expr_start(idx: int) -> tuple[bool, int, str]:
        if idx < n and tokens[idx][0] == "IDENT":
            name = tokens[idx][1]
            if idx + 1 < n and tokens[idx + 1][1] == "::":
                p = idx
                while p + 1 < n and tokens[p][0] == "IDENT" and tokens[p + 1][1] == "::":
                    if tokens[p][1] in hash_names:
                        q = skip_turbofish(tokens, match_pair, p + 1)
                        if q + 1 < n and tokens[q][1] == "::" and tokens[q + 1][0] == "IDENT":
                            r = skip_turbofish(tokens, match_pair, q + 2)
                            if r < n and tokens[r][1] == "(" and r in match_pair:
                                return True, match_pair[r] + 1, "inline"
                        return False, idx, ""
                    p += 2
            if idx + 2 < n and tokens[idx + 1][1] == "." and tokens[idx + 2][0] == "IDENT":
                fld = tokens[idx + 2][1]
                if fld in hash_fields:
                    return True, idx + 3, "field"
            if lookup_var(scopes, name) == "HASH":
                return True, idx + 1, "var"
        return False, idx, ""

    def scan_for_body_safe(body_open: int, body_close: int, iter_method: str, loop_vars: set[str], outer_scopes):
        local_names = set(loop_vars)
        btree_only = True
        vec_pushes = set()
        values_mut_clean = (iter_method == "values_mut")
        inner_scopes = [dict(s) for s in outer_scopes] + [{}]
        p = body_open + 1
        while p < body_close:
            t = tokens[p][1]
            if t == "{" and p in match_pair:
                inner_scopes.append({})
                p += 1
                continue
            if t == "}":
                if len(inner_scopes) > 1:
                    inner_scopes.pop()
                p += 1
                continue
            if t == "let":
                q = p + 1
                if q < body_close and tokens[q][1] == "mut":
                    q += 1
                if q < body_close and tokens[q][0] == "IDENT":
                    vname = tokens[q][1]
                    local_names.add(vname)
                    eq = q + 1
                    while eq < body_close and tokens[eq][1] not in ("=", ";"):
                        eq += 1
                    if eq < body_close and tokens[eq][1] == "=":
                        semi = eq + 1
                        while semi < body_close and tokens[semi][1] != ";":
                            if tokens[semi][1] in ("(", "{", "[") and semi in match_pair:
                                semi = match_pair[semi] + 1
                                continue
                            semi += 1
                        rk = classify_rhs_expr(
                            tokens[eq + 1:semi],
                            inner_scopes,
                            hash_names,
                            btree_names,
                            hash_fields,
                            btree_fields,
                            hash_fns,
                            btree_fns,
                        )
                        inner_scopes[-1][vname] = rk
                    else:
                        inner_scopes[-1][vname] = "OTHER"
            if t == "." and p + 1 < body_close and tokens[p + 1][0] == "IDENT" and p >= 1 and tokens[p - 1][0] == "IDENT":
                recv = tokens[p - 1][1]
                mname = tokens[p + 1][1]
                a = skip_turbofish(tokens, match_pair, p + 2)
                is_call = a < body_close and tokens[a][1] == "("
                if is_call and recv not in local_names:
                    rk = lookup_var(outer_scopes, recv)
                    if rk == "BTREE" and mname in ("insert", "entry"):
                        values_mut_clean = False
                    elif rk == "VEC" and mname == "push":
                        btree_only = False
                        values_mut_clean = False
                        vec_pushes.add(recv)
                    elif mname in ("get", "contains_key", "contains", "len", "is_empty"):
                        pass
                    else:
                        btree_only = False
                        values_mut_clean = False
                elif is_call and recv in local_names:
                    rk_loc = lookup_var(inner_scopes, recv)
                    if rk_loc == "BTREE" and mname in ("insert", "entry"):
                        values_mut_clean = False
                    elif iter_method == "values_mut" and recv in loop_vars:
                        pass
                    elif mname in ("iter", "iter_mut", "copied", "cloned", "len", "is_empty"):
                        pass
                    else:
                        btree_only = False
            if t in ("+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=") and p >= 1 and tokens[p - 1][0] == "IDENT":
                lhs = tokens[p - 1][1]
                if lhs not in local_names:
                    btree_only = False
                    values_mut_clean = False
            if (
                tokens[p][0] == "IDENT"
                and p + 1 < body_close
                and tokens[p + 1][1] == "("
                and (p == 0 or tokens[p - 1][1] not in (".", "::"))
            ):
                fn_nm = tokens[p][1]
                if fn_nm not in ("Some", "Ok", "Err") and fn_nm not in btree_names:
                    if iter_method != "values_mut":
                        btree_only = False
            p += 1

        if btree_only or values_mut_clean:
            return True, None
        if len(vec_pushes) == 1:
            return False, next(iter(vec_pushes))
        return False, None

    def is_sorted_shortly_after(var_name: str, start_idx: int, block_end: int) -> bool:
        p = start_idx
        stmts = 0
        while p < block_end and stmts < 8:
            t = tokens[p][1]
            if t == ";":
                stmts += 1
                p += 1
                continue
            if t in ("{", "}"):
                p += 1
                continue
            if tokens[p][0] == "IDENT" and tokens[p][1] == var_name:
                if p + 2 < block_end and tokens[p + 1][1] == "." and tokens[p + 2][0] == "IDENT":
                    mname = tokens[p + 2][1]
                    if mname in SORT_METHODS:
                        return True
                    if mname in ("len", "is_empty", "capacity"):
                        p += 3
                        continue
                    return False
                return False
            p += 1
        return False

    i = 0
    block_ends = [n]
    while i < n:
        tok = tokens[i]
        t = tok[1]

        if t == "fn" and i + 2 < n and tokens[i + 1][0] == "IDENT":
            j = i + 2
            while j < n and tokens[j][1] not in ("(", "{", ";"):
                if tokens[j][1] == "<":
                    d = 1
                    j += 1
                    while j < n and d > 0:
                        if tokens[j][1] == "<":
                            d += 1
                        elif tokens[j][1] == ">":
                            d -= 1
                        j += 1
                    continue
                j += 1
            if j < n and tokens[j][1] == "(" and j in match_pair:
                pclose = match_pair[j]
                p = j + 1
                new_params = {}
                while p < pclose:
                    if tokens[p][1] == "mut":
                        p += 1
                        continue
                    if tokens[p][0] == "IDENT" and p + 1 < pclose and tokens[p + 1][1] == ":":
                        pname = tokens[p][1]
                        q = p + 2
                        while q < pclose and tokens[q][1] != ",":
                            if tokens[q][1] in ("(", "{", "[") and q in match_pair:
                                q = match_pair[q] + 1
                                continue
                            if tokens[q][1] == "<":
                                d = 1
                                q += 1
                                while q < pclose and d > 0:
                                    if tokens[q][1] == "<":
                                        d += 1
                                    elif tokens[q][1] == ">":
                                        d -= 1
                                    q += 1
                                continue
                            q += 1
                        new_params[pname] = classify_type_tokens(tokens[p + 2:q], hash_names, btree_names)
                        p = q + 1
                        continue
                    p += 1
                pending_params = new_params

        if t == "{" and i in match_pair:
            scopes.append(pending_params)
            pending_params = {}
            block_ends.append(match_pair[i])
            i += 1
            continue
        if t == "}":
            if len(scopes) > 1:
                scopes.pop()
            if len(block_ends) > 1:
                block_ends.pop()
            i += 1
            continue

        if t == "let":
            q = i + 1
            if q < n and tokens[q][1] == "mut":
                q += 1
            if q < n and tokens[q][0] == "IDENT":
                vname = tokens[q][1]
                r = q + 1
                ann_kind = None
                if r < n and tokens[r][1] == ":":
                    r_end = r + 1
                    while r_end < n and tokens[r_end][1] not in ("=", ";"):
                        if tokens[r_end][1] in ("(", "{", "[") and r_end in match_pair:
                            r_end = match_pair[r_end] + 1
                            continue
                        if tokens[r_end][1] == "<":
                            d = 1
                            r_end += 1
                            while r_end < n and d > 0:
                                if tokens[r_end][1] == "<":
                                    d += 1
                                elif tokens[r_end][1] == ">":
                                    d -= 1
                                r_end += 1
                            continue
                        r_end += 1
                    ann_kind = classify_type_tokens(tokens[r + 1:r_end], hash_names, btree_names)
                    r = r_end
                if r < n and tokens[r][1] == "=":
                    semi = r + 1
                    while semi < n and tokens[semi][1] != ";":
                        if tokens[semi][1] in ("(", "{", "[") and semi in match_pair:
                            semi = match_pair[semi] + 1
                            continue
                        semi += 1
                    rhs_kind = classify_rhs_expr(
                        tokens[r + 1:semi],
                        scopes,
                        hash_names,
                        btree_names,
                        hash_fields,
                        btree_fields,
                        hash_fns,
                        btree_fns,
                    )
                    scopes[-1][vname] = ann_kind if (ann_kind and ann_kind != "OTHER") else rhs_kind
                else:
                    scopes[-1][vname] = ann_kind or "OTHER"

        if t == "for":
            p = i + 1
            while p < n and tokens[p][1] != "in":
                if tokens[p][1] in ("(", "{", "[") and p in match_pair:
                    p = match_pair[p] + 1
                    continue
                if tokens[p][1] == ";":
                    break
                p += 1
            if p < n and tokens[p][1] == "in":
                loop_vars = {
                    tokens[x][1]
                    for x in range(i + 1, p)
                    if tokens[x][0] == "IDENT" and tokens[x][1] != "mut"
                }
                q = p + 1
                while q < n and tokens[q][1] != "{":
                    if tokens[q][1] in ("(", "[") and q in match_pair:
                        q = match_pair[q] + 1
                        continue
                    if tokens[q][1] == ";":
                        break
                    q += 1
                if q < n and tokens[q][1] == "{" and q in match_pair:
                    body_open = q
                    body_close = match_pair[q]
                    k = p + 1
                    while k < body_open and tokens[k][1] in ("&", "mut"):
                        k += 1
                    is_h, after_root, _ = is_hash_expr_start(k)
                    if is_h:
                        iter_method = None
                        matched_iter = False
                        if after_root == body_open:
                            matched_iter = True
                            iter_method = "into_iter"
                        elif after_root + 1 < body_open and tokens[after_root][1] == "." and tokens[after_root + 1][1] in HASH_ITER_METHODS:
                            matched_iter = True
                            iter_method = tokens[after_root + 1][1]
                            handled_for_tokens.add(after_root)
                        if matched_iter:
                            hdr_hit = any(tokens[x][4] in added_lines for x in range(i, body_open + 1))
                            # For pre-existing `for` loops, only inspect if an added line inside the
                            # body introduces a write/push/call into an external sink.
                            body_write_hit = False
                            if not hdr_hit:
                                for x in range(body_open + 1, body_close):
                                    if tokens[x][4] in added_lines and tokens[x][1] in ("push", "extend", "push_str", "insert", "+=", "-="):
                                        body_write_hit = True
                                        break
                            if hdr_hit or body_write_hit:
                                safe, vec_dest = scan_for_body_safe(body_open, body_close, iter_method, loop_vars, scopes)
                                if not safe and vec_dest and is_sorted_shortly_after(vec_dest, body_close + 1, block_ends[-1]):
                                    safe = True
                                if not safe:
                                    ln = tokens[i][4]
                                    if ln not in seen_lines:
                                        seen_lines.add(ln)
                                        violations.append((path, ln, src_lines[ln - 1].strip()))

        if t == "." and i + 2 < n and tokens[i + 1][0] == "IDENT" and tokens[i + 1][1] in HASH_ITER_METHODS and i not in handled_for_tokens:
            mname = tokens[i + 1][1]
            recv_ok = False
            recv_start = i - 1
            if i >= 1 and tokens[i - 1][0] == "IDENT":
                rname = tokens[i - 1][1]
                if i >= 3 and tokens[i - 2][1] == "." and tokens[i - 3][0] == "IDENT":
                    if rname in hash_fields:
                        recv_ok = True
                        recv_start = i - 3
                elif i >= 2 and tokens[i - 2][1] in (".", "::"):
                    recv_ok = False
                elif lookup_var(scopes, rname) == "HASH":
                    recv_ok = True
                    recv_start = i - 1
            elif i >= 1 and tokens[i - 1][1] == ")" and (i - 1) in match_pair:
                open_p = match_pair[i - 1]
                cur_p = open_p - 1
                if cur_p >= 2 and tokens[cur_p][1] == ">":
                    d = 1
                    cur_p -= 1
                    while cur_p >= 0 and d > 0:
                        if tokens[cur_p][1] == ">":
                            d += 1
                        elif tokens[cur_p][1] == "<":
                            d -= 1
                        cur_p -= 1
                    if cur_p >= 0 and tokens[cur_p][1] == "::":
                        cur_p -= 1
                if cur_p >= 2 and tokens[cur_p][0] == "IDENT" and tokens[cur_p - 1][1] == "::":
                    cur_p -= 2
                    if cur_p >= 1 and tokens[cur_p][1] == ">":
                        d = 1
                        cur_p -= 1
                        while cur_p >= 0 and d > 0:
                            if tokens[cur_p][1] == ">":
                                d += 1
                            elif tokens[cur_p][1] == "<":
                                d -= 1
                            cur_p -= 1
                        if cur_p >= 0 and tokens[cur_p][1] == "::":
                            cur_p -= 1
                    if cur_p >= 0 and tokens[cur_p][0] == "IDENT" and tokens[cur_p][1] in hash_names:
                        recv_ok = True
                        recv_start = cur_p

            if recv_ok:
                j = skip_turbofish(tokens, match_pair, i + 2)
                if j < n and tokens[j][1] == "(" and j in match_pair:
                    chain_end = match_pair[j]
                    k = chain_end + 1
                    terminal_method = mname
                    collect_is_btree = False
                    while k + 1 < n and tokens[k][1] == "." and tokens[k + 1][0] == "IDENT":
                        cm = tokens[k + 1][1]
                        terminal_method = cm
                        c_after_tf = skip_turbofish(tokens, match_pair, k + 2)
                        if cm == "collect" and c_after_tf > k + 2:
                            tf_kind = classify_type_tokens(tokens[k + 4:c_after_tf - 1], hash_names, btree_names)
                            if tf_kind == "BTREE":
                                collect_is_btree = True
                        if c_after_tf < n and tokens[c_after_tf][1] == "(" and c_after_tf in match_pair:
                            chain_end = match_pair[c_after_tf]
                            k = chain_end + 1
                        else:
                            break
                    hit = any(tokens[p][4] in added_lines for p in range(recv_start, chain_end + 1))
                    if hit:
                        safe = False
                        if terminal_method in SAFE_QUERY_METHODS:
                            safe = True
                        elif terminal_method == "collect":
                            if collect_is_btree:
                                safe = True
                            else:
                                back = recv_start - 1
                                while back >= 0 and tokens[back][1] not in ("=", ";", "{", "}"):
                                    back -= 1
                                if back >= 1 and tokens[back][1] == "=":
                                    dest_var = None
                                    if tokens[back - 1][0] == "IDENT":
                                        dest_var = tokens[back - 1][1]
                                    else:
                                        p_let = back - 1
                                        while p_let >= 0 and tokens[p_let][1] not in ("let", ";", "{", "}"):
                                            p_let -= 1
                                        if p_let >= 0 and tokens[p_let][1] == "let":
                                            vn = p_let + 2 if (p_let + 1 < back and tokens[p_let + 1][1] == "mut") else p_let + 1
                                            if vn < back and tokens[vn][0] == "IDENT":
                                                dest_var = tokens[vn][1]
                                    if dest_var:
                                        if lookup_var(scopes, dest_var) == "BTREE":
                                            safe = True
                                        elif is_sorted_shortly_after(dest_var, chain_end + 1, block_ends[-1]):
                                            safe = True
                        if not safe:
                            ln = tokens[i][4]
                            if ln not in seen_lines:
                                seen_lines.add(ln)
                                violations.append((path, ln, src_lines[ln - 1].strip()))

        i += 1

    return violations


diff_out = subprocess.check_output(
    [
        "git", "diff", "--unified=0", f"{base_ref}...HEAD", "--",
        "vendor/truck/truck-shapeops",
        "vendor/truck/truck-certified",
        "truck123d/src",
    ],
    text=True,
    errors="replace",
)
added_by_file = {}
cur = None
cur_ln = 0
for line in diff_out.splitlines():
    if line.startswith("+++ b/"):
        p = line[6:]
        cur = p if (p.endswith(".rs") and p.startswith(TARGET_PREFIXES)) else None
        if cur:
            added_by_file.setdefault(cur, set())
    elif line.startswith("+++ "):
        cur = None
    elif line.startswith("@@ ") and cur is not None:
        m = re.search(r"\+(\d+)", line)
        cur_ln = int(m.group(1)) if m else 0
    elif line.startswith("+") and not line.startswith("+++") and cur is not None:
        added_by_file[cur].add(cur_ln)
        cur_ln += 1

n1_hits = []
n2_n3_hits = []
for f, lns in sorted(added_by_file.items()):
    if not lns:
        continue
    src = subprocess.check_output(["git", "show", f"HEAD:{f}"], text=True, errors="replace")
    src_lines = src.splitlines()
    stripped = strip_rust_comments_and_strings(src)
    tokens, match_pair = tokenize_rust(stripped)
    n1_hits.extend(check_n1(f, src_lines, tokens, match_pair, lns))
    n2_n3_hits.extend(check_n2_n3(f, src_lines, tokens, match_pair, lns))

if n1_hits:
    print("GATE-5 (N1): unordered parallel float reduction in added/changed kernel code:", file=sys.stderr)
    for p, ln, snippet in n1_hits:
        print(f"  {p}:{ln}: {snippet}", file=sys.stderr)
    print("  Collect deterministically in index order and reduce sequentially (no par_iter().sum() / reduce()).", file=sys.stderr)
else:
    print("kernel-gates: GATE-5 (N1) 0 violations.")

if n2_n3_hits:
    print("GATE-6 (N2/N3): nondeterministic hash container iteration in added/changed kernel code:", file=sys.stderr)
    for p, ln, snippet in n2_n3_hits:
        print(f"  {p}:{ln}: {snippet}", file=sys.stderr)
    print("  Use BTreeMap/BTreeSet or collect into Vec and sort canonically.", file=sys.stderr)
else:
    print("kernel-gates: GATE-6 (N2/N3) 0 violations.")

sys.exit(1 if (n1_hits or n2_n3_hits) else 0)
PYEOF
then
    fail=1
fi

# ---------------------------------------------------------------------------
# Gate 7 & Gate 8: .expect() and #[allow(...)] / #![allow(...)] ceiling ratchets
# anchored at 73173529babc35bd1533697b69f5b34b87ef5873 across kernel and bridge
# sources (vendor/truck/*/src/*.rs and truck123d/src/*.rs).
#
# Whole-tree at HEAD (same rationale as GATE-4): counts may only move down;
# lower these constants explicitly when debt is removed.
# ---------------------------------------------------------------------------
EXPECT_CEILING=1960
ALLOW_CEILING=427

expect_count=$( { git grep -oh '\.expect(' HEAD -- \
    'vendor/truck/*/src/*.rs' 'truck123d/src/*.rs' 2>/dev/null || true; } | wc -l | tr -d ' ')
: "${expect_count:=0}"
if [ "$expect_count" -gt "$EXPECT_CEILING" ]; then
    echo "GATE-7: $expect_count .expect() call sites, ceiling is $EXPECT_CEILING (anchored at 73173529)." >&2
    echo "  Propagate errors or handle Option/Result explicitly instead of adding .expect()." >&2
    fail=1
else
    echo "kernel-gates: GATE-7 .expect() $expect_count/$EXPECT_CEILING."
fi

allow_count=$( { git grep -ohE '#!?\[allow\(' HEAD -- \
    'vendor/truck/*/src/*.rs' 'truck123d/src/*.rs' 2>/dev/null || true; } | wc -l | tr -d ' ')
: "${allow_count:=0}"
if [ "$allow_count" -gt "$ALLOW_CEILING" ]; then
    echo "GATE-8: $allow_count #[allow(...)]/#![allow(...)] attributes, ceiling is $ALLOW_CEILING (anchored at 73173529)." >&2
    echo "  Fix the lint instead of adding a new allow attribute." >&2
    fail=1
else
    echo "kernel-gates: GATE-8 allow $allow_count/$ALLOW_CEILING."
fi

if [ "$fail" -eq 0 ]; then
    echo "kernel-gates: all P-3 gates pass."
else
    echo "kernel-gates: FAILED" >&2
    exit 1
fi
