#!/usr/bin/env bash
# Synthetic positive and negative self-tests for scripts/kernel-gates.sh (N1-N3).
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
gates_script="$repo_root/scripts/kernel-gates.sh"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

git -C "$tmp" init -q
git -C "$tmp" config user.email "selftest@example.com"
git -C "$tmp" config user.name "Self Test"
git -C "$tmp" config commit.gpgsign false

mkdir -p \
    "$tmp/scripts" \
    "$tmp/vendor/truck/truck-shapeops/src" \
    "$tmp/vendor/truck/truck-certified/src" \
    "$tmp/truck123d/src"

cp "$gates_script" "$tmp/scripts/kernel-gates.sh"
chmod +x "$tmp/scripts/kernel-gates.sh"
printf '0\n' > "$tmp/scripts/unscaled_legacy_ceiling.txt"

cat > "$tmp/vendor/truck/truck-shapeops/src/lib.rs" <<'EOF'
#![deny(clippy::unwrap_used)]
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
pub fn baseline() {}
EOF

cat > "$tmp/vendor/truck/truck-certified/src/lib.rs" <<'EOF'
#![deny(clippy::unwrap_used)]
pub fn baseline() {}
EOF

cat > "$tmp/truck123d/src/lib.rs" <<'EOF'
#![deny(clippy::unwrap_used)]
pub fn baseline() {}
EOF

git -C "$tmp" add -A
git -C "$tmp" commit -q -m "base"
git -C "$tmp" branch -M base

pass_count=0
fail_count=0

run_expect_pass() {
    local name="$1"
    local out rc
    set +e
    out=$(cd "$tmp" && bash scripts/kernel-gates.sh base 2>&1)
    rc=$?
    set -e
    if [ "$rc" -ne 0 ]; then
        echo "FAIL [$name]: expected exit 0, got $rc" >&2
        printf '%s\n' "$out" >&2
        fail_count=$((fail_count + 1))
    else
        echo "PASS [$name]: exit 0"
        pass_count=$((pass_count + 1))
    fi
}

run_expect_fail() {
    local name="$1"
    local expected_tag="$2"
    local out rc
    set +e
    out=$(cd "$tmp" && bash scripts/kernel-gates.sh base 2>&1)
    rc=$?
    set -e
    if [ "$rc" -eq 0 ]; then
        echo "FAIL [$name]: expected nonzero exit, got 0" >&2
        printf '%s\n' "$out" >&2
        fail_count=$((fail_count + 1))
    elif ! printf '%s\n' "$out" | grep -qF "$expected_tag"; then
        echo "FAIL [$name]: expected output containing '$expected_tag', got:" >&2
        printf '%s\n' "$out" >&2
        fail_count=$((fail_count + 1))
    else
        echo "PASS [$name]: exit $rc ($expected_tag)"
        pass_count=$((pass_count + 1))
    fi
}

reset_to_base() {
    git -C "$tmp" checkout -q -B test-case base
}

# 1. Clean positive cases (must pass with exit 0)
reset_to_base
cat >> "$tmp/vendor/truck/truck-shapeops/src/lib.rs" <<'EOF'
// Comments mentioning par_iter().sum() or HashMap::iter() are ignored.
pub fn clean_patterns(
    xs: &[f64],
    groups: &[Vec<f64>],
    map: &mut HashMap<u64, Vec<usize>>,
    fx: &rustc_hash::FxHashMap<u64, usize>,
) -> f64 {
    let parts: Vec<f64> = xs.par_iter().map(|x| x * 2.0).collect();
    let seq_sum: f64 = parts.iter().sum();
    let _nested: Vec<f64> = groups.par_iter().map(|g| g.iter().sum::<f64>()).collect();
    let mut keys: Vec<u64> = fx.keys().copied().collect();
    keys.sort_unstable();
    let mut bset: BTreeSet<u64> = BTreeSet::new();
    for &k in fx.keys() {
        bset.insert(k);
    }
    let _bt: BTreeMap<u64, usize> = fx.iter().map(|(&k, &v)| (k, v)).collect();
    for seq in map.values_mut() {
        seq.sort_unstable();
    }
    if let Some(v) = map.get(&1) {
        let _ = v.len();
    }
    let _any = map.values().any(|v| v.is_empty());
    seq_sum + (keys.len() + bset.len()) as f64
}
EOF
git -C "$tmp" commit -am "clean" -q
run_expect_pass "clean-determinism-patterns"

# 2. N1 negative cases
reset_to_base
cat >> "$tmp/vendor/truck/truck-shapeops/src/lib.rs" <<'EOF'
pub fn bad_par_sum(xs: &[f64]) -> f64 {
    xs.par_iter().sum::<f64>()
}
EOF
git -C "$tmp" commit -am "n1-shapeops-par-sum" -q
run_expect_fail "N1-shapeops-par_iter-sum" "GATE-5 (N1)"

reset_to_base
cat >> "$tmp/vendor/truck/truck-certified/src/lib.rs" <<'EOF'
pub fn bad_into_par_sum(xs: Vec<f64>) -> f64 {
    xs.into_par_iter()
        .map(|x| x * 2.0)
        .sum()
}
EOF
git -C "$tmp" commit -am "n1-certified-into-par-sum" -q
run_expect_fail "N1-certified-into_par_iter-sum" "GATE-5 (N1)"

reset_to_base
cat >> "$tmp/truck123d/src/lib.rs" <<'EOF'
pub fn bad_par_reduce(xs: &[f64]) -> f64 {
    xs.par_iter()
        .copied()
        .reduce(|| 0.0, |a, b| a + b)
}
EOF
git -C "$tmp" commit -am "n1-truck123d-par-reduce" -q
run_expect_fail "N1-truck123d-par_iter-reduce" "GATE-5 (N1)"

