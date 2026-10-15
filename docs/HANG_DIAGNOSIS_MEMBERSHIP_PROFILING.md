# HANG DIAGNOSIS: the membership-funnel ceiling hang (2026-09-16)

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

This document records, permanently and reproducibly, (1) how the
call-stack profiling that located the hang was done on this machine,
(2) the formal machinery of the algorithm that hangs, (3) the diagnosis,
and (4) the proposed fix (not yet implemented). It exists because the
method cost a session to invent and the failure cost a landing to hide.

## 0. The symptom

Five corpus rows (`f1/monocoque`, `f1/engine_cover`, `f1/cockpit`,
`hypercar/lighting`, `hypercar/suspension_rear`) do not complete under
the 120 s owner ceiling: a fresh `door.py --engine truck` run per row
burns one core indefinitely (94% CPU, flat ~450 MB RSS). Four of the
five hang inside the first boolean verb of the row; all five were
previously honest typed refusals or DNFs before the CT/MONO-8 wave
routed them into the kernel-engine facts path.

Everything below generalizes to any "kernel call never returns" class.

## 1. The profiling playbook (exactly what was done, in order)

### Step 0 — distinguish busy from blocked (10 s)

A hot loop and a deadlock look identical from outside. Sample the
process's `TotalProcessorTime` twice ~20 s apart
(`(Get-Process -Id <pid>).TotalProcessorTime.TotalSeconds`): a linear
climb at ~100% of one core means busy compute (this case); a flat CPU
with growing handles/locks means blocked. Also sample `WorkingSet64`:
**flat RSS with active heap allocation = a bounded-memory iteration
(re-allocating temporaries each round), not a leak.** This case: 94%
core, flat 450 MB.

### Step 1 — py-spy for the Python-side chain (works even with a
stripped kernel)

```
py-spy dump --pid <pid> --native
```

Even when every native kernel frame resolves to the module's only
export (`PyInit_truck123d` — see the symbols problem below), the
**python314.dll frames resolve**, and they name the exact call site:
in this case `_kernel_facts (door.py:238)` reached from
`_boolean/__sub__/__add__ (door.py:2324/2334/2337)` in every row. That
already isolates the hang to one native entry (`bd_facts`) and one
verb class (boolean admission). py-spy is at
`pip install py-spy` (0.4.2 present).

### Step 2 — the symbols problem (why every native frame says
`PyInit_truck123d`)

Two independent causes, both must be fixed:

1. `Cargo.toml [profile.release] strip = "symbols"` — the production
   pyd ships with no symbol table.
2. The pinned toolchain is `stable-x86_64-pc-windows-gnullvm` (GCC
   family): debuginfo is DWARF **embedded in the image**, there is no
   PDB, and py-spy/dbghelp cannot read PE+DWARF.

A symbols build (done here via direct cargo — see the bypass note):

```
$env:CARGO_PROFILE_RELEASE_DEBUG = 'true'
$env:CARGO_PROFILE_RELEASE_STRIP = 'none'
cargo build --release -p truck123d --locked
Copy-Item target\release\truck123d.dll C:\Users\stefa\AppData\Local\Python\pythoncore-3.14-64\truck123d.pyd -Force
```

The dll grew 1.9 MB -> 76.8 MB (DWARF embedded: `.debug_info` 21 MB,
`.debug_line` 3.5 MB — verify with `llvm-objdump -h`). py-spy STILL
cannot use it. That is expected; the DWARF is for step 5.

**BYPASS DISCIPLINE NOTE:** `cargoq /run` forwards NO environment
(`server.py` executes with the server's own `os.environ`; the POST body
carries only args/cwd/timeout), so `CARGO_PROFILE_*` env overrides die
at the queue shim. A direct cargo invocation is required for env-
sensitive builds; append a deliberate-bypass line to
`loop/cargoq/fallback.log` (never silent) and only bypass when the
queue is idle.

### Step 3 — RIP sampling (the workhorse; ~10 s per row)

