#!/usr/bin/env bash
# Prepare or verify a clean git checkout from a local git bundle for A/B benchmarking.
#
# Enforces:
#   1. Exact 40-char hexadecimal target commit SHA.
#   2. Never touches /tmp/wt-bathos (or /, /tmp, /var/tmp, $HOME, or source repo).
#   3. Verifies exact `git rev-parse HEAD == SHA` and empty `git status --porcelain`.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

BUNDLE=""
SHA=""
DEST="/tmp/look-clean-ab"
RECREATE=0
VERIFY_ONLY=0

usage() {
    cat <<'EOF'
Usage: scripts/prepare_clean_ab_clone.sh --bundle PATH --sha SHA [--dest DIR] [OPTIONS]

Options:
  --bundle PATH    Local git bundle file (required unless --verify-only)
  --sha SHA        Expected 40-char hexadecimal commit SHA at HEAD (required)
  --dest DIR       Destination clone directory (default: /tmp/look-clean-ab)
  --recreate       Remove existing destination (never /tmp/wt-bathos) and re-clone
  --verify-only    Verify existing destination HEAD == SHA and clean status without cloning
  -h, --help       Show this help
EOF
}

require_value() {
    if [ "$#" -lt 2 ] || [ -z "$2" ]; then
        echo "error: option $1 requires a non-empty value" >&2
        exit 2
    fi
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --bundle)
            require_value "$@"
            BUNDLE="$2"
            shift 2
            ;;
        --sha)
            require_value "$@"
            SHA="$2"
            shift 2
            ;;
        --dest)
            require_value "$@"
            DEST="$2"
            shift 2
            ;;
        --recreate)
            RECREATE=1
            shift
            ;;
        --verify-only)
            VERIFY_ONLY=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "error: unknown argument: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

if [ "$RECREATE" -eq 1 ] && [ "$VERIFY_ONLY" -eq 1 ]; then
    echo "error: --recreate and --verify-only are mutually exclusive" >&2
    exit 2
fi

if [ -z "$SHA" ]; then
    echo "error: --sha is required" >&2
    usage >&2
    exit 2
fi

if ! printf '%s\n' "$SHA" | grep -Eq '^[0-9a-fA-F]{40}$'; then
    echo "error: --sha must be a 40-char hexadecimal commit SHA (got: $SHA)" >&2
    exit 2
fi
EXPECTED_SHA="$(printf '%s' "$SHA" | tr 'A-F' 'a-f')"

if [ -z "$DEST" ]; then
    echo "error: --dest must be non-empty" >&2
    exit 2
fi

canon_path() {
    realpath -m "$1" 2>/dev/null || readlink -f "$1" 2>/dev/null || printf '%s' "$1"
}

DEST_CLEAN="${DEST%/}"
[ -n "$DEST_CLEAN" ] || DEST_CLEAN="/"
DEST_REAL="$(canon_path "$DEST_CLEAN")"
WT_BATHOS_REAL="$(canon_path "/tmp/wt-bathos")"
REPO_ROOT_REAL="$(canon_path "$REPO_ROOT")"
TMP_REAL="$(canon_path "/tmp")"
VAR_TMP_REAL="$(canon_path "/var/tmp")"
HOME_REAL=""
if [ -n "${HOME:-}" ]; then
    HOME_REAL="$(canon_path "$HOME")"
fi