reset_to_base
cat >> "$tmp/vendor/truck/truck-shapeops/src/lib.rs" <<'EOF'
pub fn bad_split_par(xs: &[f64]) -> f64 {
    let p = xs.par_iter().map(|x| *x);
    p.sum()
}
EOF
git -C "$tmp" commit -am "n1-split-par" -q
run_expect_fail "N1-split-par_iter-sum" "GATE-5 (N1)"

# 3. N2/N3 negative cases
reset_to_base
cat >> "$tmp/vendor/truck/truck-shapeops/src/lib.rs" <<'EOF'
pub fn bad_hashmap_for(m: &HashMap<u64, f64>) -> Vec<(u64, f64)> {
    let mut out = Vec::new();
    for (&k, &v) in m.iter() {
        out.push((k, v));
    }
    out
}
EOF
git -C "$tmp" commit -am "n2-hashmap-for" -q
run_expect_fail "N2-shapeops-HashMap-for-iter" "GATE-6 (N2/N3)"

reset_to_base
cat >> "$tmp/vendor/truck/truck-certified/src/lib.rs" <<'EOF'
use rustc_hash::FxHashMap;
pub fn bad_fxhashmap_keys(fx: &FxHashMap<u64, usize>, out: &mut Vec<u64>) {
    for &k in fx.keys() {
        out.push(k);
    }
}
EOF
git -C "$tmp" commit -am "n2-fxhashmap-keys" -q
run_expect_fail "N2-certified-FxHashMap-keys" "GATE-6 (N2/N3)"

reset_to_base
cat >> "$tmp/truck123d/src/lib.rs" <<'EOF'
use rustc_hash::FxHashMap;
pub fn bad_fxhashmap_collect_unsorted(fx: &FxHashMap<u64, f64>) -> Vec<u64> {
    let keys: Vec<u64> = fx.keys().copied().collect();
    keys
}
EOF
git -C "$tmp" commit -am "n2-truck123d-unsorted-collect" -q
run_expect_fail "N2-truck123d-FxHashMap-collect" "GATE-6 (N2/N3)"

reset_to_base
cat >> "$tmp/vendor/truck/truck-shapeops/src/lib.rs" <<'EOF'
pub fn bad_hashset_for(s: &HashSet<usize>) -> Vec<usize> {
    let mut out = Vec::new();
    for &x in s {
        out.push(x);
    }
    out
}
EOF
git -C "$tmp" commit -am "n2-hashset-for" -q
run_expect_fail "N2-shapeops-HashSet-for" "GATE-6 (N2/N3)"

reset_to_base
cat >> "$tmp/truck123d/src/lib.rs" <<'EOF'
pub fn bad_hashbrown_values() -> f64 {
    hashbrown::HashMap::from([(1u64, 2.0_f64)]).values().copied().sum()
}
EOF
git -C "$tmp" commit -am "n2-hashbrown-values" -q
run_expect_fail "N2-truck123d-hashbrown-values" "GATE-6 (N2/N3)"

reset_to_base
cat >> "$tmp/vendor/truck/truck-shapeops/src/lib.rs" <<'EOF'
pub fn bad_hashmap_into_iter(m: HashMap<u64, usize>) -> Vec<usize> {
    m.into_values().collect()
}
EOF
git -C "$tmp" commit -am "n2-into-values" -q
run_expect_fail "N2-shapeops-into_values" "GATE-6 (N2/N3)"

# 4. GATE-1 / GATE-2 pure test-file skip & vendor/truck pathspec scoping
reset_to_base
mkdir -p "$tmp/vendor/truck/truck-shapeops/src/sub"
cat > "$tmp/vendor/truck/truck-shapeops/src/foo_tests.rs" <<'EOF'
#[test]
fn bare_tol_in_test_file() {
    let tol = 1e-9;
    assert!(tol > 0.0);
}
EOF
cat > "$tmp/vendor/truck/truck-shapeops/src/sub/tests.rs" <<'EOF'
#[test]
fn bare_tol_in_nested_tests_rs() {
    let tol = 1.0e-8;
    assert!(tol > 0.0);
}
EOF
cat > "$tmp/truck123d/src/bridge_tol.rs" <<'EOF'
pub fn bridge_tol() -> f64 {
    1e-9
}
EOF
git -C "$tmp" add -A
git -C "$tmp" commit -qm "skip-tests-and-truck123d"
run_expect_pass "GATE-1-2-skip-test-files-and-truck123d"

reset_to_base
cat > "$tmp/vendor/truck/truck-shapeops/src/bad_prod.rs" <<'EOF'
#![deny(clippy::unwrap_used)]
pub fn bad_tol() -> f64 {
    1e-9
}
EOF
git -C "$tmp" add -A
git -C "$tmp" commit -qm "gate2-prod-bare-literal"
run_expect_fail "GATE-2-vendor-prod-bare-literal" "GATE-2 (H-3)"

reset_to_base
cat > "$tmp/vendor/truck/truck-shapeops/src/bad_no_deny.rs" <<'EOF'
pub fn missing_deny() -> usize {
    42
}
EOF
git -C "$tmp" add -A
git -C "$tmp" commit -qm "gate1-prod-missing-deny"
run_expect_fail "GATE-1-vendor-prod-missing-deny" "GATE-1"

echo "kernel-gates self-test summary: $pass_count passed, $fail_count failed"
if [ "$fail_count" -ne 0 ]; then
    exit 1
fi