py-spy cannot symbolize the kernel, but it is the wrong tool anyway:
we need **instruction addresses**, which we can symbolize ourselves.
`loop/scripts/rip_profile.py` suspends each thread of the hung child
and reads its instruction pointer:

- `OpenThread` -> `SuspendThread` -> `GetThreadContext` -> `ResumeThread`
- 20-30 samples at 0.25-0.3 s intervals, all threads
-Histogram the RIPs; those inside the staged `truck123d.pyd` module
  range are kernel frames.

Four hard-won gotchas, each of which silently yields garbage:

1. **x64 CONTEXT must be 16-byte aligned** or `GetThreadContext` fails
   with `ERROR_NOACCESS`. Allocate
   `create_string_buffer(sizeof(CONTEXT) + 16)` and
   `CONTEXT.from_address((addr + 15) // 16 * 16)`.
2. **The Dr0..Dr7 registers are 64-bit**, not 32-bit. Declaring them
   DWORD shifts `Rip` by 0x20 and you read nonsense (symptom: RIPs like
   `0xa72c9a7000` and `0x0`).
3. **`ctypes` defaults to 32-bit return types**; `HANDLE` is 64-bit.
   A truncated snapshot handle makes `Thread32First` fail with
   `ERROR_BAD_LENGTH` (24). Set
   `restype = wintypes.HANDLE` on every handle-returning call.
4. **`Thread32First` fails with ERROR_BAD_LENGTH regardless** (at least
   on this Python 3.14 / Windows combo). Use
   `psutil.Process(pid).threads()` for thread ids instead of the
   toolhelp snapshot. psutil is installed (7.2.2).

Result on `f1/cockpit`: 84% of leaf RIPs in ONE address inside
`ucrtbase.dll` (heap code — allocation churn), a few in the pyd.

### Step 4 — stack return addresses (when the leaf is not in the kernel)

A leaf in the allocator tells you it churns allocations, not where from.
`loop/scripts/ret_profile.py` additionally reads the thread's stack
(`ReadProcessMemory` at `Rsp`, 32 KB) and histograms every qword that
lands inside the pyd module range — return addresses of the kernel
frames currently on the stack.

### Step 5 — symbolize with llvm-symbolizer (DWARF-PE)

The gnullvm toolchain ships llvm tools, and llvm-mingw is installed via
winget:

```
llvm-symbolizer --obj=target\release\truck123d.dll --demangle --inlines 0x<VARVA>
```

**Address convention:** llvm-symbolizer wants the full virtual address
**including the image base** (`0x180000000` for this image — read it
from `llvm-objdump -h`), i.e. `VA = loaded_RIP - module_base +
0x180000000`. Passing the bare RVA returns `??` (paid once).

That converts the sampled addresses into exact source lines — the
entire point of the exercise.

### The one-paragraph recap

CPU-time sampling proves busy-compute; py-spy names the Python call
site and the native entry; a symbols rebuild (gnullvm: DWARF in-image,
`strip=none`) plus a ctypes RIP/stack sampler (alignment, 64-bit
CONTEXT fields, psutil thread ids, 64-bit HANDLE restypes) produces
module-relative addresses; llvm-symbolizer with the image-base-qualified
VA turns them into `file:line`. Total runtime per row: under 10 seconds.

## 2. The formal machinery of the algorithm that hangs

### 2.1 Where it sits

`truck123d::bd_bridge::bd_facts` is the native facts entry the corpus
door calls for every kernel-engine construction verb. For a boolean
admission (`a - b`, `a + b`, `a & b` built by the door's
`_boolean` -> `_kernel_facts`), bd_facts runs the boolean volume
certification chain (`bd_bridge.rs` ~L5270):

- `certify_boolean_volume_rational(&a, &b)` — the certified volume
  bracket,
- `certify_sandwich(&a, &b)` — the inner/outer sandwich,
- falling back to `certify_boolean_volume`.

Membership is the geometric primitive underneath: point-in-solid by
ray classification (the MONO-5 lineage, `bd_bridge.rs` `mod membership`,
~L8200-9350).

