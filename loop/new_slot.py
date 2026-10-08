"""Create or reset a sticky slot: one git worktree + one CARGO_TARGET_DIR,
reused across many packets (§1 "sticky slots"). The point of stickiness is
that the ~240-crate dependency build is paid once per slot, not once per
packet, so this script's job is to get a slot from "doesn't exist" or "left
dirty by a previous packet" to "clean checkout of --branch, warm target dir"
in one idempotent call.

Usage: python loop/new_slot.py --slot 0 --branch packet/BG-S0-002
"""
import argparse
import shutil
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import slot_guard  # noqa: E402

REPO_ROOT = Path(__file__).resolve().parent.parent


def release_orphaned_branch(branch, want_wt):
    """Detach `branch` from any OTHER worktree holding it.

    Session-51 class: a failed new_slot (warm-build crash) leaves the
    packet branch checked out in its attempted slot; the next dispatch of
    the same packet to a DIFFERENT slot then dies on 'already used by
    worktree' and the machine idles. If the holding worktree is clean and
    at the branch tip with no work (the half-forked case), detach it; if
    it holds anything, abort loudly - the orchestrator decides.
    """
    out = git(REPO_ROOT, "worktree", "list", "--porcelain").stdout
    blocks = out.split("\n\n")
    for block in blocks:
        lines = block.strip().splitlines()
        wt_path = branch_ref = None
        for line in lines:
            if line.startswith("worktree "):
                wt_path = line[len("worktree "):]
            if line.startswith("branch "):
                branch_ref = line[len("branch "):]
        if not wt_path or branch_ref is None:
            continue
        if not branch_ref.endswith(f"refs/heads/{branch}"):
            continue
        if Path(wt_path).resolve() == Path(want_wt).resolve():
            continue
        held = git(wt_path, "status", "--porcelain").stdout.strip()
        tip = git(wt_path, "rev-parse", "HEAD").stdout.strip()
        branch_tip = git(REPO_ROOT, "rev-parse", branch).stdout.strip()
        if held or tip != branch_tip:
            sys.exit(f"branch {branch} is held by worktree {wt_path} "
                     f"which has work (dirty={bool(held)}, "
                     f"at_tip={tip == branch_tip}); release it manually")
        # Session-54 guard: a live worker between commits is ALSO clean and
        # at-tip. If that slot's events are fresh, the worker is mid-run and
        # the branch must not be released — the 22:11 incident orphaned
        # CFP-001's and PB-014's committed work exactly this way.
        ev = Path(wt_path) / "events.jsonl"
        try:
            ev_age = time.time() - ev.stat().st_mtime
        except OSError:
            ev_age = None
        if ev_age is not None and ev_age < 600:
            sys.exit(f"branch {branch} is held by worktree {wt_path} whose "
                     f"events are fresh ({int(ev_age)}s old) - a worker may "
                     f"be mid-run between commits; release it manually")
        print(f"releasing orphaned branch {branch} from {wt_path} "
              f"(clean, no work)")
        git(wt_path, "checkout", "--detach", branch_tip)


