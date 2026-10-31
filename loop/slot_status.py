"""One short call that says what every slot is doing. The orchestrator polls
this instead of waiting on a worker: a packet runs for tens of minutes, and
any process that waits that long is itself something that can be killed --
when one was, it took its worker down mid-run.

Liveness is the growth of the event log, not CPU time: a worker waiting on
the model and a worker whose API call will never return look identical from
the outside. --stall-minutes without a byte means hung.

Usage: python loop/slot_status.py [--stall-minutes 12] [--kill-stalled]
"""
import argparse
import ctypes
import datetime
import json
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import slot_guard  # noqa: E402

REPO_ROOT = Path(__file__).resolve().parent.parent

PROCESS_QUERY_LIMITED_INFORMATION = 0x1000


def process_alive(pid):
    """True if a process with this pid exists. OpenProcess rather than
    tool queries. Session-54 hardening: a transient OpenProcess failure
    under peak load (battery compile + workers) read LIVE slots as free
    and raced re-dispatches (the 22:11 incident) — so a failed probe is
    retried once before the slot is declared not-alive."""
    handle = ctypes.windll.kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
    if not handle:
        time.sleep(0.05)
        handle = ctypes.windll.kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
        if not handle:
            return False
    ctypes.windll.kernel32.CloseHandle(handle)
    return True


def git_status_count(wt):
    res = subprocess.run(['git', '-C', str(wt), 'status', '--porcelain'], capture_output=True, text=True, encoding='utf-8', errors='replace')
    return len([l for l in res.stdout.splitlines() if l != ''])


def read_attempt(slot):
    """The slot's frozen attempt identity, or ('-', '-').

    `attempt.json` carries the full record (base_sha, slot, branch);
    `attempt_id` is the one-line form. Either is enough to name the attempt.
    """
    record = slot / 'attempt.json'
    if record.is_file():
        try:
            data = json.loads(record.read_text(encoding='utf-8'))
            return data.get('attempt_id', '-'), data.get('base_sha', '-')
        except (ValueError, OSError):
            pass
    one = slot / 'attempt_id'
    if one.is_file():
        return one.read_text(encoding='ascii').strip(), '-'
    return '-', '-'


def read_result(slot, wt):
    """(location, data) for the worker's published result, outbox first.

    The supervisor publishes to slots/<N>/outbox/RESULT.json; the worktree
    root is accepted for pre-machinery slots.
    """
    for location, path in (('outbox', slot / 'outbox' / 'RESULT.json'),
                           ('wt', wt / 'RESULT.json')):
        if path.is_file():
            try:
                return location, json.loads(path.read_text(encoding='utf-8-sig'))
            except (ValueError, OSError):
                return location, None
    return '-', None


def git_branch_and_head(wt):
    """Branch + short HEAD, and whether HEAD is still sitting at the slot's
    fork point -- i.e. nothing has been committed in it yet. Landing
    BG-S0-002 needed exactly this and didn't have it: `packet/BG-S0-002`
    pointed at the base commit while the accepted work was on a
    differently-named attempt branch, and that had to be reconstructed from
    prose in STATE.md instead of read off the slot.

    The fork point isn't recorded anywhere on disk -- new_slot.py forks from
    whatever the orchestrator's branch happened to be at creation time and
    never writes that down -- so "no work" can't just be
    `merge-base(HEAD, integration/kernel-bg) == HEAD`, tempting as that looks
    (it's the same computation verify.py's own --base default makes). That
    equality is *also* true of any already-merged, real-work branch: once
    `--no-ff` lands a branch, its tip stays an ancestor of kernel-bg forever,
    so a live packet that never diverged and a landed packet from three
    sessions ago read identically by that test. Landing BG-S0-002 and
    BG-S0-003 are exactly the slots this would misreport on.

    The distinguishing fact is *how* HEAD is reachable from kernel-bg, not
    *whether* it is: `--no-ff` (which is what the orchestrator always uses --
    see STATE.md step 2) makes the branch tip the merge commit's *second*
    parent, so it never appears on kernel-bg's first-parent chain. A commit
    that sits directly on that chain got there without ever diverging -- the
    fork-point commit itself is the only way for HEAD to land there while
    still being "this slot's own tip".
    """
    def out(*args):
        res = subprocess.run(['git', '-C', str(wt), *args], capture_output=True, text=True, encoding='utf-8', errors='replace')
        return res.stdout.strip()

    branch = out('rev-parse', '--abbrev-ref', 'HEAD') or '?'
    head_short = out('rev-parse', '--short', 'HEAD') or '?'
    head_full = out('rev-parse', 'HEAD')

    is_ancestor = subprocess.run(
        ['git', '-C', str(wt), 'merge-base', '--is-ancestor', 'HEAD', 'integration/kernel-bg'],
        capture_output=True, text=True, encoding='utf-8', errors='replace').returncode == 0

    if is_ancestor:
        # Reachable from kernel-bg somehow -- check whether it's on the
        # direct (first-parent) line, which is where a never-diverged fork
        # point sits and a --no-ff-merged branch tip never does.
        first_parent_line = set(out('rev-list', '--first-parent', 'integration/kernel-bg').splitlines())
        no_work = head_full in first_parent_line
    else:
        # Not merged yet -- HEAD == merge-base means nothing has been
        # committed since the fork.
        fork_base = out('merge-base', 'HEAD', 'integration/kernel-bg')
        no_work = bool(fork_base) and fork_base == head_full

    return branch, head_short, no_work


