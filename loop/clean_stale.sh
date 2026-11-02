#!/usr/bin/env bash
# Remove stale build artifacts from a fixed allowlist of locations, and nothing else.
# Owner-authorized 2026-11-02 so the orchestrator can free disk without a prompt.
#
#   bash loop/clean_stale.sh [--keep-slot N]... [--debug] [--dry-run]
#
# Always (unless a verify is running):
#   %TEMP%/look-verify-baseline-*      leaked base worktrees from interrupted verifies
#   loop/slots/*/wt/target             the second target workers create inside the worktree
# Slot targets loop/slots/N/target, except slots passed with --keep-slot (warm builds).
# --debug: also target/debug (never target/quick, target/release or loop/target-shared).
# Then: git worktree prune.
set -u
cd "$(dirname "$0")/.." || exit 1

keep=() ; debug=0 ; dry=0
while [ $# -gt 0 ]; do
  case "$1" in
    --keep-slot) keep+=("$2"); shift 2 ;;
    --debug) debug=1; shift ;;
    --dry-run) dry=1; shift ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

free() { df -h /c | awk 'NR==2{print $4}'; }
echo "free before: $(free)"

# Refuse while a verify is live: its baseline worktree is in %TEMP%.
for pidf in loop/slots/*/verify.pid; do
  [ -f "$pidf" ] || continue
  pid=$(tr -dc '0-9' < "$pidf")
  # pid files go stale and Windows reuses pids: only a live python.exe counts.
  if [ -n "$pid" ] && tasklist //FI "PID eq $pid" //FI "IMAGENAME eq python.exe" 2>/dev/null | grep -q "$pid"; then
    echo "verify is running (pid $pid from $pidf); refusing" >&2
    exit 3
  fi
done

rm_path() {
  [ -e "$1" ] || return 0
  if [ "$dry" = 1 ]; then echo "would remove $1"; else echo "remove $1"; rm -rf -- "$1"; fi
}

tmp="${TEMP:-}"
if [ -n "$tmp" ]; then
  for d in "$tmp"/look-verify-baseline-*; do rm_path "$d"; done
fi
for d in loop/slots/*/wt/target; do rm_path "$d"; done
for d in loop/slots/*/target; do
  n=$(basename "$(dirname "$d")")
  skip=0
  for k in "${keep[@]+"${keep[@]}"}"; do [ "$k" = "$n" ] && skip=1; done
  [ "$skip" = 1 ] && { echo "keep $d"; continue; }
  rm_path "$d"
done
[ "$debug" = 1 ] && rm_path target/debug

[ "$dry" = 1 ] || git worktree prune
echo "free after: $(free)"
