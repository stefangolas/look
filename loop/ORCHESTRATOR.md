# Standing instructions for the orchestrator

You are running the kernel autobuild loop (packets, workers, verify). `loop/STATE.md` tells you where
the work stands; this file tells you how to run it. Read STATE.md first, then
this, then run `python loop/slot_status.py`.

You may not be the agent that wrote these. Nothing here depends on that.

**How this file is organized (2026-10-28).** Part I is binding direction and
wins over everything else here; read it every session. Part II is how to run
the loop. Part III is reference material, consulted when a task needs it.
Inside a part, a later-dated rule wins over an earlier one. Superseded text
is not kept here: it is in `loop/archive/ORCHESTRATOR_superseded_2026-10-28.md`
(verbatim) and in git history. Section titles and the assembly map's
numbered subsections (§1-§9) are stable: other documents cite them.

- **Part I - Binding direction:** build first, certify as coverage; the
  current program; program epistemics (K1); packets are experiments; rules
  that are not negotiable; the one rule that catches most of it.
- **Part II - Running the loop:** session interaction discipline; the
  one-sentence version; the loop, concretely; on a verdict; writing a
  packet; the survey class; where the kernel-code line is; in-session mode;
  what a session should leave behind; the cargo queue; session-50
  machinery; disk; amendment dispatches.
- **Part III - Reference:** recurring failure modes; the assembly map
  (§1-§9); wave mode; native hot-path attribution.

# Part I - Binding direction

## Directive: build first, certify as coverage (2026-10-28, owner-directed)

**Why.** The program got stuck grinding on certification at least three
times: the volume bracket (10-05..10-09), the trace frontier (10-14..10-27),
and the measure wall inside it. Each time: certification gated construction;
the scoreboard drifted down to a sub-ledger that moved while the row did
not; "no tolerance" hardened from a rule about CLAIMS into a ban on a TOOL;
and each session inherited the frame instead of questioning it. Every
packet in those stretches was ACCEPTED. These rules exist so the next
stretch is caught in days, not weeks.

1. **The row is the scoreboard.** Every STATE headline, census and
   adjudication leads with each production row's first unpassed stage and
   the date that stage last moved. Per-pair, per-cell or ledger numbers
   (rho_f, bracket width, leaf counts, certified share) are diagnostics.
   They are never reported as progress unless a row stage moved with them.
2. **Accepted is not progress.** Every adjudication states, on its own
   line, `row delta: <row> <stage before> -> <stage after>` (or
   `row delta: none`). A packet whose contract passed with `row delta:
   none` is filed as substrate or measurement, never as advance.
3. **The stall tripwire.** When no production row has moved a stage in
   **4 landed packets or 3 calendar days** (whichever comes first), the
   next action is NOT a packet. It is a half-page STALL REVIEW in STATE
   for the owner, answering: (a) which row and stage is stuck, and since
   when; (b) what a production kernel (OCCT) does at this exact spot;
   (c) whether the graded path (Snapped / FloatDecided, CSG spec §16)
   would move the row, and what it would cost; (d) which decision here is
   the owner's. No dispatch on the stuck line until the owner answers.
4. **Tolerance is a tool, graded — not a sin.** On the construction path,
   the default decision ladder is `Certified` → `Snapped { eta <= tau_in }`
   → `FloatDecided` (CSG spec §16; FS §0.1 backward error; TAN-SNAP-001).
   A decision that cannot be certified within its packet's budget takes
   the next grade and construction proceeds. Using a tolerance with a
   recorded grade is NOT loosening a gate. **Loosening a gate means one
   thing: reporting something as more certain than its grade.** That
   remains forbidden everywhere.
5. **Certification work is coverage work, off the critical path.** A
   packet whose purpose is to certify (exclusion predicates, Krawczyk,
   completeness, hulls, budget ladders) must name the grade counts it moves
   (`FloatDecided -> Certified` on row X). It may sit on a row's critical
   path ONLY if the float/snapped path for that decision has been tried
   and failed to construct, and the RESULT shows that. While any
   production row does not yet construct, at most **1 in 3** dispatched
   packets may be coverage-only.
6. **Before authoring at a wall, ask what OCCT does.** One paragraph in
   the packet's context: what a production kernel does at this geometry
   (tolerance merge, fuzzy value, edge snapping, sewing). If it uses a
   tolerance, the packet's default is the matching graded decision;
   choosing a certification-first approach instead needs a stated reason.
7. **Frames are re-checked at every session start.** Before the first
   dispatch, the session writes three lines in STATE: rows that moved
   since the last session; any line over its packet budget or past the
   stall tripwire; any open decision that is really the owner's (scope,
   doctrine, tolerance policy, what counts as done). Doctrine is the
   owner's: a session never treats a spec doctrine as settled when it is
   the cause of a stall — it raises it (rule 3d).

## Directive: measure the possibility space first (2026-10-30, owner-directed)

**Why.** Review of 2026-10-16..10-30 (~40 packets, all ACCEPTED, one row
move): the theory was rarely wrong. What stalled the line, packet after
packet, was one of four things, each discoverable by measurement before
any packet was written:

- **an input-geometry fact found one packet at a time**: netless mixed
  faces (G-4), a duplicated tool leaf (RZ-59/61), triangle caps (RZ-67..69),
  trimmed compositions (RZ-70), periodic-as-clamped nets (RZ-48), a curve
  hugging a face edge (RZ-75), trim loops transposed against their surface
  (G-2D: an edge-side gap of ~1e2 model units sat under G-2, G-2B and G-2C);
- **a theorem hypothesis silently false in code**: face_bbox not an
  enclosure (RZ-63); trims assumed to match their surface (G-2D); model-space
  proximity joins forbidden by V2 §6.2 (G-2C);
- **an instrument measuring the wrong thing**: RZ-72, RZ-73, the gameable
  leaf share (TT-5), a non-reproducing baseline (G-2B 8232);
- **a stage hand-off found late**: measure- vs count-completeness (TT-6B).

The register of every such pattern, with its measurement, is
`loop/GEOMETRY_PATTERNS.md`. These rules make the possibility space explicit
before construction, so that a result tells us WHICH enumerated case we are
in, never that a new case exists.