def any_cargo_running():
    """Is any cargo/rustc process alive on this machine at all?

    Used only to tell a live worker from an orphaned `cmd.exe` shim. Deliberately
    machine-wide rather than per-slot: a worker's build is a grandchild of the
    shim and the parentage is not reliable through the .cmd wrapper.
    """
    try:
        res = subprocess.run(['tasklist', '/FI', 'IMAGENAME eq cargo.exe',
                              '/FI', 'IMAGENAME eq rustc.exe'],
                             capture_output=True, text=True, encoding='utf-8',
                             errors='replace', timeout=20)
    except (OSError, subprocess.SubprocessError):
        return True  # cannot tell -> assume busy, never reap on ignorance
    return 'cargo.exe' in res.stdout or 'rustc.exe' in res.stdout


def slot_disk_gb(slot):
    """(outer target GB, target INSIDE the worktree GB).

    The second one is the trap: a worker creates `wt/target` despite
    CARGO_TARGET_DIR pointing at the first, it is usually the larger of the
    two, and every disk-recovery recipe in these docs names only the outer one.
    """
    out = []
    for d in (slot / 'target', slot / 'wt' / 'target'):
        try:
            out.append(sum(f.stat().st_size for f in d.rglob('*') if f.is_file()) / 2**30
                       if d.is_dir() else 0.0)
        except OSError:
            out.append(0.0)
    return tuple(out)


# A worker session's context is the last step_finish token total in its event
# stream (opencode reports cumulative prompt size per step). 2026-10-30: G-3's
# first session reached 314k and then hung on a model call for 81 minutes;
# nothing in the loop could see the number. CTX_HIGH is the handoff mark:
# commit WIP with a state-of-play message and continue in a fresh session.
CTX_HIGH = 400_000