def git(cwd, *args):
    return subprocess.run(['git', '-C', str(cwd), *args], capture_output=True, text=True, encoding='utf-8', errors='replace')


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--slot', type=int, required=True)
    ap.add_argument('--branch', required=True)
    ap.add_argument('--min-free-gb', type=float, default=8)
    ap.add_argument('--no-warm', action='store_true',
                    help='skip the cargo warm build. Use for a class: survey slot -- '
                         'the worker never runs cargo and verify.py skips every cargo gate, '
                         'so warming costs ~5.6 min and ~1 GB for nothing.')
    args = ap.parse_args()

    slot_root = REPO_ROOT / 'loop' / 'slots' / str(args.slot)
    wt = slot_root / 'wt'
    target_dir = slot_root / 'target'

    # §7 rule 5: refuse, don't flag. A slot warm build is the single largest
    # single write burst in the loop (target/quick-scale, ~2.5 GB), so check
    # the floor before touching disk at all rather than failing partway
    # through. Session 50: the janitor is the FIRST response, not a manual
    # step - reclaim known-safe caches (never a live slot's target; the
    # process-scan detection is authoritative), then re-check, then refuse.
    # Session 71: a --no-warm (class: survey) slot writes no target/ at all -
    # its cost is the worktree checkout (~1-2 GB) - so the floor scales down
    # to 3 GB instead of the warm-build floor. The 8 GB floor exists FOR the
    # warm burst; gating a read-only survey on it blocks surveys on disk the
    # slot will never use (paid 2026-10-08: three audit surveys held behind
    # the floor while the machine sat above 7.5 GB).
    effective_floor = args.min_free_gb
    if args.no_warm and effective_floor > 3.0:
        effective_floor = 3.0
    free_gb = shutil.disk_usage('C:\\').free / 2**30
    if free_gb < effective_floor:
        jan = subprocess.run(
            [sys.executable, str(REPO_ROOT / 'loop' / 'janitor.py'),
             'ensure', '--need', str(effective_floor)],
            capture_output=True, text=True)
        print(jan.stdout.strip() or jan.stderr.strip())
        free_gb = shutil.disk_usage('C:\\').free / 2**30
    if free_gb < effective_floor:
        sys.exit(f"new_slot: {free_gb:.1f} GB free on C:, below the {effective_floor:.1f} GB floor "
                 f"({'no-warm survey floor' if args.no_warm else 'warm-build floor'}). "
                  "Run the janitor (see docs §7.2) before creating or warming a slot.")

    # The branch a fresh or reset slot forks from. In normal use this is
    # whatever branch the orchestrator itself is on (integration/kernel-bg);
    # parameterizing it as "current HEAD of the repo you invoked this from"
    # keeps the script usable from a detached-HEAD CI checkout too.
    base_ref = git(REPO_ROOT, 'rev-parse', '--abbrev-ref', 'HEAD').stdout.strip()
    if not base_ref or base_ref == 'HEAD':
        base_ref = git(REPO_ROOT, 'rev-parse', 'HEAD').stdout.strip()

    slot_root.mkdir(parents=True, exist_ok=True)

    # Refuse outright to operate on the main worktree. Everything below runs
    # `checkout -B` and `reset --hard`, and pointing that at the repo root
    # rewrites the orchestrator's own branch out from under it.
    if wt.resolve() == REPO_ROOT.resolve():
        sys.exit(f"refusing to treat the repo root as slot {args.slot}'s worktree")

    is_existing_worktree = False
    if wt.exists():
        # Confirm it's actually a live git worktree and not just a stray
        # directory (e.g. left behind by a manual rm that missed .git/worktrees).
        #
        # `rev-parse --is-inside-work-tree` CANNOT answer this: it returns true
        # for ANY directory inside the main repo, and loop/slots/N/wt is inside
        # the main repo by construction. Session 9 hit this with a stub `wt/`
        # holding nothing but a leftover `vendor/`: the check said "live
        # worktree", the idempotent path then ran `git -C wt checkout -B
        # packet/... && reset --hard` which resolved to the MAIN worktree, and
        # the orchestrator's own checkout was silently moved onto a packet
        # branch. Nothing was lost only because every ref happened to sit on the
        # same commit and the tree was clean; with work in flight it would have
        # been a `reset --hard` over it.
        #
        # The question "is this path its own worktree root" is answered by
        # comparing the toplevel git reports to the path itself.
        res = git(wt, 'rev-parse', '--show-toplevel')
        if res.returncode == 0:
            try:
                same = Path(res.stdout.strip()).resolve() == wt.resolve()
            except OSError:
                same = False
            is_existing_worktree = same

    if is_existing_worktree:
        # Ownership guard BEFORE anything destructive: the clean/checkout/
        # reset below would destroy an alive worker's uncommitted work (the
        # untracked-not-archived trap that destroyed CT-000) and can orphan
        # the worker itself. Same guard lives in run_packet's reset; this is
        # the second door into the same room.
        slot_guard.refuse_if_worker_alive(slot_root, "re-fork")
        # Idempotent path: reuse the worktree and target dir, just repoint the
        # branch. -B creates the branch if it doesn't exist and force-resets
        # it to base_ref if it does -- this is the "reset rather than error"
        # contract.
        print(f"Slot {args.slot} worktree exists at {wt}; resetting branch {args.branch} to {base_ref}")
        release_orphaned_branch(args.branch, wt)
        # ORDER IS LOAD-BEARING: reset --hard FIRST (clears TRACKED
        # modifications - a dead run's modified PACKET.md aborts
        # `checkout -B` with "Please commit your changes", paid
        # 2026-09-14 ~22:30 when it blocked CT-201's dispatch), THEN
        # clean (untracked), THEN checkout -B on an unobstructed tree.
        git(wt, 'reset', '--hard', base_ref)
        git(wt, 'clean', '-fdx', '-e', 'target')
        res = git(wt, 'checkout', '-B', args.branch, base_ref)
        if res.returncode != 0:
            sys.exit(f"git checkout -B {args.branch} failed in {wt}: {res.stderr}")
        res = git(wt, 'reset', '--hard', base_ref)
        if res.returncode != 0:
            sys.exit(f"git reset --hard {base_ref} failed in {wt}: {res.stderr}")
        # Drop whatever the previous packet left uncommitted, but never the
        # target dir -- it lives outside wt (CARGO_TARGET_DIR points
        # elsewhere) so it is never at risk here; -e is defensive in case
        # that ever changes.
        git(wt, 'clean', '-fdx', '-e', 'target')
    else:
        if wt.exists():
            sys.exit(f"loop/slots/{args.slot}/wt exists but is not a git worktree; remove it manually before retrying.")
        branch_exists = bool(git(REPO_ROOT, 'branch', '--list', args.branch).stdout.strip())
        if branch_exists:
            print(f"Branch {args.branch} already exists; attaching worktree and resetting to {base_ref}")
            release_orphaned_branch(args.branch, wt)
            res = git(REPO_ROOT, 'worktree', 'add', str(wt), args.branch)
            if res.returncode != 0:
                sys.exit(f"git worktree add {wt} {args.branch} failed: {res.stderr}")
            git(wt, 'reset', '--hard', base_ref)
        else:
            print(f"Creating worktree {wt} on new branch {args.branch} from {base_ref}")
            res = git(REPO_ROOT, 'worktree', 'add', '-b', args.branch, str(wt), base_ref)
            if res.returncode != 0:
                sys.exit(f"git worktree add -b {args.branch} {wt} {base_ref} failed: {res.stderr}")

    target_dir.mkdir(parents=True, exist_ok=True)

    # Stale root-artifact guard: a worker QUESTION.md/RESULT.json committed at
    # the repo root by an old STOP merge rides every subsequent fork --
    # `reset --hard` keeps tracked files and `clean -fdx` never touches them,
    # so slot_status reports every later dispatch of the slot as
    # finished-with-question. The CC-013 incident: its committed QUESTION.md
    # sat at integration HEAD for a day and flagged PB-004/CL-005 runs that
    # had written nothing of the kind. Remove it from the fork so the slot's
    # finished-state is the worker's own signal, never an inherited file.
    for stale in ('QUESTION.md', 'RESULT.json'):
        stale_path = wt / stale
        if stale_path.exists():
            res = git(wt, 'rm', '-fq', stale)
            if res.returncode != 0:
                stale_path.unlink()
            print(f"removed stale {stale} inherited from the fork base")

    # CARGO_INCREMENTAL=0 per §7 rule 1 -- incremental state buys nothing in a
    # one-packet-per-process world and was 389 MB dead weight in the last audit.
    import os
    env = dict(os.environ)
    env['CARGO_INCREMENTAL'] = '0'
    env['CARGO_TARGET_DIR'] = str(target_dir)

    # A `class: survey` slot must not be warmed. A survey worker has no write
    # access to vendor/truck/** and never invokes cargo at all -- it reads
    # source and writes SURVEY.json -- so the warm build buys it nothing and
    # costs ~5.6 min and ~0.8-2 GB of target/ per slot. Forking three survey
    # slots warmed took free disk from 15 GB to 8.2 GB, exactly the floor below
    # which new_slot itself refuses to run, for no benefit whatsoever. The
    # verifier agrees by construction: verify.py runs only V0, V1 and V10 on a
    # survey and skips every cargo gate.
    if args.no_warm:
        print(f"Slot {args.slot} ({wt}) ready, NOT warmed (--no-warm).")
        print("  A survey slot needs no target/: the worker never runs cargo, and")
        print("  verify.py skips every cargo gate for class: survey.")
        print(f"Free disk: {shutil.disk_usage('C:\\\\').free / 2**30:.1f} GB")
        return

    print(f"Warming slot {args.slot} ({wt}), target={target_dir} ...")
    start = time.monotonic()
    # Session 50: the warm build goes through the cargo queue like every
    # other cargo invocation (a warm build is exactly the RAM spike that
    # crashed the machine when it overlapped running workers).
    warm_env = dict(env)
    qdir = REPO_ROOT / 'loop' / 'cargoq'
    warm_env['PATH'] = str(qdir) + os.pathsep + env.get('PATH', '')
    # LOOK_SHARED_TARGET (session-50 machinery, wired 2026-09-13): when set,
    # the warm build populates the SHARED target tree instead of the slot's
    # own, and a shared tree that already has content is NOT re-warmed --
    # the whole point of the shared tree is that re-forks and re-dispatches
    # reuse it, and the worker's first scoped check catches up incrementally
    # (seconds-to-minutes) instead of every attempt paying a full workspace
    # all-targets build. cargoq serializes invocations, so the shared tree
    # is race-free. One-verify architecture: full compiles are end-of-spec
    # events, not per-attempt ones.
    shared = warm_env.get('LOOK_SHARED_TARGET')
    if shared:
        shared_path = Path(shared)
        if shared_path.is_dir() and any(shared_path.iterdir()):
            print(f"LOOK_SHARED_TARGET {shared} already warm - skipping "
                  f"the workspace warm build (one-verify architecture).")
            print(f"Free disk: {shutil.disk_usage('C:\\\\').free / 2**30:.1f} GB")
            return
        warm_env['CARGO_TARGET_DIR'] = shared
    # Spike cap: the workspace all-targets check spawns rustc at full
    # machine parallelism; at low free RAM parallel rustcs die mid-expansion
    # and the warm build exits 101 with a rotating spurious cascade
    # (E0463 crate-not-found / trait-not-in-scope / random test-crate
    # errors, a DIFFERENT signature each cycle). The dispatch worker env
    # has carried CARGO_BUILD_JOBS=2 since session 50/51 -- give the warm
    # build the same cap. Evidence: 2026-09-12 21:16-23:41, slot-0 warm
    # builds failed 4+ cycles while a scoped slot-1 build on a warm target
    # passed green on the same HEAD.
    warm_env.setdefault('CARGO_BUILD_JOBS', '2')
    res = subprocess.run(['cargo', 'check', '--workspace', '--all-targets'], cwd=str(wt), env=warm_env)
    elapsed_min = (time.monotonic() - start) / 60

    if res.returncode != 0:
        sys.exit(f"warm build failed (cargo check --workspace --all-targets exit {res.returncode}) in slot {args.slot}")

    warmed_dir = Path(warm_env['CARGO_TARGET_DIR']) if warm_env.get('CARGO_TARGET_DIR') else target_dir
    target_size_gb = sum(f.stat().st_size for f in warmed_dir.rglob('*') if f.is_file()) / 2**30

    print(f"Warm build: {elapsed_min:.1f} min")
    print(f"Target dir size: {target_size_gb:.2f} GB ({warmed_dir})")
    print(f"Free disk after warm: {shutil.disk_usage('C:\\\\').free / 2**30:.1f} GB")


if __name__ == '__main__':
    main()