### 2.2 The patch carrier

Geometry reaches membership as **tensor-product Bernstein patches**
(`struct Patch`, L8455): a `rows x cols` control net `A_ij` (the
numerator) plus a parallel scalar weight net `W_ij`. A unit-weight
patch is a polynomial carrier (all-ones weights, the fast path); a
rational patch is the homogeneous quotient `A / W`. Each patch carries
an `orientation` sign.

### 2.3 Outward-rounded interval arithmetic (the soundness substrate)

Every real operation is interval arithmetic on `f64` pairs
(`struct Iv { lo, hi }`) with **outward rounding**:

- `down(x) = x.next_down()`, `up(x) = x.next_up()` (L8386-8395) — every
  interval result provably contains the true result.
- `Iv::add/sub` add endpoints outward; `Iv::mul` takes the outward
  hull of the four endpoint products; `Iv::div` refuses (returns
  `None`) when the denominator straddles zero — the rational helper
  divides only by a **certified positive weight hull**, else yields the
  universal interval `(-inf, +inf)`. No interval is ever narrowed by
  guessing; the honest widenings are universal intervals and typed
  refusals.

### 2.4 The interval Bernstein basis

`bernstein_iv(degree, t)` (L8418) builds the degree-n Bernstein basis
**over an interval parameter** `t = [t_lo, t_hi]`:

```
B_i(t) = C(n, i) * s^(n-i) * t^i     with s = [1 - t_hi, 1 - t_lo]
```

