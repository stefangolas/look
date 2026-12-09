#!/usr/bin/env bash
# usage: rows.sh EXE OUTFILE  -- runs every all_n7 row tree through mem.py
set -euo pipefail

if [[ $# -lt 2 ]]; then
  echo "usage: rows.sh EXE OUTFILE" >&2
  exit 2
fi

K="$(cd "$(dirname "$0")" && pwd)"
ROOT="${LOOK_WORKTREE:-$(cd "$K/../../.." && pwd)}"
if [[ ! -f "$ROOT/Cargo.toml" ]]; then
  echo "error: repo root '$ROOT' has no Cargo.toml (set LOOK_WORKTREE)" >&2
  exit 1
fi

CACHE_DIR="${LOOK_CACHE_DIR:-$ROOT/.cache}/all_n7"
shopt -s nullglob
trees=("$CACHE_DIR"/*.tree.json)
shopt -u nullglob
if [[ ${#trees[@]} -eq 0 ]]; then
  echo "error: no *.tree.json files found in '$CACHE_DIR'" >&2
  exit 1
fi

EXE="$1"
if [[ "$EXE" != /* && -e "$EXE" ]]; then
  EXE="$(cd "$(dirname "$EXE")" && pwd)/$(basename "$EXE")"
fi
OUTFILE="$2"
if [[ "$OUTFILE" != /* ]]; then
  OUTFILE="$PWD/$OUTFILE"
fi

PYTHON_BIN="${PYTHON_BIN:-}"
if [[ -z "$PYTHON_BIN" ]]; then
  if command -v python3 >/dev/null 2>&1; then
    PYTHON_BIN="python3"
  else
    PYTHON_BIN="python"
  fi
fi

export MEM_TIMEOUT="${MEM_TIMEOUT:-1200}"
: > "$OUTFILE"
for t in "${trees[@]}"; do
  echo "$(basename "$t" .tree.json) $(cd "$K" && "$PYTHON_BIN" mem.py "$EXE" "$t" 2>&1 | tail -n 1)" >> "$OUTFILE"
done
