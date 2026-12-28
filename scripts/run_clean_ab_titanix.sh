#!/usr/bin/env bash
# Clean, lock-guarded, low-loadavg, artifact-backed A/B runner for Titanix.
#
# Enforces:
#   1. Clean git commit (`git status --porcelain` empty) & project-relative --out-dir.
#   2. Release-only binaries (--so-a / --so-b not under target/quick or target/debug).
#   3. Exclusive Titanix slot lock (`flock --close /home/solab/.cache/look-titanix.lock`).
#   4. Low loadavg (`loadavg_1m <= --max-loadavg`) and free memory floor (`>= --min-free-mem-gb`).
#   5. Artifact-backed Spec 2 v3 §6 generalization gates (`--gen-gates-dir`) before
#      invoking `benchmarks/brepbench_ab.py --gen-gates-dir ... --gen-gates-passed`.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$REPO_ROOT"

DEFAULT_PY="/home/solab/.local/share/uv/python/cpython-3.12.13-linux-x86_64-gnu/bin/python3.12"
if [ -n "${PYO3_PYTHON:-}" ]; then
    PYTHON_BIN="$PYO3_PYTHON"
elif [ -x "$DEFAULT_PY" ]; then
    PYTHON_BIN="$DEFAULT_PY"
else
    PYTHON_BIN="$(command -v python3)"
fi

if [ -d "$HOME/.cargo/bin" ]; then
    case ":$PATH:" in
        *":$HOME/.cargo/bin:"*) ;;
        *) export PATH="$HOME/.cargo/bin:$PATH" ;;
    esac
fi

RUSTC_BIN="${RUSTC_BIN:-$(command -v rustc || true)}"
LOCK_FILE="${LOOK_TITANIX_LOCK:-/home/solab/.cache/look-titanix.lock}"
SO_A=""
SO_B=""
OUT_DIR=""
TIER="1a"
PAIRS=""
MANIFEST=""
CASES=()
GEN_GATES_DIR=""
REPORT_612=""
BASELINE_612=""
MAX_LOADAVG="4.0"
MIN_FREE_MEM_GB="8.0"
CASE_TIMEOUT="900"
USE_TIMING=1
RUN_BTH=0
DRY_RUN=0
SKIP_GATE_CMDS=0

usage() {
    cat <<'EOF'
Usage: scripts/run_clean_ab_titanix.sh --so-a PATH --so-b PATH --out-dir PATH [OPTIONS]

Required:
  --so-a PATH              Baseline truck123d.so path
  --so-b PATH              Candidate truck123d.so path
  --out-dir PATH           Project-relative output directory (e.g. outputs/bench/261225_ab)

Options:
  --tier {0,1a,1b,2}       Benchmark tier (default: 1a)
  --pairs INT              Override pairs per case
  --manifest PATH          JSON manifest of case IDs
  --cases ID [ID...]       Explicit list of case IDs
  --gen-gates-dir PATH     Directory holding/receiving §6 gate artifacts (default: <out-dir>/gen_gates)
  --report-612 PATH        Precomputed 612-case batch JSON for Gate 5
  --baseline-612 PATH      Baseline 612-case batch JSON for Gate 5 diff
  --skip-gate-cmds         Verify existing artifacts in --gen-gates-dir without re-running Gate 3/5
  --max-loadavg FLOAT      Max allowed 1m loadavg before refusing as contended (default: 4.0)
  --min-free-mem-gb FLOAT  Minimum free memory floor in GiB (default: 8.0)
  --case-timeout SEC       Per-case subprocess timeout in seconds (default: 900)
  --no-timing              Disable LOOK_STAGE_TIMING=1
  --bth-run                Wrap brepbench_ab.py invocation in `bth run`
  --dry-run                Print preflight checks and commands without executing
  -h, --help               Show this help
EOF
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --so-a) SO_A="$2"; shift 2 ;;
        --so-b) SO_B="$2"; shift 2 ;;
        --out-dir) OUT_DIR="$2"; shift 2 ;;
        --tier) TIER="$2"; shift 2 ;;
        --pairs) PAIRS="$2"; shift 2 ;;
        --manifest) MANIFEST="$2"; shift 2 ;;
        --cases)
            shift
            while [ "$#" -gt 0 ] && [[ "$1" != --* ]]; do
                CASES+=("$1")
                shift
            done
            ;;
        --gen-gates-dir) GEN_GATES_DIR="$2"; shift 2 ;;
        --report-612) REPORT_612="$2"; shift 2 ;;
        --baseline-612) BASELINE_612="$2"; shift 2 ;;
        --skip-gate-cmds) SKIP_GATE_CMDS=1; shift ;;
        --max-loadavg) MAX_LOADAVG="$2"; shift 2 ;;
        --min-free-mem-gb) MIN_FREE_MEM_GB="$2"; shift 2 ;;
        --case-timeout) CASE_TIMEOUT="$2"; shift 2 ;;
        --no-timing) USE_TIMING=0; shift ;;
        --bth-run) RUN_BTH=1; shift ;;
        --dry-run) DRY_RUN=1; shift ;;
        -h|--help) usage; exit 0 ;;
        *) echo "Unknown option: $1" >&2; usage >&2; exit 2 ;;
    esac