implemented as `binomial(n, i) * ipow(s, n-i) * ipow(t, i)` — each
`ipow` is a loop of interval multiplications, so the basis costs
**O(degree^2) interval products** plus a fresh `Vec<Iv>` per call.
`binomial` is computed in f64 ("exact for the small degrees this arm
uses" — not true for corpus patches, see 2.7).

### 2.5 The patch enclosure

`patch_range(patch, u, v)` (L8617) encloses the patch over the
parameter box `u x v`:

- `numerator_range` (L8587): the coordinate-wise interval sum
  `sum_ij B_i(u) B_j(v) A_ij` — **O(rows x cols) interval products per
  axis**, three accumulators,
- `weight_interval` (L8629): the same for `W`,
- the rational quotient: coordinate-wise `Iv::div` by the weight
  interval (universal interval if the hull straddles zero).

The result is an axis-aligned 3D box `[lo, hi]` that **provably
contains** the patch surface over that parameter box.

### 2.6 Ray classification by subdivision

`isolate_patch_leaves` (L9210) decides where the ray `point + t*unit`
pierces the patch:

1. A stack of parameter boxes starts at `(unit, unit, depth=0)`.
2. Pop a box; evaluate `patch_range`; intersect the 3D enclosure with
   the ray slab (`ray_slab`, honouring `t_cap`). Miss -> prune.
3. **Isolation test:** the 3D enclosure diameter
   `sqrt(sx^2 + sy^2 + sz^2) <= iso_tol` where
   `iso_tol = ISOLATION_TOL * solid_scale(patches)` and
   `ISOLATION_TOL = 1e-9` (L8232). Isolated -> record a `Leaf`.
4. Otherwise split the axis with the larger
   `|dP/daxis|(mid) * width(axis)` score (a gradient-times-width
   heuristic) and push both children.
5. **Budgets:** `MAX_DEPTH = 80` (L8222), `MAX_LEAVES = 4096`
   (L8227) — breach returns `MembershipRefusal::MembershipIndeterminate`.

Leaves are sorted by `t`, clustered (adjacent-in-t leaves merged),
and `finish_cluster` certifies each cluster's normal sign; clusters
wider than `CLUSTER_TOL_FACTOR * iso_tol` (64x, L8236) are refused as
grazing. The certified `CrossingEvidence` list feeds the parity count:
inside/outside with `Indeterminate` as the honest third answer.

### 2.7 The exact-arithmetic layer

The volume certificate brackets (Shewchuk-style **exact expansions**,
`truck-certified/src/formal/exact.rs`): `Expansion::grow(b)` (L91)
folds one f64 into an exact non-overlapping component list via
`two_sum`; `merge` folds a whole expansion; `negate`/dot products
compose exact sums. This is what makes a volume bracket a
certificate (zero summation error) rather than a float. Each `grow`
allocates a new component `Vec`, and component counts grow with
computation depth.

### 2.8 The composition, and why it is slow on corpus geometry

Total work for one `bd_facts` boolean:

```
rays x patches x boxes x [ O(rows*cols) + 2 x O(degree^2) + allocs ]
                                per box
```

Three compounding effects:

1. **Interval dependency blowup.** The interval Bernstein enclosure of
   a high-degree patch over a box is far wider than the true surface
   range (the classical range-dependency problem; `ipow` chains
   compound it). The enclosure diameter therefore shrinks only
   linearly-ish with the box width, so the `1e-9` isolation tolerance
   demands deep subdivision trees — the "prune" step (`ray_slab`) only
   helps for boxes the ray misses.
2. **Per-box cost is degree-superlinear.** `bernstein_iv` is
   O(degree^2) with allocations, and corpus loft patches are
   high-degree. The sampled leaves (heap allocator inside
   `bernstein_iv`/`numerator_range` calls, plus
   `Expansion::grow`) match exactly.
3. **No global budget.** `MAX_DEPTH`/`MAX_LEAVES` bound ONE
   patch-crossing isolation; `patch_crossings` runs for every patch
   (L9294), for every ray (L9158), for every point the volume
   certification classifies, for every boolean node in the corpus
   row's construction tree. Nothing sums the work. The 120 s owner
   ceiling exists in CT-500's contract but is enforced nowhere in the
   funnel.

The synthetic fixture kit passes because canonical boxes converge in a
handful of subdivisions; the corpus rows' lofted skins are where the
product explodes. CT-500's acceptance battery never observed this
because its corpus-row replay is `#[ignore]`d (the landing reported
"1 passed / 1 ignored" as green).

## 3. The diagnosis (one paragraph)

All five hanging rows sit in `bd_facts` on boolean admission nodes;
the hot loop is `isolate_patch_leaves`'s subdivision, dominated by
`patch_range` -> `numerator_range` interval products and
`bernstein_iv`'s O(degree^2) allocations, with `Expansion::grow` in
the bracket path — a bounded-per-patch but globally unbounded
computation that the 120 s ceiling never constrains. It is slow
certification, not a deadlock and not a leak (94% core, flat RSS).

## 4. The fix (design; owner directive: BUILD the parts, do not refuse
them — the refusal vocabulary stays only as the soundness backstop)

The rows are valid parts. The hang is not intrinsic to the geometry; it
is an **enclosure-quality problem**: interval evaluation of the Bernstein
basis over a box (`bernstein_iv` + `numerator_range`) suffers the
classical dependency blowup, so the enclosure diameter shrinks too
slowly for `ISOLATION_TOL = 1e-9` to ever be reached at corpus degrees.
The machinery needs three changes, in order of importance:

**Fix 1 (the formal core): subdivide the control net, not the basis —
de Casteljau with the convex hull property.**

Replace `bernstein_iv` + `numerator_range` interval evaluation with the
standard Bernstein subdivision identity: de Casteljau splitting the
patch at `u = 0.5` (resp. `v`) produces the two child patches whose
control nets are exact, and the **convex hull property** states the
child's surface is contained in the hull of the child's control points.
So the enclosure of a box is the axis-aligned hull of its (subdivided)
control net — no interval basis, no `ipow` chains.

Why this converges where the current enclosure does not: for a C^2
patch over a box of parameter width h, the control-point hull deviates
from the surface by O(max|P''| h^2) — **second-order (quadratic)
convergence in the box width**, versus ~O(h) plus an additive
dependency floor for interval basis evaluation. Concretely: reaching
`iso_tol = 1e-9 * scale` needs

- current machinery: depth where h * blowup-factor <= 1e-9 — the
  dependency floor can make this unreachable (the observed hang);