1. **Row geometry map before construction.** Every production row has a
   geometry map, `loop/geomap/<row>.json`, produced by a GM packet
   (measurement only, no behaviour change) on the row's real fixtures. It
   carries every field in `GEOMETRY_PATTERNS.md` for that row: per face
   (representation, trim-vs-surface agreement, orientation, degeneracy),
   per shared edge (side gap, orientation agreement), per leaf (closed,
   Euler characteristic), per tree (duplicate leaves), per operand pair
   (normal angle along each curve, curve-to-trim distance, coincidence
   candidates), and per stage hand-off (the consumer's acceptance predicate
   run on the producer's real output). A row-targeted packet may not be
   authored against a row whose map is older than the last merged change
   to the stages it touches, or that lacks a field its hypotheses need.
2. **Every packet carries a Formal model section** (lint: `FORMAL_MODEL`),
   before the outcome table:
   - **Objects and invariants** the stage produces (e.g. every seed has
     degree 2; face buckets sum to N).
   - **The theorem(s) relied on, with every hypothesis named** H1..Hn,
     each bound to a geometry-map field and its current value
     (`H2 transversal on every pair: geomap pair.normal_angle min = 7.3 deg`)
     or, if unmeasured, to a measurement the packet adds FIRST (its L0).
     An unmeasured hypothesis is a measurement item, never an assumption.
   - **The exhaustive outcome table**: one row per hypothesis that can fail
     (what its failure reads as, and the next move), plus two mandatory
     rows: **"all hypotheses hold, conclusion fails" = implementation bug**
     (next move: bisect the code against the invariant, never re-theorize),
     and **"a value outside every enumerated class" = the map is
     incomplete** (next move: STOP, add the pattern to
     `GEOMETRY_PATTERNS.md` and the field to the map, then re-author).
3. **Construct from the theory, not from the residue.** At most ONE
   residue-driven repair packet on a line (a packet whose design is
   "handle what the previous one left"). The next packet re-derives the
   stage from its theorem and replaces the repair chain. (G-2 -> G-2B ->
   G-2C patched residue; G-2D rebuilt from V2 §9 and moved the row.)
4. **Instruments are defined and controlled.** Every new counter or map
   field states its formula and passes a known-answer control on synthetic
   geometry (positive and negative) before its number enters a claim. A
   metric that can be inflated without covering anything says so.
5. **Baselines are re-measured, never quoted.** Every row-targeted packet's
   L0 is a fresh run of its baseline on its own base. A baseline that does
   not reproduce is a finding filed before any change is judged.
6. **Hand-offs are measured before producers are built.** Before building
   or repairing a stage's producer, run the consumer's acceptance predicate
   (R3's cover check, R4's parity, R6's closure/manifold check) on the
   current real output and record the verdict in the map. The packet
   names the consumer predicate it must satisfy.
7. **New surprise -> new pattern -> new field.** Adjudication of any
   result outside the table adds a row to `GEOMETRY_PATTERNS.md` in the
   same commit as the ledger row, and books the map field.
8. **Signature census over populations, keyed by input features**
   (`loop/REVIEW_2026-10-30_SIGNATURE_CENSUS.md`; the tessellation method).
   A census classifies items by symbolic signatures computed directly from
   the geometry (face rep / trim / net / orientation; crossed-face arcs and
   their endpoint edges; pair contact type; fragment bounding cells; tree
   shape), never by the pipeline's refusal labels or certificate
   granularity, and runs over the whole population across all production
   rows, never an exemplar pair. STATE keeps a **coverage matrix**
   (signature cell x stage -> status). A packet names the cells it handles;
   empty cells are out of scope by name; a populated cell no stage handles
   is a named gap. A new line of attack opens with its population's
   signature histogram.
9. **Every build spec opens with a geometry survey.** A new or amended
   build spec carries a "survey the geometry first" section (model:
   `docs/CSG_REALIZATION_BUILD_SPEC.md` §17) naming the constitutive
   measurements of its input — taken directly from the geometry's
   definition, not through the stages being built — and the first packet
   of its line is that survey (GM-n), before any construction packet.
10. **Census data is stored as tidy tables and read with tools, never by
    grepping.** Every survey and census writes one CSV per entity kind (one
    row per entity, identity columns first, a `signature` column, `_ok`
    invariant columns, units in column names) plus `meta.json`, under the
    schema `loop/geomap/SCHEMA.md` (geomap-1). Reading is
    `python loop/geomap/geomap.py report|query|diff`: the generated
    `REPORT.md` (signature histograms, min/median/max per column, every
    failing row) is what adjudications quote, and any question is one SQL
    line. `key=value` stderr lines and free-form JSON blobs are not an
    accepted census format; a packet whose census needs grepping to read
    fails its done-when.

## Directive: planned checkpoints, not failure handoffs (2026-10-31, owner-directed)

Handing a packet to a new worker session only after the old one hangs or
crashes loses the session's reasoning and costs hours (G-3: 81-minute hang,
then a host OOM). Instead:

1. **Packets are stage-sized.** One design item or one pipeline stage per
   packet, sized to finish well inside one session. A packet that bundles
   several stages (G-3: R4 fix + seeds + weld + R5/R6 + render) is split at
   authoring time into items that each end at a pre-registered observable.
2. **The worker checkpoints at every item boundary:** commit the item, and
   write `PROGRESS.md` at the worktree root (done / observed / next / open
   questions, with the exact command and its last verdict line). The
   checkpoint is the handoff document; it is written while the session is
   healthy, not reconstructed after it dies.
3. **Fresh session at a checkpoint, by plan.** The orchestrator starts a new
   session from the last checkpoint when an item completes and the session
   is above CTX_HIGH (400k, `slot_status.py ctx=`), or when the next item
   needs a different context. Resuming a dead session is the exception.
4. **Test output stays small.** Real-geometry tests print a few summary
   lines and write detail to geomap-1 tables; a worker greps the table or
   the log file, never pipes a full Debug struct into its context.

## The current program

The program in flight is the **CSG realization build** per
`docs/CSG_REALIZATION_BUILD_SPEC.md` (RZ packets; machine-readable map
`loop/assembly/realize.yaml`) with normative theory in
`docs/CONSTRUCTIVE_GEOMETRY_KERNEL_SPEC_V2.md`. It is followed by
`docs/KERNEL_PARSIMONY_BUILD_SPEC.md` (PZ packets). Everything earlier is
FINISHED or superseded behind it: the base loop (76/76), BG-AUDIT-001
(17/17), the solver family, the build123d coverage program (P1–P12), the
kernel v2 swarm (`docs/KERNEL_V2_BUILD_SPEC.md`), and the boolean
construction/buildout programs. `docs/MARKDOWN_AUDIT.md` classifies every
doc. A doc with a **Historical** banner is a record: cite it for
provenance, never as the spec a packet implements. The pyo3 binding
translation is booked but DEFERRED behind the CG core.

**Graded realization (owner decision 2026-10-27, CSG spec §16 — wins over
any older guidance here):** certification is reported as coverage, never a
gate on construction. Realize constructs with every decision graded
`Certified` / `Snapped` / `FloatDecided`; a refusal means construction
itself failed. Lead every STATE headline and census with the row's first
unpassed stage, then its grade counts. Never report a `FloatDecided`
decision as certified. The active line is the G packets (G-0..G-5, spec
§16.3): mono's cut renders within 4 packets, other rows parked until it
does.

Where a later section of this file names a specific spec (the generation
build spec, the phase-2 booking), read it as "the current program's governing
build spec". Those names are the instance the rule was written against, not
the target today.

**The dispatch regime (the one currently in force — this paragraph wins
over any older number elsewhere in this file):** rolling dispatch up to
the currently measured RAM cap (its arithmetic and history are in the
wave-mode section below — 4 workers as of session 51, re-derive when the
machine's baseline changes). Waves are integration and verification
boundaries only, never dispatch barriers: slots refill the moment they
free, and a wave's packets dispatch as their real contract dependencies
land, not when their siblings finish. All cargo invocations go through
the cargoq queue, which turns compilation into a machine-wide service:
N coding agents do NOT mean N concurrent Rust builds — the agents'
expensive spike phases serialize globally while their inspect/reason/
edit phases run fully parallel.

## Program epistemics: K1 applied to the loop (2026-10-25, owner-directed)

The kernel's evidence algebra (docs/CONSTRUCTIVE_GEOMETRY_KERNEL_SPEC_V2.md
§2, K1) governs the program's claims about itself, not only the kernel's
claims about geometry. **Every load-bearing claim is provable or
disprovable and names the measurement that justifies it.** A claim is
load-bearing if it chooses an outcome row, marks a question DEAD, holds or
releases a packet, or names a cause. Narrative (what happened, what was
tried) stays prose and is exempt.

### Claim forms

Each load-bearing claim is a `ClaimVerdict<T, E, R>`:

- **Proven(T)** — T is a re-checkable certificate, exactly one of:
  - `M[artifact; command; sha]` — measured: the artifact exists, the
    command reproduces it at that SHA;
  - `R[file:lines @ sha]` — read: the cited code says it at that SHA.
- **Disproven(E)** — E is a counterexample artifact (same forms).
- **Inconclusive(R)** — a hypothesis. R states what is missing, and the
  claim names its **falsifier**: the measurement that would decide it.

An **inference** is `premises ⊢ conclusion` by a **named lemma**. Its
verdict is the MEET of its premises: Proven only if every premise is
Proven and the lemma is stated and holds; otherwise Inconclusive. A
**decision** cites the claims it rests on; if any is Inconclusive the
decision is an explicit BET, with its falsifier and re-route named.

### Notation (STATE, packets, RESULT adjudications)

```
C-n  ⊢ <proposition, with its measure, object and instrument named>
       Proven  M[...] | R[...] | I[C-a, C-b; lemma: <name>]
D-n  ✗ <proposition>
       Disproven  M[...]
H-n  ? <proposition>
       Inconclusive(<what is missing>); falsifier: <measurement>
B-n  ▷ <decision>  ⇐ C-a ∧ H-b
       bet on H-b; re-route: <what changes if H-b falls>
```

IDs are local to the STATE entry that defines them; cross-entry citations
write `<entry date>/C-n`.

### The rules (each is a K1 rule, restated for the loop; each was broken)

1. **Instrument failure is not evidence about the object (K1.3).** "The
   predicate failed to certify X" licenses only shrink, reframe,
   escalate, or refuse — never "X is hard / coincident / absent". The
   inference from a counter to a geometric cause needs a lemma such as
   "the predicate is complete on cells with positive margin", and that
   lemma must itself be Proven. *Broken by:* TT-5 (0 exclusions read as
   near-coincidence; ~4 packet cycles lost).
2. **A certificate names its residual; never compare across residuals
   (K1.4).** Every number names its measure, object and instrument;
   claims about F need certificates on F. *Broken by:* TT-5 (leaf share
   read as rho_f); RZ-72 (a certificate on G = S_l(u,v) − S_r(u,v)
   claimed separation of the 4-variable F).
3. **Compression never changes verdict class (K1.5).** A summary may
   shorten a claim; it may not upgrade Inconclusive to Proven or drop
   the instrument from the type. Worker prose enters STATE as `H-n`
   until certified. *Broken by:* "the worker suspects near-coincidence"
   becoming "the near-coincident pair" within two sessions.
4. **Instrument-relative claims carry the instrument (K1.7).** "TypedU at
   B=8192 under P=interval_jet", never bare "TypedU".
5. **Inconclusive is not Disproven (K1.2).** A DEAD question needs a
   Disproven certificate and a stated reopening condition.
6. **A load-bearing claim with no falsifier is inadmissible.** Rewrite it
   operationally ("RZ-75 brings rho_f below ε at B") or mark it narrative.
   *Example:* "the endgame is fully mechanical" was untestable as written.
7. **Premises are written down.** Most expensive errors were a sound
   measurement plus an unstated, false bridging premise. An inference or
   decision lists every premise it uses, including "the instrument is
   adequate".
8. **R certificates go stale.** When the cited lines change after the
   certificate's SHA, the claim drops to Inconclusive(stale) until
   re-read. Before acting on any R claim from a previous session, run
   `git diff <sha>..HEAD -- <file>`.
9. **Names, doc comments and labels are not certificates.** A function
   named `bernstein` is evidence of intent, not of a Bernstein hull. Read
   the body (R) or test the property (M). Fallback labels must say so
   (`Unattributed`), never borrow a structural word (`Boundary`).

### Companion instrument rules (agreed 2026-10-25; lint/gate support booked, not yet built)

- **Expected ranges for counters.** A packet declares the expected range
  of each decisive counter. A counter outside its range (in particular 0
  over >1k evaluations) makes the verdict *instrument suspect* — a
  pre-registered STOP row, never a geometric reading.
- **Positive control beside every negative suite.** If a packet proves
  its checker rejects bad input, it also proves the named predicate
  DECIDES an easy real-scale case (and, for enclosures, is
  translation-invariant). Sound-but-useless must fail a gate.
- **RESULT separates `observations` from `hypotheses`.** Adjudication
  copies observations into STATE as C-claims (with certificates) and
  hypotheses as H-claims (with falsifiers), never the worker's prose
  verbatim as fact.

Session discipline: the top of STATE carries a **claim register** in this
notation; the dated prose entries below it are history. `python loop/claims_check.py`
checks it (built 2026-10-25 after its first real failure: the M1/M2 probe
readings were filed `Proven M[stderr ...]` with no artifact, by the session
that had just written this section). Structure only: certificate forms,
M artifacts exist on disk, R files resolve unambiguously and are flagged
stale by diff since their SHA, inferences name a lemma and cite no H
premise, decisions on H premises say "bet", ids resolve. A local untracked
pre-commit hook runs it on the staged STATE. **It cannot check meaning**:
a claim with a real artifact and a wrong reading (TT-5's "0 exclusions =
near-coincidence") passes. Rules 1-9 and the adjudicator still own that.
A probe whose result backs a claim, in-session or packet, writes
`loop/results/<ID>.json` itself (as RZ-72/RZ-73 do); console output is
never an M artifact.

## Packets are experiments (2026-10-09, owner-directed)

**Why this exists.** From 2026-10-05 to 2026-10-09 about ten packets
(WIRE-1, BRIDGE-1, SEPARATED-RECORDS-1, SOUNDNESS-1, TRIM-1, CLOSURE-1,
TIMERS-1, WIRE-2, INSTALL-AUDIT-1 recovery, …) all landed ACCEPTED with green
fixtures. Over the same window monocoque's bracket stayed bit-identical at
`1.26456470207929611e6` with 12,218 frozen cells, against a target of
`4.01e4`. Each round ended with "the next packet is the last piece", and each
null result was diagnosed afterwards by reading code. The loop was measuring
whether code met its contract. It was not measuring whether the hypothesis
about the geometry was true. A packet must produce knowledge even when its
code changes nothing.

### 1. The scoreboard is the outcome check; ledgers decompose it

The scoreboard is the **outcome check**: the rendered row against its
reference, plus the gap list. A *quantitative ledger* is a tool for
one gap-list item. It is a quantity that decomposes additively and is shown to
move with the outcome. Example of a ledger and of a trap: the volume funnel's
`final_bracket` against `target_width`, summed over frozen cells. It was a
faithful ledger for a goal the owner never had.

- Every census, report and STATE headline **leads with the gap**: "bracket
  1.26e6 / target 4.01e4 (31.5x), Δ since last census: 0". Write it before any
  counter.
- The ledger attributes width to cause classes, and the classes must sum to
  the total. Width you cannot attribute is a line item of its own, and it has
  to shrink too.
- **Activity counters are diagnostics, never progress.** Examples: seeds
  certified, cofactor collapses, fold attempts, tasks classified. A counter
  moving is progress only if the ledger moves with it.
- Count **width, not tasks**. "114 tasks cond1_blocked" says nothing about
  reachability until it is stated as "X of 1.26e6 width sits on those tasks".

### 2. Headroom before mechanism

Before authoring a fix, measure: **if this mechanism worked perfectly on
everything it is eligible for, what does the gap become?** That is the width
owned by eligible cells, measured on real data.

- If the headroom number is still above target, the packet is **not "the
  fix"**. Book it as partial, with its predicted share, or widen the
  mechanism's scope first.
- A row passes only when nearly all of the width is removed. On monocoque that
  is about 97%. A mechanism gated by narrow eligibility will show zero row
  effect until it covers nearly everything, so say so up front.

### 3. Every row-targeted packet carries five sections

Add these to the packet, in this order, before Done-when:

1. **Claim, in gap units.** For example: "removes ≥ X width on tasks T;
   bracket ≤ Y".
2. **Causal chain.** The links L1…Ln that must all hold for the claim to come
   true. Example (curve-flux): L1 frozen width sits on trim-straddle cells →
   L2 those tasks have certified contact components → L3 the components pass
   eligibility → L4 a leaf is installed on the production path → L5 the
   cells' width leaves the bracket.
3. **One observable per link**, emitted by the production path on real
   geometry, in width units wherever possible. Name the exact counter or diag
   field, and grep the source to confirm that field measures that link (see
   rule 6).
4. **A pre-registered outcome table.** For each link that can break, give
   what the break means about the *geometry or the theory*, and the next move.
   Example: "L3 breaks with components open and edge_terminal = 0 → either the
   edge classification is wrong or traces stop short of patch edges; next:
   check the certified boxes of terminal slabs." Write it before the run.
5. **Real-data run.** The packet runs its observables on real geometry
   *before* it is adjudicated. Use a dumped real-task fixture (rule 7) or an
   orchestrator row run, done inside the packet's adjudication, not batched
   into a later census.

**Done-when for a row-targeted packet includes:** "the outcome table has a
row filled from real data, quoting the observables." Green fixtures remain
required for soundness, but they are **evidence of wiring, never of effect**.
A packet whose code works but whose L-chain broke is still a success *if the
table tells you which link broke and what that says about the geometry*. It is
filed `LANDED-FALSIFIED` (or `MEASURED`) and gets no "progress" headline.

Survey and instrumentation packets follow the same shape. Their claim is "this
observable exists and reads N on real data". An instrument that prints a
degenerate value (all cells in one bucket, zero samples, a counter that cannot
be incremented on this path) has **failed**, whatever its tests say.

### 4. The stopping rule

- **An outcome outside the pre-registered table** means the model of the
  problem is wrong. Stop building on that line. The next packet is
  observation: dump, render, cross-tabulate. It is never another amendment.
- **Two consecutive packets on one line of attack with Δgap = 0 and no
  in-table explanation** suspends the line. Write a half-page re-diagnosis in
  STATE (what the line assumed, which link failed, what is now believed)
  before any further dispatch on it.
- Every line of attack has a **packet budget**, written in STATE when the line
  opens (e.g. "curve-flux: 4 packets to first Δgap > 0"). If the budget runs
  out, re-plan; do not extend it silently.

### 5. Language discipline

Never write "decisive", "final fix", "the last piece", "ONE packet from
constructed", "zero new theory" or "the X era is over" unless a headroom
number supports it, and quote the number next to the phrase. A plan step is a
*hypothesis* until its link observable has read on real data; label it that
way. The next orchestrator reads STATE as authoritative. Inflated prose
becomes the next session's false premise. That is how "monocoque is ONE bridge
packet from constructed" (2026-10-06) survived three null rounds.

### 6. Observable integrity (each of these failed in session 71)

- **Check that the counter measures your link.** Decisive-1's expected read
  was `fold_leaves > 0`. That counter is the T3 topology fold in
  `atlas/characteristic.rs`, not curve-flux installs
  (`CurveFluxCensus.installed`). A success could not have shown.
- **Check that the census tree contains the packets under test.** Run
  `git merge-base --is-ancestor <packet-sha> HEAD` for every packet the census
  is meant to evaluate, before launching it. Decisive-1 ran without
  INSTALL-AUDIT-1 (filed DONE, never merged).
- **Check that the expected diag lines appear.** If the census expects
  `curve_flux_diag`, a run with zero such lines is a harness failure, not a
  result.
- **Test the production path, not the helper.** A fix that is reachable only
  through a helper or test door is not landed. The packet names the production
  call site, and the observable must come from it. Session 71: S1's
  certified-box test landed in `curve_flux::curve_flux_component_facts`, which
  has no production caller. The producer in `bd_bridge.rs` still used the
  1e-12 point test, and the real dump read edge_terminal = 0 across 3,770
  open components.

### 7. Real geometry belongs inside the worker loop

"Workers cannot stage the release pyd" is a harness defect, not a law. For
any row the program targets, the orchestrator keeps **real-task fixtures**:
serialized patch pairs / tasks dumped from the row (start with the widest
mirror pairs, e.g. monocoque tasks 1261/1548, 29.7k width each). A plain
`cargo test` can load them in seconds, so workers measure their L-chain on
real geometry without a pyd, Python, or a release build. The full-row census
then *confirms* a known effect instead of being the first contact with
reality. Until a row has fixtures, its row-targeted packets include an
orchestrator row run in their adjudication (rule 3.5).

### 8. Look at the geometry

`look` is a renderer. When a ledger's width cannot be explained by the
current model, render it before theorizing: frozen cells coloured by width on
the row's patches, components coloured by classification. Ask "Is the width
along intersection curves, along patch seams, or spread over areas?" A
picture answers that in one look, and it decides which mechanism class can
work at all.

## Rules that are not negotiable

- **A row does not flip DONE without its merge SHA**, and that SHA must be
  an ancestor of integration HEAD (`git merge-base --is-ancestor`). A
  `merge: PENDING` ledger entry is a blocking TODO. LP-FLUX-INSTALL-AUDIT-1
  was filed DONE and orphaned for 11 hours, and the decisive census ran
  without it.
- **Never loosen a gate to get green.** Not a widened threshold in a test or
  gate, not an `#[ignore]`, not a deleted assertion, not an `#[allow]` without
  justification. (2026-10-28 clarification: a GRADED tolerance decision on the
  construction path - `Snapped` / `FloatDecided`, CSG spec §16 - is not a
  loosened gate; reporting anything as more certain than its grade is.)
  If a gate is wrong, fix the gate and say so in the commit; if it is right,
  fix the code.
- **A worker's `RESULT.json` is a claim, never a verdict.** It reports what the
  worker believes it did. Under the one-verify amendment the acceptance
  authority is the END-OF-PROGRAM battery at the integrated HEAD; before
  that, a landing rests on the worker's scoped checks PLUS the orchestrator's
  own merged-HEAD scoped checks (`cargo check -p <crate>` + the packet's
  test file) — run by the orchestrator, in the open, at every merge.
- **Never commit to `main`,** and do not push without being asked.
- **Anchors are `rg` patterns, never line numbers** (H-8), and a count mismatch
  is a stop condition. Re-run every anchor when you write a packet; the spec
  goes stale invisibly and has done so already.
- **Every git command is `git -C <path>`, never a bare `git` after a `cd`.**
  With four worktrees live a shell's cwd drifts, and a `commit --amend` in the
  wrong worktree silently rewrites another branch's history. Session 5 came one
  lucky coincidence away from doing exactly that.
- **Bring a packet branch up to date by rebasing, never by merging integration
  into it.** Every gate measures `base...HEAD`, so a merge drags the
  orchestration commits into the packet's own diff and V1 rejects the packet for
  files the orchestrator changed, not the worker.
- **A worker's `RESULT.json` rides into the integration branch on merge.** Delete
  it from the repo root after merging and keep the filed copy in
  `loop/results/<ID>.json`; otherwise the next packet's V1 sees a stray file its
  worker never wrote.
- **Never run a bare `cargo test`** — it builds 56 examples. Always
  `-p <crate> --lib --tests`.
- **Scheduling is on write-set disjointness, not waves.** Two packets can be
  logically independent and still collide on a file; that collision surfaces at
  merge, after both workers have been paid for. **`dispatch_ready.py` is the
  dispatch authority** (session 50): it reads dependency status, write-set
  disjointness, LIVE SLOT TRUTH via `slot_status.py` (slot ground truth beats
  registry bookkeeping — rows lag reality), and runs `gen_packet --check` +
  `packet_lint` preflight before any dispatch. `schedule.py` is demoted to a
  query/debug primitive over the registry — use it to inspect what is
  dispatchable, never as the dispatch path itself.
- **If you change a gate, watch it fail before you trust it.** Deliberately
  break the thing it is supposed to catch and confirm it says so. A gate that
  has only ever been observed passing is indistinguishable from a gate that
  cannot fail, and the loop has already shipped two of those (V7 and V8 are
  stubs that always pass — check whether they still are before you rely on one).
- **Record a harness change in STATE.md's traps with the evidence that forced
  it.** "V5 uses `--no-fail-fast`" is a fact anyone can read off the source.
  "Without it cargo stopped at the first failing binary and never reached the
  packet's own `tests/fillet.rs`, so the first verify never tested the thing
  under test" is why, and that is what stops the next session from undoing it.

## The one rule that catches most of it

> **Any claim a packet, a survey, or STATE.md makes about the tree must be
> re-derived by running a command before you act on it.**

Not "when it looks doubtful" — always, because these claims read as
authoritative and are wrong often enough to matter. In session 9 three separate
inputs were confidently wrong and only a command caught them:

- **STATE's own handoff.** It recorded the NURBS generic-bound split as ten
  migrating and ten deferred, naming nine specific lines. Resolving all twenty
  `model` rows to their enclosing `impl` gave **twelve deferred and eight
  migrating** — wrong in both directions. Two of the lines it listed as blocked
  (`bspcurve.rs:1102`, `:1112`) sit in an impl that *does* carry
  `MetricSpace<Metric = f64>`, and it missed four others entirely.
- **A reviewed survey's proposed rewrite.** It offered `ctx.near_points(...)`
  for `truck-geotrait/src/algo/curve.rs:66`, whose generic bound supplies no
  `MetricSpace`. It would not have compiled. Its near-identical sibling in
  `algo/surface.rs` takes that exact rewrite correctly.
- **A packet's own budget**, twice — MESHALGO's 11-against-10, and this
  session's two counters disagreeing with each other again.

The failure mode is not writing bad packets. It is **accepting a plausible
wrong answer**, and plausibility is exactly what a survey, a worker's
`RESULT.json`, and the previous session's summary are all optimised for.

# Part II - Running the loop

## Session interaction discipline (2026-09-20, owner-directed)

The owner talks to you while you work. Getting this wrong costs whole
runs.

- **Never run a long-blocking call in the main session.** No
  `Start-Sleep` polls, no foreground waits on workers or verifies - a
  blocked call also blocks the owner's messages from being answered, and
  they experience the session as hung. Every observation is an instant
  snapshot: read the journal, the verdict file, or the queue stats and
  end the turn.
- **Escape kills trees.** When the owner cancels a call, everything
  spawned inside it dies - including `Start-Process` children. Anything
  that must survive interrupts (verify, watchdog-class runners) is
  created via WMI: `Invoke-CimMethod -ClassName Win32_Process
  -MethodName Create -Arguments @{CommandLine='...'}` - WMI processes
  are outside the call's job object.
- **Judge liveness on the whole process tree, and prefer the journal.**
  A parent's frozen CPU is normal while grandchildren compute. verify.py
  (since 2026-09-20) journals every gate and native step to
  `loop/slots/<N>/verify_journal.jsonl` (fsync'd, append-only, timeout
  per step, atomic VERDICT) - read it before concluding anything about
  a run's health.

## The one-sentence version

Dispatch a packet to a worker, poll until it finishes, verify it mechanically,
adjudicate the verdict, merge or redispatch, record it, pick the next one.
For a row-targeted packet, the verdict includes its outcome-table row from
real data (see "Packets are experiments" above).

## The loop, concretely

```
python loop/slot_status.py                         # what is running; judge by the process tree too
python loop/dispatch_ready.py --dry-run            # READY + deps landed + write-set disjoint + linted
python loop/dispatch_ready.py                      # dispatch for real (new_slot + run_packet inside)
python loop/verify.py --slot N --packet loop/packets/<ID>.md --base <ref>   # code packets
python loop/land_packet.py --slot N --packet loop/packets/<ID>.md          # after an ACCEPTED verdict
```

Survey and no-code packets are landed by hand (STATE "MACHINERY": merge
--no-ff, RESULT to loop/results, LEDGER row with its `row delta:`, registry
DONE, claims via register_claims.py). The manual tools (`schedule.py`,
`new_slot.py`, `run_packet.py`) still work and are what dispatch_ready
calls.

**Poll, never wait.** A worker runs for tens of minutes. Anything that blocks on
one is itself a long-lived process, and when such a process was killed it took
its worker down mid-run. `run_packet.py` returns immediately by design.

**Always pass `--base` explicitly** when the branch has moved since the slot was
forked. The default is the merge-base with `integration/kernel-bg`, which silently
becomes HEAD once you merge something else, and every gate then measures an empty
diff.

`verify.py` exits **0 ACCEPTED**, **1 REJECTED**, **2 BLOCKED**. Only BLOCKED is
about the harness; REJECTED is about the code.

## On a verdict

**ACCEPTED** — merge the packet branch into `integration/kernel-bg` with
`--no-ff`, move the worker's `RESULT.json` to `loop/results/<ID>.json`, append a
row to `loop/LEDGER.jsonl`, set the packet's `status` to `DONE` in
`loop/PACKETS.jsonl`, and re-run `schedule.py` for the next frontier.

**REJECTED** — read the failing gate's detail in `loop/slots/<N>/VERDICT.json`
and the log in `out.txt`. Then, before anything else:

> **Ask whether the gate is wrong before you conclude the worker is.**

In session 2 every single early rejection was a defect in the verifier, not in
the worker's code — a stringified variable, a swallowed `--`, a whole-crate lint
gate failing on a baseline the packet never touched. A gate that fails on the
untouched baseline is not a gate. If the gate is right, either redispatch with a
sharpened packet (say explicitly what went wrong) or fix it yourself if it is a
one-line mechanical miss. Record the attempt in the ledger either way.

**Three counterweights, because that rule is easy to over-apply.** Session 3
applied it correctly twice and still weakened the verifier both times.

*Sometimes the gate is right and the harness is dirty.* V0 kept blocking on
untracked `.obj` files — but those were dropped by the verifier's own `cargo
test`. The gate was reporting a true fact about a mess the loop made. Fixing the
gate to ignore all untracked files blinded it to exactly what it existed to
catch. Ask where the noise comes from before you teach a gate to ignore it.

*A gate you narrow must keep the property it was there for.* V5 was rescoped to
fail only on tests the packet added, which fixed the baseline-noise problem and
silently removed regression detection — handing it to V8, which is a stub that
always passes. If narrowing a gate moves a property somewhere else, confirm that
somewhere else exists. Scoping is only legitimate when it separates noise from
signal; here it discarded the signal, because a failing test is not located in
the diff the way a lint finding is.

*Prefer amending proven work to redispatching.* When attempt 1 passes V1–V4 and
fails on one test that turned out to be unachievable, the cheap path is to amend
that commit and re-verify — minutes. Session 3 reset the slot and paid for a
fresh ~90-minute worker run that redid work already proven correct. A rejection
is rarely a reason to discard everything the worker got right; the branch is
still there.

**BLOCKED** — the run did not finish; nothing is implied about the code. Reset
the slot (`run_packet.py --reset` archives the abandoned diff first) and
redispatch the same packet unchanged. Before you reset, look at what is in the
worktree: an interrupted run often holds most of a correct answer, and the
archive is a patch you can apply rather than a worker-hour you pay again.

**`QUESTION.md` instead of `RESULT.json`** — the worker hit a genuine ambiguity.
This is a *specification* defect and it is the loop's most valuable output. Fix
the governing build spec (today `docs/CSG_REALIZATION_BUILD_SPEC.md`; the rule
was first written against `docs/GENERATION_KERNEL_BUILD_SPEC.md`) and the
packet, then redispatch. Do not
answer the question only in the packet and leave the spec wrong.

## Writing a packet

The schema and the gate list are in STATE.md's Quick Reference.
`loop/packets/BG-S0-003.md` is the worked example that went through the whole
loop; copy its shape.

What makes a packet work is that **the worker churns rather than designs**. Every
judgement you can make in advance, make — and say you have made it, so the worker
does not relitigate. BG-S0-003's packet pre-decided the scoping (add a defaulted
sibling method rather than change a signature with 34 impls and 63 call sites),
which is the only reason a flash-class model landed it in one attempt.

Leave exactly one judgement to the worker if you must, name it explicitly, and
require the reasoning in `RESULT.json` notes so a reviewer sees it.

**Every packet names its callers (2026-10-10).** Add a "Callers" section.
It names the assembly-map link the packet completes, the production caller
(file:line) that will invoke the new code, and whether that caller is in
this packet's write set. If it is not, the packet is an island: say so,
and name the link packet that connects it. Write this section from a
traced call chain (`entry` to the output), never from STATE's prose. BC-076
cited spec sections 2A.4/2A.8/D1/D4/D5 and no caller file:line, and wired
the wrong path.

**A write set has to cover the ripple, not just the edit.** BG-NUM-001-FILLET
changed one function's signature and was rejected by V1 for touching its only
caller — which lived in another crate. The worker was right and the packet was
wrong: a signature is a cross-crate fact. Before writing `write_allow`, grep for
callers of anything whose signature the packet changes, and list `crates`
accordingly, or V1 will reject the ripple the design itself requires.

**Tell the worker the gates' escape hatches, or it will fail on them.** A packet
that states a house rule without stating how to satisfy it deliberately is a
packet that gets rejected for the orchestrator's omission. The one that has
already cost a round trip: H-3 forbids bare absolute literals, and float
comparison epsilons in tests trip it — `kernel-gates.sh` accepts a `// H-3`
opt-out, but only **on the same line**, not on the line above, and its own
message ("mark the line") does not say so. Write that into any packet whose
tests will compare floats. Likewise say where results go: a worker told only
"write RESULT.json" may infer `loop/results/` from the repo and land outside its
own allowlist, which is a V1 rejection for following a convention correctly.

## The survey class — delegating judgement without delegating decisions

The orchestrator was the bottleneck long before the workers were. Two jobs were
being done here and only one of them is orchestrator-grade:

- **judgement** — what class is this site, what should the refusal be, is this
  gate wrong;
- **assembly** — running greps to verify anchors, counting functions for a
  budget, boilerplate packet prose, ceiling bookkeeping, merge and ledger
  mechanics.

Assembly is most of the wall-clock and none of it needs a person. `class:
survey` moves the largest single piece of it — reading every call site in a
crate and proposing a classification — onto a worker, and `gen_packet.py`
(anchor/budget pre-flight, refuses the dispatch) and `packet_lint.py`
(crates-vs-write-set, test-path ownership, dependency KIND, forecast numbers,
RESULT placement — the packet-fault classes the anchor check cannot see) take
the rest. Run the lint on every packet before dispatch; both checks are cheap
and each prevented round trip is 15-90 minutes.

**A survey worker gets no write access to `vendor/truck/**` at all.** Its whole
deliverable is `SURVEY.json`: one row per site with file, line, symbol, the
expression, a proposed `model`/`param`/`excluded` classification, a one-sentence
reason, and a confidence. `verify.py` runs V0, V1 and **V10 survey shape**, and
skips every cargo gate, because a survey commits no Rust and running the others
would manufacture a PASS that means nothing — the V7/V8 mistake.

**V10 checks anchors, never judgements.** Every (file, line, expression) must
resolve against the tree; an invented line number fails the packet. That split
is the point: a classification cannot be graded mechanically, but the half that
has actually gone wrong twice — GEOM-SPECIFIEDS shipped three of seven anchor
counts wrong, SHAPEOPS listed a line inside a block comment — is exactly the
half a gate can check. A survey whose sites are all real is cheap to review; one
whose sites are invented is *worse* than no survey, because it reads as
authoritative.

**So the review is not optional.** A survey you skim and paste into a packet has
converted a worker's guess into the orchestrator's decision without anyone
deciding anything. Read every `confidence: low` row, spot-check a sample of the
high-confidence ones against the source yourself, and treat a `SPEC_GAP` from a
survey as the most valuable thing it can return.

This does not contradict "pre-make every judgement so the worker churns rather
than designs". That rule exists because a worker *designing unsupervised inside
a write set* went badly. A worker *proposing under review with no write access*
is a different risk profile, and until now the packet schema could not express
the difference.

Class matters: **mechanical** packets go to the worker model; **design** packets
(new types, new invariants, anything the rest of the graph types against) you
write yourself. BG-EVD-r3 is design class.

## "You do not write kernel code" — where the line actually is

**Off-limits to you: `vendor/truck/**`.** That is the kernel. It changes only
through a packet, a worker, and `verify.py`. If you find yourself editing a
`.rs` file under `vendor/truck/`, stop — the exception is amending a worker's
own commit to remove something the packet wrongly asked for, which is an
orchestrator amendment and must be recorded as one.

**Yours: the harness and the repo's own tests.** `loop/*.py`,
`scripts/kernel-gates.sh`, and `tests/*.rs` in the root `look` crate are
orchestrator work, and writing them is not a violation — a gate you cannot
implement is a gate you do not have. Session 6 wrote
`tests/geometry_fingerprint.rs` because V9 had nothing real to measure, and
that was correct. Say plainly in the commit that you wrote it.

The distinction is not "who types" but **what the gates are allowed to be
graded against.** Kernel code is the thing under test; harness code is the
test. Blurring them means grading the work against something its own author
tuned.

## In-session mode (2026-10-09, owner-authorized)

When `loop/IN_SESSION_EDITS` exists, its scope is edited directly in session,
on its branch, under AGENTS.md § "In-session kernel edits". Packets are not
dispatched into that scope; the dispatcher holds them.

**When to use packets instead:** for well-specified, mechanical, parallelizable
work whose design is already proven. "The worker churns rather than designs."
Design-heavy, cross-crate or exploratory work belongs in session. It needs a
tight edit → real-geometry test → look loop, and workers cannot run real rows.
The experiment discipline below applies to in-session work too: state the
claim, the causal chain, and the outcome table before a change, and check it
on the real fixture after.

## What a session should leave behind

Rewrite `loop/STATE.md`; it is the next session's only cold-start read, and a
stale STATE is the failure that matters most (2026-10-27: a stale NEXT list
dispatched a packet the owner had already moved past). STATE is a SHORT live
file (rewritten 2026-10-28, ~375 lines) with a fixed shape: the claim register
(parsed by the claims tools; add entries only with register_claims.py), then
the ROW SCOREBOARD, standing direction, the current line, NEXT, open owner
decisions, parked work, machinery, traps, and a one-entry-per-session log.
**Replace sections, do not append dated prose.** When an entry stops being
live, move it to `loop/archive/` instead of leaving it in place with a
"superseded" note.

**Rewrite it last, and then check it against reality.** Session 6 wrote STATE at
what looked like the end, kept working for two more hours, and left four numbers
wrong — contracts, packet count, and the ratchet ceiling had all moved *in the
session that wrote them*. Before you finish, re-run `slot_status.py`,
`schedule.py` and whatever census the work uses, and diff the answers against
what the file claims. A number in STATE that no command reproduces is the
default outcome, not an unlucky one.

**Leave nothing mid-probe.** If you deliberately broke something to watch a gate
fail, reset the main worktree and delete the probe branch as part of the probe.
Session 6 left `integration/kernel-bg` sitting on a commit with the kernel's
tolerance wrong by five orders of magnitude, and nothing noticed, because
nothing was watching.

Commit messages carry the reasoning; STATE.md carries the conclusions. Both are
load-bearing, because the next orchestrator may not be you.

## The cargo queue (MANDATORY machinery, session 50)

`loop/cargoq/` is a machine-wide cargo queue: a localhost server owns ALL
cargo invocations, one heavy job at a time (FIFO, per-job timeout kill at
`CARGOQ_TIMEOUT`, default 40 min), so N agents' spike phases never
overlap — the ENOMEM / `Thread failed to start` / `0xc0000409` class is
structurally dead instead of merely avoided. Agents block on the HTTP
call exactly as they would block on cargo; the full output and exit code
come back. The server is started with the watchdog and must be running
before any dispatch.

**Dispatch procedure (every run_packet / new_slot / verify invocation):**

```
$env:PATH = "C:\Users\stefa\look\loop\cargoq;" + $env:PATH
```

The shim dir carries BOTH spellings: `cargo.bat` (cmd/PowerShell) and
extensionless `cargo` (bash — bash does not execute .bat files; without
the second shim every bash-shelled worker silently bypasses the queue).

**Bypass discipline — the rules:**

1. A packet's house rules state it verbatim: "All cargo invocations go
   through the queue (the `cargo` on PATH IS the queue shim). Do not
   invoke cargo by absolute path; do not unset the shim." Workers follow
   packet text; the machinery must therefore be in the environment the
   packet assumes — a bypassing worker is an ORCHESTRATOR fault (env not
   set) or a PACKET fault (rule not stated), never a worker fault.
2. Direct execution is never silent: when the server is unreachable the
   client falls back to running cargo directly AND appends to
   `loop/cargoq/fallback.log`. Reading that log is part of adjudication —
   fallback lines mean the server died mid-wave and the machine is back
   in the spike-overlap regime until restarted.
3. `curl 127.0.0.1:8231/ping` (queued/running counts) and `/stats` are
   the observability surface; the server log (`server.log`) is the
   authoritative job history.
4. The per-job timeout returns exit 3 with a `[cargoq] killed` note in
   stderr — a hung test wedges one job, never the machine.
5. Trust but verify: the serialization behavior was validated by watching
   two concurrent jobs (A's DONE precedes B's START in the log) — the
    "watch it fail before you trust it" rule applied to infrastructure;
    it caught two real server bugs (a condvar never notified, and a pump
    that did not enforce one-at-a-time). Re-run that two-job test after
    ANY server change.

## Session-50 machinery (all of it, explicated)

Six harness pieces landed this session; all are mandatory and none may be
silently dropped:

1. **cargoq** (`loop/cargoq/`) — the RAM queue; see its section above.
2. **janitor.py** (`python loop/janitor.py status | ensure --need N`) —
   the disk allocation service. Priority-ordered reclaim: repo-root
   `target/` -> idle slot targets -> TEMP leaks -> worktree prune.
   **Live-slot detection is process-scan authoritative**
   (`worker-cmd.bat` command lines) — the janitor wiped two live targets
   under running workers before that fix, the 2026-08-19 incident class.
   `new_slot` calls `ensure --need` BEFORE its floor refusal: the janitor
   is the first response, a manual reclaim is the fallback, and the floor
   refusal is the last resort. Never widen a skip list to get past it.
3. **dispatch_ready.py** (`python loop/dispatch_ready.py [--dry-run]
   [--max-workers=N]`) — the mechanical rolling dispatcher: READY rows
   with deps LANDED and write sets disjoint from RUNNING rows go to free
   slots, with `gen_packet --check` + `packet_lint` pre-flight and the
   cargoq PATH + JOBS cap inherited. **Ground truth is slot_status, not
   row bookkeeping** (it caught: case-sensitive status compares, in-flight
   rows never flipped, dead dispatches = FINISHED without a matching
   RESULT.json, stale RESULTs compared by packet id). What stays MANUAL:
   adjudicating RESULTs, merging, amending — the dispatcher fills the
   machine, it does not think.
4. **`LOOK_SHARED_TARGET`** (run_packet.py) — when set, workers share ONE
   `CARGO_TARGET_DIR` (race-free because cargoq serializes invocations);
   per-slot targets stay the default otherwise. Booking section 6's policy
   is now wired, not aspirational. **new_slot's warm build also queues**
   (a warm build is exactly the spike class that crashed the machine when
   it overlapped running workers). **new_slot's warm build also queues**
   (a warm build is exactly the spike class that crashed the machine when
   it overlapped running workers).
5. **validate_survey.py** (`python loop/scripts/validate_survey.py
   SURVEY.json`) — the V10 class run MANUALLY under the one-verify
   amendment: survey rows feed later packets before the program-end
   verify exists to catch invented line numbers, so every survey is
   validated at filing time (checks file/line/expression resolve against
   the tree).
6. **The one-verify amendment** (build spec section 5, owner directive):
   ONE full verification for the entire build spec, at the END. No
   per-wave verification batteries; between merges, `cargo check -p` plus
   session-37 scoped lib tests where write sets interact semantically.
   The shim packet's own normal-loop verify was the wave-base landing and
   remains the only mid-program verify. Registry rows stay RUNNING
   (LANDED in the note) until the final battery flips them DONE.
   Survey packets are the exception: validated at filing (item 5), not at
   program end, because their consumers read them immediately.

**Recurring worker behavior, codified:** the skipped-commit-step class
(three occurrences) — work complete, RESULT written, commit skipped.
Protocol: scoped-verify the worktree yourself, then commit AS DELIVERED
with the orchestrator-amendment subject line recording the occurrence
count. Never redispatch for it; never write the RESULT yourself.

## Before a session that will run many verifies: check disk

`Get-PSDrive C`. Every V5/V9 baseline builds an *entire extra workspace* in a
throwaway worktree, once per distinct (base commit, test set), and its cleanup
is best-effort. A slot's `target/` also grows without bound when a probe edits
`truck-base`, because that invalidates every downstream crate. Session 6 went
from 40 GB free to 0.1 GB in one session this way.

`new_slot.py` and `compute_baseline` both refuse below an 8 GB floor now, so
you will get a clear error rather than a wedged machine — but the recovery is
yours: delete `loop/slots/*/target` (a slot re-warms in 1-3 min), delete any
`%TEMP%/look-verify-baseline-*`, then `git worktree prune`. None of that loses
work.

## Amendment dispatches and the worker inner loop (session 20)

Four speed levers, all measured against the FID-008 chain (three amendment
round trips, each paying a fresh-context re-entry for code the prior worker
had already read, built and instrumented):

- **`run_packet.py --resume` / `--session-id`** continues the prior worker's
  opencode session (`opencode run -s`) for an AMENDMENT dispatch instead of
  starting cold. The session id is recovered from the slot's `events.jsonl`
  (every event line carries `sessionID`). New packets stay fresh-context by
  design; only amendments resume. If the session is gone, dispatch fresh.
- **`gen_context.py`** writes `CONTEXT.md` beside `PACKET.md` at dispatch:
  a deterministic bundle of the allow-listed files' signatures, doc
  first-lines, caller sites and test names, plus an amendment diffstat when
  `--context-diff <range>` is given. It is regenerated from the tree every
  dispatch (cannot go stale), is never committed, and `verify.py` ignores it
  by name like `PACKET.md`. The worker is told to use it to skip the initial
  search but read anything it edits.
- **Worker checks are fast; the verifier is authoritative.** Packets scope
  their done-when to the affected crate (`cargo check -p`, `cargo test -p
  <crate> --lib <module>`) instead of workspace-wide runs; V2/V5/V8/V9
  re-establish build, tests, downstream and geometry authoritatively. A
  worker running `cargo check --workspace --all-targets` on every iteration
  is impersonating the verifier at its own expense. Exception: packets whose
  write set changes a signature other crates consume keep the workspace
  check -- a ripple is cheaper to catch at worker time than a verify round
  trip.
- **`CARGO_INCREMENTAL=1`** for workers (reverses the old `= 0`). A packet
  performs 5-15 edit-rebuild cycles; incremental is the difference between a
  one-second and a minute-scale inner loop. The verifier's builds are its
  own, and slot targets are reclaimed on re-fork.

`selftest_dispatch.py` covers the spawn path including the new flags'
plumbing; run it after touching any of this.
# Part III - Reference

## Recurring failure modes, each one hit more than once

**A green line can be dropping rows, not just stating something false.**
`packet_contexts` resolved a table's file heading with a bare-basename
`endswith`, so `curve.rs` also matched `polyline_curve.rs`; two candidates made
the heading ambiguous and **every row beneath it was silently skipped**, while
the tool printed "all checked claims hold". Two packets read low by one and two
contexts. Worse than a wrong count: rows that are skipped are never checked
against the tree at all, which is the only thing that function is for. When a
check's two halves are computed from different sources, assume they will
eventually disagree — and when a count surprises you, confirm the checker saw
every row before believing the number.

**GATE-4 counts `unscaled_legacy(` anywhere in the file, comments included.**
A `FIXME` that explains *why* a site cannot be migrated will mention the
constructor by name, inflate the ratchet by one, and make a deferral read as a
migration. Write the name without its parentheses in prose.

**`cd` persists across a compound command, and `-F` paths resolve against it.**
A `cd` into a slot worktree followed by `git commit -F scratch/msg.txt` looked
for the message inside the worktree and died. Use `git -C <path>` and absolute
paths for `-F`; the rule below about `cd` is not only about the wrong branch.

**Never background a verify through a shell wrapper.** `nohup python
loop/verify.py ... &` inside a backgrounded compound either never runs or is
orphaned, the wrapper reports exit 0, and the stale `VERDICT.json` from the
*previous* packet is still sitting in the slot ready to be misread as this
one's. Check `VERDICT.json`'s `base` and `commit` fields match the run you
think you are reading.

**A dead worker can leave its shim alive.** Two workers died mid-run with
`cmd.exe` still present under their recorded pid, so a pid check said "running".
What distinguishes them is `events.jsonl` mtime plus whether any `cargo`/`rustc`
process exists at all. `slot_status.py --kill-stalled` is still mis-calibrated
in the other direction (see STATE) — confirm both ways before reaping.

**An interrupted verify leaks its baseline worktree, and that is what actually
fills the disk.** `compute_baseline`'s cleanup does not run when the process is
killed. Two leaked baselines plus one live one took the machine from 9.4 GB to
3.1 GB and forced this session to abandon a run. Before starting a verify,
check `%TEMP%/look-verify-baseline-*` is empty — `verify.py` now warns, but the
deletion is yours.

**`loop/slots/*/target` is only half the disk the loop owns.** Workers create a
*second* `target/` **inside** the worktree (`loop/slots/N/wt/target`) despite
`CARGO_TARGET_DIR` pointing elsewhere, and it is the larger of the two — 1.9 GB
in one slot against 0.9 GB outside. The recovery recipe everywhere in these
docs names only the outer one and reclaims less than half of what is there.

## The assembly map: the global view is mechanical too (2026-10-10, owner-directed)

**Why this exists.** The loop runs local work mechanically: packets have
contracts, lint, verify gates and a ledger, and that part succeeds. The
global view has had none of that. It lived in prose (build specs, STATE
handoffs) and in each session's memory. The BC program shows the cost.
BC-020/030/050/060/070/076 all landed ACCEPTED. The tracer
(`dispatch_spline_spline_ssi`), trim (`trim_spline_face`) and classify
(`classify_spline_pair`) have no production caller. The door has no operand
B-reps and still emits `boolean.a` as every Boolean's mesh. Meanwhile STATE
said "every stage LANDED and TESTED; one call-site from mono's verdict". The
spec's integration steps (I1–I3), the only steps that connected stages, were
struck, and nothing noticed. Rust's `dead_code` never flags a `pub fn` in a
library crate, so islands produce no warning. Full review:
STATE.md, entry "[review 2026-10-10 - a message from Claude]".

The rule: **a pipeline's wiring is a checked artifact, not a narrative.
Link status is computed by a script, never written by hand, and no prose
(STATE, packet, RESULT, ledger note) may claim a level the checker has not
printed.**

### 1. One assembly map per pipeline

`loop/assembly/<pipeline>.yaml` is the machine-readable form of the build
spec's Assembly section. The spec's prose refers to link IDs. Each map
declares:

- `entry`: the production entry point the real row runs (for mono, the
  truck123d door's tree build -> mesh emission);
- `fixture`: a plain `cargo test` that loads real operands and runs from
  `entry` (AGENTS.md "real geometry first"; rule 7 below);
- `links`: each with `id`, `caller` and `callee` (fully qualified symbols),
  `seam` (the type crossing it), and `post` (what the link must observably do
  on real data, e.g. "each touched face splits into >= 2 fragments");
- `outcome`: the pipeline's end-to-end predicate.

```yaml
pipeline: mono-construct
entry: truck123d door: build tree -> emit mesh
fixture: truck123d/tests/assembly_mono.rs
links:
  - id: L4-trim
    caller: truck_shapeops::boolean::split::split_fragments
    callee: truck_shapeops::boolean::split::trim_spline_face
    seam: SplineTrace -> SplineTrimmedFace -> FragmentMesh
    post: "touched faces each split into >= 2 fragments"
outcome: "emitted mesh != every operand mesh && Solid::try_new ok && the row's own guards pass"
```

### 2. Verification levels, set only by the checker

`python loop/assembly/check.py <pipeline>` derives each link's level:

| Level | Meaning | Check |
|---|---|---|
| 0 declared | in the map | parses |
| 1 exists | caller and callee symbols exist | source scan / rust-analyzer |
| 2 called | the caller's body calls the callee | static: LSP outgoing calls or source scan |
| 3 executes | the callee runs when the fixture runs from `entry` | dynamic: `cargo llvm-cov` (quick profile) function coverage |
| 4 does its job | `post` holds on real data | seam probe records (s3) evaluated against `post` |
| 5 outcome | `outcome` holds | the fixture's final assertion |

The pipeline's level is its weakest link. A "constructed", "wired" or
"landed on the path" claim needs the level printed next to it.

### 3. Seam probes, not more diagnostics

A `seam!("L4-trim", fragments = n, face = id)` macro behind a cargo feature
(`assembly-probe`, compiled out by default) appends one JSON record per
crossing to the run file. The checker evaluates `post` against those
records. Probes measure what crosses between stages. The existing
diagnostics measure activity inside a stage, which is how a funnel can burn
budget while nothing downstream exists. New per-packet `*_diag` lines need
a reason the seam probes cannot give. Put the macro in a new small crate or
in truck123d; `truck_base::evidence` stays frozen.

### 4. Skeleton first

A new pipeline's first milestone is **every link at level 3 or higher**,
using the crudest parts that work: stubs, float implementations (e.g.
truck's legacy `and`/`or` behind the Boolean link), a mesh emitted from
whatever the result is. Only then do certified or optimized stages get
built, and each one **replaces** a link that already executes. Never build
a stage that is not already on a running path. A stage that must be built
before its caller exists is a declared island (s5), and the map names the
link that will connect it.

### 5. Gates (the checker's output is binding)

- **packet_lint**: every outcome-targeted packet declares `links: [...]`
  and `target_level`. Its `write_allow` includes the link's caller file,
  or the packet declares `island: true` plus the connecting link ID. A
  packet titled "wiring" must flip a link to level >= 3.
- **verify.py**: fails on a new `pub fn` that is unreachable from any
  declared `entry` and not named in any map, unless the packet declares it
  an island.
- **land_packet**: runs the checker before and after. It refuses ACCEPTED
  if any link's level drops, or if the target link misses its target
  level. The ledger row records `levels_before`, `levels_after`,
  `predicted_delta`, `observed_delta` and `broken_link`.
- **dispatch_ready**: refuses packets with no link. It holds new island
  packets while the pipeline is below level 3, or while more than N
  islands are open.
- **Integration steps cannot be struck.** They can only be replaced by a
  link packet with a target level. (The 2026-10-09 striking of I1/I2 is the
  precedent this forbids.)

### 6. Session start and STATE

- First command of every session: `python loop/assembly/check.py --all`.
  Its table (links x levels, pipeline level, open islands) is the top of
  STATE.md, generated, never hand-edited. Prose sits below it and may not
  contradict it.
- Verify the top claim of STATE against the code before acting on it
  ("The one rule that catches most of it", below, applies to STATE first).
- At each milestone, run a fresh-context, read-only audit (no STATE in
  context) that traces `entry` to the output and diffs what it finds
  against the map.

### 7. Glossary (binding in packets, STATE and ledger notes)

- **landed**: merged into integration. Says nothing about execution.
- **wired**: level >= 3 on the pipeline's fixture.
- **working**: level >= 4.
- **constructed** (a row): level 5, with the outcome self-checks below.

### 8. Outcome self-checks (no external oracle required)

A row's outcome predicate uses checks on the result itself:

- the emitted mesh differs from every operand's mesh;
- `Solid::try_new` accepts the result;
- face counts move as the row script expects (`_fuse_proud`'s tripwire);
- the result's bounding box sits inside the operands' (a cut inside its
  base's box; a fuse inside the union of the boxes);
- the row script's own guards pass (`is_valid_shape`, `_fuse_proud`).

An unknown is a failure, never a pass: a missing hash or a missing probe
record makes the verdict `unverified`. **No reference kernel and no volume
value is ever a gate** (owner directive 2026-10-10). Volume is reported on
request only. Look at the render with `look` at each milestone.

### 9. Typed pipelines: make "a path exists" a compile-time fact

The map and checker say whether a path is wired. The type system can make
an unwired path impossible to hide. This applies to **every new
pipeline** (any program with an entry and an output: Booleans, STEP to
render, fillets, chains). Programs already under way adopt it only by an
explicit owner decision.

1. **One type per seam, one producer per type.** Each map link's output is
   a distinct type with private fields and a constructor visible only to
   the stage that produces it (e.g. `OperandSolid`, `Contacts`,
   `Fragments`, `Classified`, `ResultSolid`, `RenderMesh`). A value of the
   final type is proof that every earlier stage ran, in order.
2. **The output arm accepts only the final type.** Whatever emits the
   result (for the door: every Boolean arm of `append_node_mesh`,
   `append_node_mesh_cached`, `collect_node_payloads`) takes the final
   seam type and nothing else. Emitting an input's mesh in place of the
   result then does not compile. That is the exact bug that hid
   "construction does not exist" for the whole BC program. Add a test that
   pins those signatures, so a second, untyped emit path cannot appear
   unnoticed.
3. **One composed entry function.** The pipeline is a single function that
   chains the stages (`construct(node) -> Result<RenderMesh, Refusal>`).
   If it compiles, the path exists. A test asserts that its stage list
   matches the map's link list, so neither changes without the other.
4. **Honest stubs, never panics.** An unbuilt stage returns
   `Refusal::NotBuilt { link: "<map link id>" }`. No `todo!()`,
   `unimplemented!()` or panic on a pipeline path. On day one every stage
   is a stub, the pipeline compiles, and the real fixture runs end to end
   and names its first missing link. That is the walking skeleton (s4),
   at no cost.
5. **The progress readout is the first `NotBuilt`.** Each run of the real
   fixture reports the first `NotBuilt` link it hits (or the first typed
   refusal, once all stages are built). A packet on the pipeline must move
   that point past its link. If it does not, the packet changed nothing on
   the path, whatever its tests say. Record before/after in the ledger
   row.
6. **Stage functions are `pub(crate)`, with dead code denied** in the
   module that owns the pipeline. Rust's `dead_code` lint never fires on a
   `pub` item in a library crate. That is why `curve_flux_component_facts`
   (session 71) and the BC islands produced no warning. Test stages
   through the composed function or with in-crate unit tests, not by
   making them `pub`.
7. **No catch-all arms when matching refusal enums.** Match every variant
   explicitly. The 2026-10-10 volume leak was `Err(BudgetExhausted) => ...,
   Err(stage) => swept_refusal_to_refusal(stage)` (bd_bridge.rs:10892): the
   catch-all hid `FunnelRefused(BudgetExceeded)`. Enforce it with
   `clippy::wildcard_enum_match_arm` where it covers the pattern. First
   verify that it catches a binding catch-all nested inside a `Result`
   match. If it does not, use a small source check in `verify.py`.

**Cost.** Steps 1–5 are a one-time 200–400 LOC per pipeline, written with
the contract shim. Steps 6–7 are declarations plus one lint. The only
recurring cost is running the real fixture per packet, minutes on the
quick profile.

**Limits.**
- Types prove the path is composed, not that its stages work; levels 3–5
  still come from coverage, seam probes and the outcome checks.
- Enforcement is strongest inside one crate. A seam that crosses crates
  needs wrapper types in the composing crate.
- Enforcing the pattern inside a vendor crate's internals is a vendor
  edit and needs the in-session scope.
- Checking map signatures against the code via rustdoc JSON needs a
  nightly toolchain, which may not fit the gnullvm build. Treat it as
  optional; the stage-list consistency test in step 3 covers most of its
  value.

### Build status of this machinery (update as pieces land)

Not built yet: the maps, `check.py`, the probe macro, the coverage hook,
and all five gates. Build order:

1. `mono.yaml` + `check.py` levels 0–2. Static only, runs today, no kernel
   change.
2. The mono fixture + coverage hook + `seam!` (levels 3–4), alongside S3.
3. Gates, once the checker's output has been trusted for a few runs.

Until a gate exists, the orchestrator applies it by hand at adjudication
and says so in the ledger note.

## Wave mode — parallel implementation, one authoritative verification

Wave mode is an owner-directed execution strategy for closing out a small
tail of packets whose contracts are already frozen. It replaces
N serial (worker run + full verify + merge) cycles with one parallel
implementation wave plus one integration/verification wave. It changes
throughput, not epistemology: every rule in this file still holds, and the
wave's final verify is the same full verifier — run once at the composed
HEAD instead of once per packet.

**When wave mode is legitimate.** Only when (a) the tail is small enough
that integration is cheaper than the serial verifies it replaces, (b) the
shared contracts between the packets are frozen and landed (types, refusal
vocabularies, interfaces), and (c) the owner has directed it. A wave is
NOT a way to avoid designing contracts — it requires them up front.

**The cost being eliminated, and the two costs that replace it.** The
serial pattern pays one full verification per packet; each verify builds
entire extra baseline worktrees and takes tens of minutes to hours. The
wave pattern pays instead (1) a build-concurrency problem — N workers each
compiling the dependency universe — and (2) an integration-seam bill.
Wave mode is worth it only when (1) and (2) are cheaper than the serial
verifies; that is a disk-and-math question answered per wave, not a
doctrine.

**Implementation dependency vs contract dependency.** A packet DAG edge
is not automatically a serialization reason. If packet B needs only A's
already-frozen interface and output semantics, B implements against those
contracts plus synthetic fixtures, and A and B run concurrently.
Production substitution happens at integration. Only a genuinely missing
shared Rust type forces sequencing. **This applies to the `needs` field
you write, not just to wave design (session 51, paid in worker-hours):**
mechanically encoding a booking posture ("Wave 5: serial,
integrator-owned") as `needs` edges serialized three packets whose only
mutual file was the designed mod.rs one-liner; the owner flattened them.
Before writing a `needs` edge, name the landed contract the consumer
actually calls — a needs edge to an UNLANDED packet with no named
contract is a posture, not a dependency.

**The contract shim is a packet, not an orchestrator commit.** If shared
types do not exist yet, they land as a tiny pre-wave packet through the
NORMAL loop (types + refusing constructors + contract-pinning tests, no
solver bodies — the contract-freeze pattern), verified like any packet.
The wave base is taken AFTER the shim lands. The shim also carries the
shared synthetic fixture kit: mathematically valid states with known
ground truth, covering each packet's success and refusal paths, so
downstream workers build against fixtures instead of upstream production
code. Never let two workers independently design the same public type;
freeze it in the shim first.

**LOCAL_GREEN is not DONE.** A wave worker's success state means: it
implements its booked packet contract and passes LOCAL checks — fmt,
`clippy -p <crate>` on its diff, diff-scoped kernel gates, targeted crate
and packet-specific tests — against the wave base and shim contracts. No
wave worker runs the full downstream/global verifier; that is the point.
RESULT.json remains a claim; the authoritative verifier runs once at the
integrated HEAD. Registry rows keep a known status during the wave (the
scheduler does not know custom statuses — record the wave state in the row
note and a wave manifest); packets flip to DONE only when the final verify
passes. The wave manifest records: base SHA, packet IDs, packet commit
SHAs, integration amendments, verifier version, final integrated SHA.

**Branches stay independent.** Never merge worker A into the integration
branch merely so worker B can continue; B uses the frozen contracts and
fixtures. All wave branches fork from the exact same base SHA. If a
worker discovers a real contract ambiguity, SPEC_GAP is correct — do not
let N workers invent N interpretations; freeze the answer in the shim and
amend.

**Write-set pre-matrix.** Before dispatch, build a per-pair collision
matrix across the wave (same file / same shared type / same function /
disjoint). Same-crate separate-module additions are fine — expected
textual conflicts (e.g. one `pub mod` line per branch in the crate's
lib.rs) are resolved at integration. Same shared type means the type goes
in the shim. Disjoint means disjoint.

**Build strategy: never build N copies of the world.** The binding
constraint is disk, and the pagefile incident in the traps is the
precedent. Before dispatch: check free disk and check whether `sccache`
(or any shared compilation cache) is available; if it is, set
`RUSTC_WRAPPER` for every worker (worker spawn inherits the orchestrator's
environment) and share the cache while keeping per-worker writable
`CARGO_TARGET_DIR`s; if it is not, either install it first or run fewer
workers. Prewarm the wave base once. Estimate N x target-tree size against
free disk and set concurrency from that answer — a 2-implementation +
1-low-build split beats N rustc storms and a dead disk. No wave worker
ever runs the expensive global gates (baselines, corpus suites); those run
once, in the final verification.

**Integration in dependency order, fast gate between merges.** Create the
integration branch from the wave base; merge locally-green branches in
mathematical dependency order (not dispatch order) so compile failures are
intelligible; after each merge run only a fast integration check
(`cargo check -p <affected-crate>` + targeted cross-packet tests). The
first objective is: do the independently implemented contracts compose?

**Integration failures are amendments, not new packets.** Expect seam
mismatches (a missing accessor, a differently-named field, a refusal
variant mismatch, an ownership assumption). Attribute each to its semantic
owner and return a small amendment to that worker's session (`--resume`
where the session survives) with the exact failure, the exact contract,
and the exact required correction. Never let a worker redo proven
mathematics.

**The final verification is the loop's ordinary verifier, once.** When all
wave members compose, run the full authoritative verification campaign
against the integrated HEAD — downstream compile, broad tests,
regressions, geometry fingerprints, corpus tests, certification floors,
whatever gates apply. Do not delete or weaken any correctness property;
the only change is frequency. If it fails: attribute from test ownership,
refusal type, and changed files; amend the owning worker only; at worst
isolate 2+2 on the integration branch. Never return to N serial full
verifies without evidence every packet needs individual isolation.

**Measurement packets inside a wave** build their harness against the
shim/fixture outcomes during the wave and substitute the production
pipeline at integration time — the measurement then runs once against the
composed chain, and its published numbers (certify rates, refusal
distributions) are outputs, never thresholds to tune against.

**First instantiation (for the record).** The BG-CK tail — SYSTEM,
KRAWCZYK3, TRACE, RESIDUAL — is the first wave; its packet graph,
contract inventory, and fixture list live in
`docs/CERTIFIED_PHASE2_BOOKING.md` (historical) and the shim packet. Later
tails reuse this section as-is.

**The build-spec spine workflow (session 49, first full instantiation —
the efficient-and-rigorous shape for any given build spec).** One session
defines the spine; the wave parallelizes hard against it; one sweep
integrates, audits, and verifies. The cost structure is the point:
workers spend their time WRITING code, not re-building and re-testing
the world — that happens once, at the end.

1. **Spine session.** The owner/orchestrator writes ONE build spec (a
   committed docs/ file that predates every dispatch — it is in the
   workers' base): the interleave decision, the write-set pre-matrix,
   collapse decisions (same new file = collapse; invoke the booking's
   escape hatch and record it), the concurrency answer from MEASURED
   machine facts, the integration order, and an empty wave manifest.
   **Contracts precede concurrency — everywhere.** Enumerate every
   cross-worker seam at spine time, including the ones that only appear
   at integration (the adapter a repair will add, the entry point a
   consumer will call) and freeze their signatures in the packets
   themselves; a worker is only serialized when a genuinely missing
   shared contract forces it. Shared contracts land as ONE shim packet
   through the NORMAL loop
   (frozen types + refusing constructors + synthetic fixture kit with
   stated, machine-checked ground truths; no solver bodies); full verify
   once; **its landing merge SHA is the wave base.** In the same session,
   author the wave packets while the shim worker runs: write sets
   disjoint-or-collapsed, every shared type already in the shim, every
   integration seam NAMED in the packet prose (e.g. W2's solver-private
   `BranchCertifier` that the orchestrator adapters to W1's evaluator at
   integration), anchors measured against the post-shim tree.

2. **Parallel implementation wave — workers do not build or test the
   world.** Dispatch all members against the same base (owner directs
   the parallelism; the contracts being frozen is what makes it
   legitimate). A wave worker runs SCOPED local checks only:
   `cargo check -p <crate>` and its own packet's tests against the
   slot's warm target — never a workspace build, never baselines,
   corpus suites, or global gates, never verify.py. Measured (session
   49): a worker's inner loop is seconds-scale incremental checking;
   the two OOM crashes on the 15.7 GB machine came from COLD warm
   builds at default rustc parallelism, not from N workers checking
   one crate. Cap `CARGO_BUILD_JOBS` at 2–4 anyway, set
   `RUSTC_WRAPPER=sccache`, and prewarm each slot's target once — after
   that, N workers cost almost nothing per worker. LOCAL_GREEN is a
   claim; RESULT.json is not a verdict; registry rows stay RUNNING with
   the wave state in the note.

3. **Integration sweep (one session, at the end).** Reclaim idle slot
   targets first (the verify needs disk headroom). Merge in dependency
   order, `cargo check -p <affected-crate>` between merges. Every seam
   mismatch returns to its owning session via `--resume` as a small
   amendment with the exact failure, contract, and correction — never a
   redispatch, never a worker redoing proven mathematics. Expected and
   cheap: the one-line `pub mod` conflicts per branch. Then the ordinary
   full verifier ONCE at the composed HEAD — this is the audit where
   composition errors surface; attribute from test ownership, refusal
   type, and changed files; isolate 2+2 only with evidence. Rows flip to
   DONE only after it passes; fill the wave manifest; rewrite STATE.

   **Anchor-drift trap (paid once):** anchors authored before the shim
   landed drift by exactly the shim's own changes — re-run
   `gen_packet --check` on every packet after the shim merges and before
   its dispatch (the A6 class: root-Cargo.toml refs 1→2 from the
   shim's dev-dep edge).

   **Amendments parallelize under the same rule (session 49, paid as a
   serialization):** when two integration amendments touch disjoint
   write sets but one must call the other's new function, freeze the
   entry-point signature IN BOTH AMENDMENT TEXTS and dispatch them
   concurrently — the wave's frozen-contract move applies one level
   down. Do not give the producing amendment "exact spelling yours"
   while sequencing the consuming amendment behind it; that converts a
   parallel pair into a serial pair for no rigor gain.

    **Rolling dispatch (session 50, owner direction — the default
    dispatch posture, not a per-wave decision):** the orchestrator
    authors the NEXT wave's packets while the current wave's workers
    run, and every slot that frees is refilled immediately — no batching
    into wave-sized dispatch rounds. The wave is a bookkeeping and
    integration boundary only (its manifest, its composed checks), never
    a synchronization barrier for worker starts. Concretely: poll
    `slot_status.py`; on FINISHED, adjudicate + merge + re-fork + dispatch
    the next READY packet in dependency order in the same pass; keep the
    worker count at the RAM cap (see below). The authoring pipeline feeds
    this: if no READY packet exists when a slot frees, the authoring was
    the bottleneck — author ahead, never idle a slot behind the author.

    **The RAM cap is arithmetic, not folklore — re-derive it when the
    baseline changes (session 51, paid for by reciting a stale one).**
    cargoq already serializes cargo, so the cap was never about cargo
    overlap; it is this inequality:

        N × (worker host + helpers) + OS baseline + ONE queued spike
            ≤ physical RAM (15.7 GB here)

    The numbers move when the baseline moves. The session-49/50
    measurement ("2 safe with browser open, 3 with browser closed") was
    taken when every worker spawned its own rust-analyzer (~1 GB each,
    over a cold slot worktree) and chrome was in the baseline. Session 51
    removed the per-worker LSP at source (lsp:false in the dispatch env)
    and added the janitor's RAM guard, so the same arithmetic now supports
    4 workers; 6 re-enters the 0xc0000409 zone on a COLD warm-build cycle
    (the workspace spike alone is 4–8 GB; typical per-crate spikes are
    2–3 GB). The rule: when anything material changes in the baseline
    (LSP on/off, chrome, a new resident consumer), re-run the arithmetic
    before raising or lowering `--max-workers`, and let one spike cycle
    under watch validate the new cap before trusting it. A rustc
    0xc0000409 anywhere is the sign the inequality is violated — shrink,
    do not retry blindly.

## Native hot-path attribution (the RIP sampler, 2026-09-23) and the cost-model law

Wall-time claims inside the kernel need TWO instruments used TOGETHER: dynamic
attribution (where samples concentrate) and a static code-route read (why).
Neither alone has ever been sufficient — six packet waves optimized op counts
while the cost lived in per-op enclosure size, invisible to every event
counter. Toolchain facts (x86_64-pc-windows-gnullvm): DWARF is embedded in
the binary, there is NO PDB, and py-spy/dbghelp resolve only the export
table — every kernel frame reads as `PyInit_truck123d`. The unmerged
LP-DIAG-2-STACK-SAMPLER uses dbghelp and is structurally blind here.

The working recipe (proven on the monocoque candidate-0 attribution):
1. Reproduce the hot path detached (WMI spawn) with `LOOK_TRACE=1` so the
   stage timers stream to a pollable file.
2. `python loop/scripts/native_rip_sampler.py <pid> <samples> [module] [out]`
   — SuspendThread/GetThreadContext per thread, records RIP offsets inside
   the kernel module. The funnel is multi-threaded (~47 threads): sample all
   of them; py-spy's single-thread view is wrong.
3. Symbolize: llvm-mingw `addr2line -f -C -e <pyd> <offsets>`, VA =
   0x180000000 + offset (the preferred PE base). The census/release builds
   are STRIPPED — for symbolization rebuild release with `strip = false` +
   `debug = "line-tables-only"` (TEMPORARY, revert after; recorded perf
   numbers come from the normal stripped release).
4. Pair the histogram with the stage/counter stream and a code-route read of
   the named frames. The pairing is the finding.

The cost-model law (packet-authoring requirement, born from the six-fumbles
post-mortem in STATE Session 59): a performance-motivated packet states its
cost model as `per-op cost × op count = predicted wall` AND names the counter
that would falsify it, before the machinery ships. Per-op cost (products
evaluated, enclosure widths) is a first-class counter, not just event
counts. A 60-second instrumented probe on the pathological fixture is part
of landing any hot-path wave. A packet whose cost model cannot be falsified
by its own counters does not dispatch.