done

if [ -z "$SO_A" ] || [ -z "$SO_B" ] || [ -z "$OUT_DIR" ]; then
    echo "error: --so-a, --so-b, and --out-dir are required" >&2
    usage >&2
    exit 2
fi

case "$OUT_DIR" in
    /tmp|/tmp/*|/var/tmp|/var/tmp/*|/*)
        if [ "$OUT_DIR" != "${OUT_DIR#/}" ]; then
            echo "error: --out-dir must be project-relative (got $OUT_DIR)" >&2
            exit 2
        fi
        ;;
esac

if [ -z "$GEN_GATES_DIR" ]; then
    GEN_GATES_DIR="${OUT_DIR%/}/gen_gates"
fi

# Preflight 1: clean git commit required
if ! GIT_SHA="$(git rev-parse HEAD 2>/dev/null)"; then
    echo "error: cannot resolve git HEAD" >&2
    exit 2
fi
if [ -n "$(git status --porcelain)" ]; then
    echo "error: working tree is dirty; commit or stash changes before clean A/B run" >&2
    exit 2
fi

# Preflight 2: binaries must exist and must not be quick/debug builds
for p in "$SO_A" "$SO_B"; do
    if [ "$DRY_RUN" -eq 0 ] && [ ! -f "$p" ]; then
        echo "error: extension library not found: $p" >&2
        exit 2
    fi
    case "$p" in
        */target/quick/*|*/target/debug/*)
            echo "error: refusing non-release binary for performance A/B: $p" >&2
            exit 2
            ;;
    esac
done

# Preflight 3: rustc -Vv and BTH_LOG_DIR writability
if [ -z "$RUSTC_BIN" ] || [ ! -x "$RUSTC_BIN" ]; then
    echo "error: rustc binary not found in PATH or \$HOME/.cargo/bin" >&2
    exit 2
fi

BTH_LOG_TARGET="${BTH_LOG_DIR:-$HOME/.bth/catalog/logs}"
if [ "$DRY_RUN" -eq 0 ]; then
    mkdir -p "$BTH_LOG_TARGET" 2>/dev/null || {
        echo "error: BTH_LOG_DIR ($BTH_LOG_TARGET) is not writable" >&2
        exit 2
    }
    if [ ! -w "$BTH_LOG_TARGET" ]; then
        echo "error: BTH_LOG_DIR ($BTH_LOG_TARGET) is not writable" >&2
        exit 2
    fi
fi

AB_ARGS=(
    "$PYTHON_BIN" "benchmarks/brepbench_ab.py"
    "--tier" "$TIER"
    "--jobs" "1"
    "--subprocess-per-case"
    "--interleave"
    "--so-a" "$SO_A"
    "--so-b" "$SO_B"
    "--out-dir" "$OUT_DIR"
    "--gen-gates-dir" "$GEN_GATES_DIR"
    "--gen-gates-passed"
    "--max-loadavg" "$MAX_LOADAVG"
    "--case-timeout" "$CASE_TIMEOUT"
    "--rustc-bin" "$RUSTC_BIN"
)
if [ "$USE_TIMING" -eq 1 ]; then
    AB_ARGS+=("--timing")
fi
if [ -n "$PAIRS" ]; then
    AB_ARGS+=("--pairs" "$PAIRS")
fi
if [ -n "$MANIFEST" ]; then
    AB_ARGS+=("--manifest" "$MANIFEST")
fi
if [ "${#CASES[@]}" -gt 0 ]; then
    AB_ARGS+=("--cases" "${CASES[@]}")
fi

if [ "$DRY_RUN" -eq 1 ]; then
    echo "[dry-run] git_sha=$GIT_SHA clean=true"
    echo "[dry-run] lock=$LOCK_FILE max_loadavg=$MAX_LOADAVG min_free_mem_gb=$MIN_FREE_MEM_GB"
    echo "[dry-run] python=$PYTHON_BIN rustc=$RUSTC_BIN"
    echo "[dry-run] gen_gates_dir=$GEN_GATES_DIR"
    printf '[dry-run] ab_cmd:'
    printf ' %q' "${AB_ARGS[@]}"
    printf '\n'
    exit 0
fi

export PYO3_PYTHON="$PYTHON_BIN"
export BTH_LOG_DIR="$BTH_LOG_TARGET"

mkdir -p "$OUT_DIR" "$GEN_GATES_DIR"
mkdir -p "$(dirname "$LOCK_FILE")"

exec 9>"$LOCK_FILE"
flock --close 9

# Check loadavg and free memory inside the exclusive lock before starting.
"$PYTHON_BIN" - "$MAX_LOADAVG" "$MIN_FREE_MEM_GB" <<'PY'
import os, sys
from pathlib import Path

max_load = float(sys.argv[1])
min_mem = float(sys.argv[2])
load1 = os.getloadavg()[0]
avail_kb = 0
for ln in Path("/proc/meminfo").read_text(encoding="utf-8").splitlines():
    if ln.startswith("MemAvailable:"):
        avail_kb = int(ln.split()[1])
        break
free_gb = avail_kb / (1024.0 * 1024.0)
if load1 > max_load:
    raise SystemExit(f"error: host loadavg_1m={load1:.2f} > max_loadavg={max_load:.2f}; refusing uncontended A/B")
if free_gb < min_mem:
    raise SystemExit(f"error: free_mem_gb={free_gb:.2f} < min_free_mem_gb={min_mem:.2f}")
print(f"[preflight] loadavg_1m={load1:.2f} free_mem_gb={free_gb:.2f} (ok)")
PY

if [ "$SKIP_GATE_CMDS" -eq 0 ]; then
    "$PYTHON_BIN" benchmarks/gen_gates.py gate3 \
        --ext "$SO_A" \
        --ext-b "$SO_B" \
        --case-timeout "$CASE_TIMEOUT" \
        --out "$GEN_GATES_DIR/gate3.json"

    if [ -n "$REPORT_612" ]; then
        GATE5_ARGS=(
            "$PYTHON_BIN" "benchmarks/gen_gates.py" "gate5"
            "--report" "$REPORT_612"
            "--require-complete"
            "--out" "$GEN_GATES_DIR/gate5.json"
        )
        if [ -n "$BASELINE_612" ]; then
            GATE5_ARGS+=("--baseline" "$BASELINE_612")
        fi
        "${GATE5_ARGS[@]}"
    fi
fi

if [ ! -f "$GEN_GATES_DIR/summary.json" ]; then
    echo "error: missing $GEN_GATES_DIR/summary.json (must record verified §6 Gates 1-5 + clean provenance)" >&2
    exit 2
fi

if [ "$RUN_BTH" -eq 1 ]; then
    BTH_OBLIGATION_ENFORCE=1 bth run --project-slug look \
        --output-paths "${OUT_DIR%/}/result.json" \
        --output-paths "${OUT_DIR%/}/samples.jsonl" \
        --tags "tier:${TIER}" --tags "mode:uncontended" --tags "profile:release" \
        -- "${AB_ARGS[@]}"
else
    "${AB_ARGS[@]}"
fi

if command -v bth >/dev/null 2>&1; then
    bth validate-sidecar benchmarks/brepbench_ab.bth.toml --gate-ready --result "${OUT_DIR%/}/result.json"
fi