- hull enclosures: h <= sqrt(1e-9 / |P''|) ~ 1e-4.5, i.e. **~15
  subdivision levels per axis** (2^30 worst-case leaves becomes ~30
  boxes on a path; `ray_slab` pruning makes the visited set far
  smaller).

Cost per subdivision: de Casteljau is O(rows*cols) per split, and a
depth-first walk **inherits** the parent's split control net, so the
amortized cost per visited box is one split O(rows*cols) — replacing
O(rows*cols + degree^2) interval products *per box* in the current
code. Rational patches: subdivide the homogeneous net (A and W
together); the weight hull stays certified-positive per child box
(a positive weight net stays positive under hull subdivision — the
convex hull of positive values is positive), so `A/W` enclosure per
child is the outward quotient of the two hulls, exactly the current
`Iv::div` contract.

**Fix 2 (needed for the bracket to stay exact and cheap): keep
expansions at the leaves only.** The exact `Expansion` arithmetic
stays where it is soundness-critical (the volume bracket), but the
per-box subdivision work above is plain f64 hulls — no per-box
expansion growth. This removes the `Expansion::grow` churn observed in
the samples.

**Fix 3 (the soundness backstop, small): a work budget that fires
rarely.** Thread an operation counter through
`certify_boolean_volume(_rational)` -> `patch_crossings` ->
`isolate_patch_leaves`, returning the existing
`MembershipRefusal::MembershipIndeterminate` on exhaustion. With Fix 1
the budget should never fire on valid parts; it exists so that a
genuinely pathological carrier degrades to a typed refusal instead of
a ceiling hang. The refusal vocabulary is unchanged; no valid part is
refused by design — if the budget fires on a valid part in practice,
that is a bug report against Fix 1's enclosure quality, not an accepted
outcome.

**Fix 4 (process, mandatory): run the ignored battery at acceptance.**
`atlas_acceptance_r4_corpus_rows_recorded` is `#[ignore]`d so the
normal suite stays fast — correct — but CT-500's landing reported
"1 passed / 1 ignored" as green. The acceptance event for any packet
whose contract mentions the 120 s ceiling MUST run
`cargo test -p truck123d --test atlas_acceptance -- --ignored`.
Recorded as a discipline note in STATE.

### Expected outcome

- per-box cost: O(rows*cols) one-split amortized (vs O(rows*cols +
  degree^2) now);
- subdivision depth to isolation: ~15/axis (vs unreachable now);
- the five rows: constructed and certified under the 120 s ceiling —
  green with brackets, not refusals;
- soundness unchanged: hull property and outward quotient are
  conservative; every number the machinery emits still proves what it
  claimed.

## 4b. Legacy note (superseded posture)

The original draft of this section proposed the work budget as the
PRIMARY fix (typed refusals for the five rows). Owner directive
2026-09-16: the rows are valid parts and must be BUILT; refusal is a
backstop only. Fix 1/2 are therefore the landing's substance; the
budget (old Fix A) is demoted to Fix 3.

## 5. Artifacts

- `loop/scripts/rip_profile.py` — the RIP sampler (steps 3-4)
- `loop/scripts/ret_profile.py` — stack-return-address sampler
- Probe outputs: `%TEMP%/opencode/stack_*.txt`, `hot_rips.txt`
- The five rows' delta verdicts:
  `loop/results/R4-DELTA-DNF-ROWS/r4_delta_verdicts.json`

## 6. RUNTIME ANALYSIS (2026-09-16, post-MEM-1): where the >10 s rows actually spend time

Method: whole-run stack-return-address sampling (loop/scripts/runtime_profile.py �
page-wise ReadProcessMemory at Rsp per suspended thread, 0.3 s cadence for the
row's entire wall; NOTE the monolithic single 64 KB read fails ~80% with
ERROR_PARTIAL_COPY at stack tails � read 4 KB pages and skip failures), leaf RIP
sampling, and llvm-symbolizer against a debug-symbols build
(CARGO_PROFILE_RELEASE_DEBUG=true CARGO_PROFILE_RELEASE_STRIP=none, direct cargo �
the queue forwards no env). Rows: f1/monocoque 27.0 s, f1/engine_cover 15.7 s,
f1/cockpit 47.3 s; 2900-8800 samples each.