def context_tokens(events_log):
    if not events_log.is_file():
        return None
    with events_log.open('rb') as handle:
        handle.seek(0, 2)
        size = handle.tell()
        handle.seek(max(0, size - 400_000))
        tail = handle.read().decode('utf-8', errors='replace')
    for line in reversed(tail.splitlines()):
        if '"step_finish"' not in line:
            continue
        try:
            tokens = json.loads(line)['part']['tokens']
        except (ValueError, KeyError, TypeError):
            continue
        return tokens.get('total')
    return None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--stall-minutes', type=int, default=12)
    ap.add_argument('--kill-stalled', action='store_true')
    ap.add_argument('--disk', action='store_true',
                    help='also report both target dirs per slot, plus free space and any '
                         'leaked baseline worktrees. Run this BEFORE a session of repeated '
                         'verifies, not after.')
    args = ap.parse_args()

    slots_dir = REPO_ROOT / 'loop' / 'slots'

    if not slots_dir.is_dir():
        print("no slots yet")
        sys.exit(0)

    for slot in sorted((p for p in slots_dir.iterdir() if p.is_dir()), key=lambda p: p.name):
        events_log = slot / 'events.jsonl'
        pid_file = slot / 'worker.pid'
        pkt_file = slot / 'worker.packet'
        wt = slot / 'wt'

        packet = pkt_file.read_text(encoding='ascii').strip() if pkt_file.is_file() else '-'

        worker_pid = None
        if pid_file.is_file():
            worker_pid = int(pid_file.read_text(encoding='ascii').strip())
        alive = process_alive(worker_pid) if worker_pid else False

        size = 0
        age_min = None
        if events_log.is_file():
            st = events_log.stat()
            size = st.st_size
            age_min = round((datetime.datetime.now().timestamp() - st.st_mtime) / 60, 1)

        result_location, result_data = read_result(slot, wt)
        if result_location != '-':
            result = 'RESULT.json'
        elif (wt / 'QUESTION.md').is_file():
            result = 'QUESTION.md'
        else:
            result = '-'

        attempt_id, base_sha = read_attempt(slot)
        execution_status, outcome = '-', '-'
        if result_data:
            execution_status = result_data.get('execution_status', '-')
            outcome = (result_data.get('outcome')
                       or result_data.get('status') or '-')

        dirty = git_status_count(wt) if wt.is_dir() else 0
        branch, head, no_work = git_branch_and_head(wt) if wt.is_dir() else ('-', '-', False)

        # A dead worker can leave its `cmd.exe` shim alive, so `alive` alone
        # says RUNNING for a run that stopped hours ago. Session 9 lost two
        # workers that way and read them as busy. What separates them is
        # whether any cargo/rustc exists at all: a live worker between model
        # turns has none either, but a live worker's events.jsonl is growing,
        # and one whose log has been silent for hours with no build running is
        # a shim. DEAD? is a prompt to look, not a verdict -- reaping on a
        # label is what the STALLED mis-calibration already cost an hour to.
        toolchain_busy = any_cargo_running()

        # An active cargo invocation holds a fresh cargoq-wait lease: the
        # worker is alive but silent (blocked on the HTTP call), which the
        # age test alone reads as STALLED. 2026-09-14: that misread is the
        # CT-102 orphan/duplicate incident. WAITING_CARGO is diagnostic and
        # protective -- nothing may reset or kill the slot off this state.
        waiting_cargo = slot_guard.lease_fresh(slot)

        if alive and waiting_cargo:
            state = 'WAITING_CARGO'
        elif alive and age_min is not None and age_min > args.stall_minutes:
            state = 'DEAD?' if not toolchain_busy and age_min > 60 else 'STALLED'
        elif alive:
            state = 'RUNNING'
        elif result != '-':
            state = 'FINISHED'
        else:
            state = 'IDLE'

        ctx = context_tokens(events_log)
        ctx_col = '-' if ctx is None else f"{ctx // 1000}k" + (' CTX-HIGH' if ctx >= CTX_HIGH else '')
        pid_col = worker_pid if alive else '-'
        age_col = age_min if age_min is not None else '-'
        git_col = f"{branch}@{head}" + (' (=base, no work)' if no_work else '')
        print("slot {:<3} {:<13} packet={:<28} pid={:<7} events={:>8} bytes, {} min old  ctx={}  changed={}  {}  git={}  attempt={}  exec={}  outcome={}".format(
            slot.name, state, Path(packet).name, pid_col, size, age_col, ctx_col, dirty, result, git_col, attempt_id, execution_status, outcome))

        if args.disk:
            outer, inner = slot_disk_gb(slot)
            note = '  <-- inside the worktree, missed by "rm loop/slots/*/target"' if inner else ''
            print(f"     target {outer:5.2f} GB   wt/target {inner:5.2f} GB{note}")

        if state == 'STALLED' and args.kill_stalled:
            # STALLED is diagnostic; the kill is the only action it may
            # trigger, and never on a slot whose worker is inside a cargo
            # invocation (WAITING_CARGO took that case above -- it can only
            # reach here if the lease expired, i.e. genuinely silent).
            if slot_guard.lease_fresh(slot):
                print(f"  NOT killing pid {worker_pid}: fresh cargoq wait "
                      f"lease (worker inside a cargo invocation)")
                continue
            subprocess.run(['taskkill', '/PID', str(worker_pid), '/F'], capture_output=True, text=True, encoding='utf-8', errors='replace')
            print(f"  killed pid {worker_pid} after {age_min} min of silence")


def _disk_footer():
    free = shutil.disk_usage(str(REPO_ROOT.anchor) or 'C:').free / 2**30
    leaked = [p for p in Path(tempfile.gettempdir()).glob('look-verify-baseline-*') if p.is_dir()]
    print(f"free {free:.1f} GB (verify.py refuses to compute a baseline below 8.0)")
    if leaked:
        print(f"  {len(leaked)} leaked baseline worktree(s) from an interrupted verify: "
              + ', '.join(p.name for p in leaked))


if __name__ == '__main__':
    main()