case "$DEST_CLEAN" in
    /tmp/wt-bathos|/tmp/wt-bathos/*)
        echo "error: refusing to touch reserved /tmp/wt-bathos path: $DEST" >&2
        exit 2
        ;;
esac
case "$DEST_REAL" in
    /tmp/wt-bathos|/tmp/wt-bathos/*|"$WT_BATHOS_REAL"|"$WT_BATHOS_REAL"/*)
        echo "error: refusing to touch reserved /tmp/wt-bathos path: $DEST ($DEST_REAL)" >&2
        exit 2
        ;;
esac

if [ "$DEST_REAL" = "/" ] || [ "$DEST_REAL" = "/tmp" ] || [ "$DEST_REAL" = "/var/tmp" ] \
    || [ "$DEST_REAL" = "$TMP_REAL" ] || [ "$DEST_REAL" = "$VAR_TMP_REAL" ] \
    || [ "$DEST_REAL" = "$REPO_ROOT_REAL" ] \
    || { [ -n "$HOME_REAL" ] && [ "$DEST_REAL" = "$HOME_REAL" ]; }; then
    echo "error: refusing unsafe destination directory: $DEST ($DEST_REAL)" >&2
    exit 2
fi

BUNDLE_ABS=""
if [ "$VERIFY_ONLY" -eq 0 ]; then
    if [ -z "$BUNDLE" ]; then
        echo "error: --bundle is required unless --verify-only is set" >&2
        usage >&2
        exit 2
    fi
    if [ ! -f "$BUNDLE" ]; then
        echo "error: bundle file not found: $BUNDLE" >&2
        exit 2
    fi
    BUNDLE_ABS="$(canon_path "$BUNDLE")"
fi

verify_clean_checkout() {
    local target="$1"
    local expected="$2"
    local inside actual dirty

    inside="$(git -C "$target" rev-parse --is-inside-work-tree 2>/dev/null || true)"
    if [ "$inside" != "true" ]; then
        echo "error: destination is not a git work tree: $target" >&2
        return 2
    fi

    actual="$(git -C "$target" rev-parse --verify HEAD 2>/dev/null || true)"
    if [ "$actual" != "$expected" ]; then
        echo "error: SHA mismatch at $target: expected $expected, got ${actual:-none}" >&2
        return 2
    fi

    dirty="$(git -C "$target" status --porcelain)"
    if [ -n "$dirty" ]; then
        echo "error: working tree at $target is dirty:" >&2
        printf '%s\n' "$dirty" >&2
        return 2
    fi
    return 0
}

if [ -e "$DEST_CLEAN" ] || [ -L "$DEST_CLEAN" ]; then
    if [ ! -d "$DEST_CLEAN" ] || [ -L "$DEST_CLEAN" ]; then
        echo "error: destination exists and is not a regular directory: $DEST_CLEAN" >&2
        exit 2
    fi
    if [ "$RECREATE" -eq 1 ]; then
        rm -rf "$DEST_CLEAN"
    else
        verify_clean_checkout "$DEST_CLEAN" "$EXPECTED_SHA"
        if [ -n "$BUNDLE_ABS" ] && ! git -C "$DEST_CLEAN" bundle verify "$BUNDLE_ABS" >/dev/null 2>&1; then
            echo "error: invalid git bundle: $BUNDLE_ABS" >&2
            exit 2
        fi
        echo "[ok] verified clean clone at $DEST_CLEAN (HEAD=$EXPECTED_SHA)"
        exit 0
    fi
elif [ "$VERIFY_ONLY" -eq 1 ]; then
    echo "error: destination does not exist for --verify-only: $DEST_CLEAN" >&2
    exit 2
fi

CREATED_DEST=0
cleanup_on_exit() {
    if [ "$CREATED_DEST" -eq 1 ] && [ -n "$DEST_CLEAN" ] && [ -d "$DEST_CLEAN" ]; then
        rm -rf "$DEST_CLEAN"
    fi
}
trap cleanup_on_exit EXIT

mkdir -p "$(dirname "$DEST_CLEAN")"
mkdir -p "$DEST_CLEAN"
CREATED_DEST=1

git -C "$DEST_CLEAN" init --quiet
BUNDLE_HEADS="$(git -C "$DEST_CLEAN" bundle list-heads "$BUNDLE_ABS")"
if [ -z "$BUNDLE_HEADS" ]; then
    echo "error: git bundle has no refs: $BUNDLE_ABS" >&2
    exit 2
fi
if ! git -C "$DEST_CLEAN" bundle verify "$BUNDLE_ABS" >/dev/null 2>&1; then
    echo "error: git bundle verification failed (must be self-contained): $BUNDLE_ABS" >&2
    exit 2
fi

if printf '%s\n' "$BUNDLE_HEADS" | awk '{print $2}' | grep -qx 'HEAD'; then
    git -C "$DEST_CLEAN" fetch --quiet "$BUNDLE_ABS" "HEAD:refs/bundle/HEAD"
fi
git -C "$DEST_CLEAN" fetch --quiet "$BUNDLE_ABS" "+refs/*:refs/remotes/bundle/*"

if ! git -C "$DEST_CLEAN" cat-file -e "${EXPECTED_SHA}^{commit}" 2>/dev/null; then
    echo "error: target SHA $EXPECTED_SHA not found in bundle $BUNDLE_ABS" >&2
    exit 2
fi

git -C "$DEST_CLEAN" checkout --detach --quiet "$EXPECTED_SHA"
verify_clean_checkout "$DEST_CLEAN" "$EXPECTED_SHA"

CREATED_DEST=0
trap - EXIT
echo "[ok] prepared clean clone at $DEST_CLEAN (HEAD=$EXPECTED_SHA)"