### 6.1 The measured hot frames (common to ALL three rows)

1. tlas_retire::visit::<membership::HierarchyOracle> (atlas/retire.rs) � up to
   12.8% (monocoque's #1 frame). The flux-tree retirement visit runs per
   d_facts call and invokes the membership oracle per BVH node
   (bd_bridge.rs:12721 HierarchyOracle::membership -> the membership primitive
   per unresolved node).
2. serde_json serialize + deserialize everywhere: ser::Compound,
   ContentDeserializer, <u64 as Display>::fmt, zmij::write::<f64>. Two
   sources: (a) content_key (bd_bridge.rs:4490) computes the facts-memo key by
   serde_json::to_vec(value) � **the whole subtree is serialized to JSON just to
   hash it, on every 	ree_facts call**; (b) the pyo3 boundary parses the node
   JSON and re-serializes the Facts per verb.
3. 	ree_facts / 	ree_facts_uncached (bd_bridge.rs:4721/4734) +
   count_and_union (4951) + 	op_volume_bracket (5471): the per-verb recursion
   re-derives the WHOLE growing tree's facts from scratch on every boolean verb
   of the corpus script � O(N^2) over a script of N verbs, because each verb's
   tree is a new content key (the memo only helps content-IDENTICAL repeats).
4. lux_tree (bd_bridge.rs:12681) rebuilds the FluxNode tree (fresh Vec
   allocations per node) per call; __rdl_dealloc/copy_to_nonoverlapping/vec
   churn is the measured allocation signature (leaf in ntdll heap for the large
   majority of samples).

The geometric membership/certification work itself is NOT the dominant cost
anymore (MEM-1's subdivision funnel: cockpit's volume bracket now certifies in
seconds). The dominant cost is tree-walking + JSON + allocation overhead paid
per verb, quadratically over each script.

### 6.2 Specific lines (the loop sites)

- bd_bridge.rs:4490 content_key -> serde_json::to_vec � subtree serialization
  per memo-key computation.
- bd_bridge.rs:4721 	ree_facts / 4734 	ree_facts_uncached � the per-verb
  full-tree re-derivation (count_and_union, top_volume_bracket, seam, metadata).
- bd_bridge.rs:12681 lux_tree � FluxNode tree rebuilt per call.
- bd_bridge.rs:12721 HierarchyOracle::membership � per-node oracle; the
  membership primitive runs per unresolved node with no cross-call amortization.
- atlas/retire.rs isit � the walk that drives 2.
- pyo3 boundary: __pyfunction_bd_facts (parse node JSON) + Facts -> JSON
  (serialize, zmij/u64 formatting).

### 6.3 The wins, in expected-size order

1. **Hash without serializing**: replace content_key's serde_json::to_vec
   with an incremental content hash computed during the tree walk (or hash the
   already-parsed TreeNode via a visiting hasher). Removes the O(tree) JSON
   alloc per memo lookup � pure win, bit-identical keys if the hasher is
   canonical (careful: key stability changes invalidate the process memo only).
2. **Per-subtree fact caching**: count_and_union/	op_volume_bracket should
   consume memoized CHILD facts (children of node N are content-identical to
   previously-seen trees) instead of re-deriving from leaves � turns the O(N^2)
   script cost into O(N) amortized. The memo infrastructure already exists.
3. **Keep the flux tree + patch hierarchies across verbs**: lux_tree and the
   MEM-1 patch hierarchies are functions of the operand patches, which repeat
   across a script's verbs; cache per content-keyed operand, not per call.
4. **Trim the serde boundary**: one parse at entry, one serialize at return;
   no internal Value round-trips.

Soundness note: all four are representation/caching changes; every certified
number still comes from the same primitives. 1+2 alone should bring the three
rows well under 20 s (the geometric core is already seconds).
