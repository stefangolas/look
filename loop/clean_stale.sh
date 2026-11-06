#!/usr/bin/env bash
# Remove stale build artifacts from a fixed allowlist of locations, and nothing else.
# Owner-authorized 2026-11-02 so the orchestrator can free disk without a prompt.
#
#   bash loop/clean_stale.sh [--keep-slot N]... [--all-slots] [--debug] [--incremental] [--dry-run]
#
# Always (unless a verify is running):
#   %TEMP%/look-verify-baseline-*      leaked base worktrees from interrupted verifies
#   loop/slots/*/wt/target             the second target workers create inside the worktree
# Slot targets loop/slots/N/target, except slots passed with --keep-slot (warm builds).
# --debug: also target/debug and target/rust-analyzer (never target/quick, target/release or loop/target-shared).
# --incremental: also every slot's target/*/incremental (only when no worker is building).
# Then: git worktree prune.
set -u
cd "$(dirname "$0")/.." || exit 1

keep=() ; debug=0 ; dry=0 ; all=0 ; incr=0
while [ $# -gt 0 ]; do
  case "$1" in
    --keep-slot) keep+=("$2"); shift 2 ;;
    --all-slots) all=1; shift ;;
    --debug) debug=1; shift ;;
    --incremental) incr=1; shift ;;
    --dry-run) dry=1; shift ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

free() { df -h /c | awk 'NR==2{print $4}'; }
echo "free before: $(free)"

rm_path() {
  [ -e "$1" ] || return 0
  if [ "$dry" = 1 ]; then echo "would remove $1"; else echo "remove $1"; rm -rf -- "$1"; fi
}

# Test scratch dirs the kernel tests leave in %TEMP% (2026-11-02: 806 of them,
# 14.5 GB). Safe even while a verify runs: only entries untouched for 2 h go,
# so a test that is running now keeps its dir.
tmp="${TEMP:-}"
if [ -n "$tmp" ]; then
  n=0
  while IFS= read -r d; do
    if [ "$dry" = 1 ]; then n=$((n+1)); else rm -rf -- "$d" && n=$((n+1)); fi
  done < <(find "$tmp" -mindepth 1 -maxdepth 1 -mmin +120 \
             \( -name 'truck123d_*' -o -name 'ttc_harness_*' -o -name 'pb_parity*' \) 2>/dev/null)
  echo "test scratch dirs older than 2 h: $n $( [ "$dry" = 1 ] && echo 'would be removed' || echo removed)"
fi

# Everything below needs no verify running: its baseline worktree is in %TEMP%.
for pidf in loop/slots/*/verify.pid; do
  [ -f "$pidf" ] || continue
  pid=$(tr -dc '0-9' < "$pidf")
  # pid files go stale and Windows reuses pids: only a live python.exe counts.
  if [ -n "$pid" ] && tasklist //FI "PID eq $pid" //FI "IMAGENAME eq python.exe" 2>/dev/null | grep -q "$pid"; then
    echo "verify is running (pid $pid from $pidf); skipping baselines and slot targets"
    echo "free after: $(free)"
    exit 0
  fi
done

if [ -n "$tmp" ]; then
  for d in "$tmp"/look-verify-baseline-*; do rm_path "$d"; done
fi
for d in loop/slots/*/wt/target; do rm_path "$d"; done
# A killed verify leaves its private TEMP (verify.py, 2026-11-06).
for d in loop/slots/*/verify-tmp-*; do rm_path "$d"; done
# 2026-11-04: keep the most recently used slot target unless --all-slots.
# Deleting every warm target made the next verify rebuild the whole
# dependency tree at 2 jobs (~1 h for V9 alone on TST-1).
if [ "$all" = 0 ]; then
  newest=$(ls -td loop/slots/*/target 2>/dev/null | head -1)
  [ -n "$newest" ] && keep+=("$(basename "$(dirname "$newest")")")
fi
for d in loop/slots/*/target; do
  n=$(basename "$(dirname "$d")")
  skip=0
  for k in "${keep[@]+"${keep[@]}"}"; do [ "$k" = "$n" ] && skip=1; done
  [ "$skip" = 1 ] && { echo "keep $d"; continue; }
  rm_path "$d"
done
[ "$debug" = 1 ] && rm_path target/debug
# The editor's rust-analyzer builds here (.vscode/settings.json, 2026-11-05).
[ "$debug" = 1 ] && rm_path target/rust-analyzer
# A kept slot's incremental cache only goes on request: a worker may be building
# there, and deleting it mid-build broke the 2026-11-05 "always" version's premise.
if [ "$incr" = 1 ]; then
  for d in loop/slots/*/target/*/incremental; do rm_path "$d"; done
fi
# Incremental caches in the shared verify target: verify runs with
# CARGO_INCREMENTAL=0 and workers build into their own slot targets, so these
# are never read (STATE trap 2026-10-31; 4.7 GB on 2026-11-02).
for d in loop/target-shared/*/incremental; do rm_path "$d"; done

[ "$dry" = 1 ] || git worktree prune
echo "free after: $(free)"
