"""dispatch_ready: the mechanical rolling dispatcher (session 50).

One command replaces the manual new_slot/run_packet dances:
  1. READY packets whose deps are LANDED and whose write set is disjoint
     from every RUNNING row.
  2. Free slots (IDLE/FINISHED adjudicated, or a missing slot dir).
  3. gen_packet --check (anchor reality) + packet_lint before dispatch.
  4. new_slot + run_packet with the cargoq shim first in PATH and the
     CARGO_BUILD_JOBS cap.

NOT automated (judgment stays with the orchestrator): adjudicating
RESULTs, merging, amending. This script only fills the machine.

Usage:
  python loop/dispatch_ready.py --dry-run
  python loop/dispatch_ready.py            # dispatch for real
  python loop/dispatch_ready.py --max-workers 6
"""
import json
import os
import re
import sqlite3
import subprocess
import sys
import tempfile
import time
from contextlib import contextmanager
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import slot_guard  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
QUEUE = os.path.join(ROOT, "loop", "cargoq")

# ---------------------------------------------------------------------------
# Scheduling state (LOOP-MACH-1 item 1).
#
# PACKETS.jsonl is the human-readable packet SPEC. It is regenerated and
# annotated on landing and is NOT a concurrency primitive: the session-58
# lost-update race clobbered a registry row because two readers wrote back
# whole-file snapshots. `state.sqlite` (WAL) is the live scheduling state;
# claims are compare-and-swaps inside `BEGIN IMMEDIATE`, so exactly one
# dispatcher can own an attempt.
#
# Shadow mode first: with LOOK_STATE_DB=1 the JSONL flow runs unchanged and
# SQLite is written alongside it, so the two can be equivalence-checked before
# the dispatch path reads the database.
# ---------------------------------------------------------------------------
DB_NAME = "state.sqlite"
DEFAULT_LEASE_SECONDS = 1800
# States in which an attempt still owns its packet: a dispatcher must not mint
# a competing attempt. SPEC_GAP and SUPERSEDED are deliberately absent --
# those are closed outcomes, and re-booking a gap is a new attempt.
BLOCKING_STATES = ("READY", "CLAIMED", "RUNNING", "FINISHED", "ADJUDICATING",
                   "LANDED")
TERMINAL_STATES = ("LANDED", "SPEC_GAP", "SUPERSEDED")
EXECUTION_STATUSES = ("PENDING", "RUNNING", "COMPLETE", "FAILED")
OUTCOMES = ("LANDED", "SPEC_GAP", "REFUSAL", "NO_CHANGE", "SUPERSEDED",
            "INVALID")
ATTEMPT_STATES = ("READY", "CLAIMED", "RUNNING", "FINISHED", "ADJUDICATING",
                  "LANDED", "SPEC_GAP", "SUPERSEDED")

STATE_SCHEMA = """
CREATE TABLE IF NOT EXISTS attempts (
  attempt_id  TEXT PRIMARY KEY,      -- 'FHC-G1-RATIONAL-FLUX/0002'
  packet_id   TEXT NOT NULL,
  attempt_no  INTEGER NOT NULL,
  base_sha    TEXT NOT NULL,
  branch_sha  TEXT,
  slot        INTEGER,
  state       TEXT NOT NULL CHECK (state IN
              ('READY','CLAIMED','RUNNING','FINISHED','ADJUDICATING',
               'LANDED','SPEC_GAP','SUPERSEDED')),
  lease_owner TEXT, lease_expires INTEGER,
  outcome     TEXT,                  -- LANDED | SPEC_GAP | REFUSAL | NO_CHANGE | SUPERSEDED | INVALID
  findings    TEXT,                  -- JSON array
  execution_status TEXT,             -- PENDING | RUNNING | COMPLETE | FAILED
  blocked_by_capability TEXT         -- JSON array of capability names
);
CREATE UNIQUE INDEX IF NOT EXISTS attempts_packet_no
  ON attempts(packet_id, attempt_no);
CREATE TABLE IF NOT EXISTS write_locks (path TEXT PRIMARY KEY, attempt_id TEXT NOT NULL);
"""


def sh(args, **kw):
    return subprocess.run(args, capture_output=True, text=True, **kw)


def rows():
    out = []
    with open(os.path.join(ROOT, "loop", "PACKETS.jsonl"),
              encoding="utf-8-sig") as f:
        for line in f:
            line = line.strip()
            if line:
                out.append(json.loads(line))
    return out


LANDED_RE = re.compile(r"landed [0-9a-f]{7,}")

# DEFECT-3: an honest stop (the worker stopped without landing) parked the
# slot unnoticed (2N3). A FINISHED slot whose RESULT is stop-class, whose
# worker pid is dead and whose events are stale is re-dispatched EXACTLY like
# the dead-dispatch class. Adjudication debt (SPEC_GAP etc.) is deliberately
# NOT here -- those route to escalation as before.
LANDABLE_STATUSES = {"done", "done_with_recorded_adaptation"}
STOP_STATUSES = {
    "stopped", "stopped_unmet_dependency", "stopped_dependency_unlanded",
    "stopped_anchor_mismatch", "stopped_scope_guard",
    "stopped_machinery_ambiguity", "stopped_test_fixture_wall",
    "dependency_unlanded", "anchor_mismatch", "blocked", "owner_blocked",
    "done_with_honest_stop", "done_with_honest_corpus_blocker",
}
EVENTS_STALE_SECONDS = 30 * 60


def result_status(result):
    """The RESULT's status token, lowercase (outcome/execution_status fallback)."""
    if not isinstance(result, dict):
        return None
    for key in ("status", "outcome", "execution_status"):
        value = result.get(key)
        if value:
            return str(value).strip().lower()
    return None


def is_landable_result(result):
    return result_status(result) in LANDABLE_STATUSES


def is_stop_result(result):
    status = result_status(result)
    if not status:
        return False
    return status in STOP_STATUSES or status.startswith("stopped")


def events_age(slot_root):
    """Seconds since the slot's events log last grew, or None when absent."""
    try:
        return time.time() - os.path.getmtime(
            os.path.join(str(slot_root), "events.jsonl"))
    except OSError:
        return None


def stopped_slot(result, worker_owned, age):
    """True iff a FINISHED slot is an auto-redispatchable honest stop."""
    return (is_stop_result(result) and not worker_owned
            and (age is None or age > EVENTS_STALE_SECONDS))


# ---------------------------------------------------------------------------
# Per-packet dispatch claims (file-based, atomic via O_CREAT|O_EXCL).
#
# The 2026-09-14 CT-102 incident: two dispatch decisions for one packet were
# both able to run because ownership lived only in volatile slot_state
# classification. A claim file is created EXCLUSIVELY before any dispatch of
# a packet and is released only when the attempt reaches a terminal state
# (RESULT adjudicated / packet landed) or when the owning worker is
# confirmed dead AND its work has been archived. A claim whose owning pid is
# dead and whose slot holds no live worker or fresh cargoq lease is stale
# and may be taken over. Paid again 2026-09-14 ~21:30Z: the parallel
# operator agent's git hygiene REVERTED this file's uncommitted guard
# edits, silently re-arming the bug -- commit harness changes immediately.
# ---------------------------------------------------------------------------

CLAIMS_DIR = os.path.join(ROOT, "loop", "claims")


def claim_path(packet_id):
    safe = packet_id.replace("/", "_")
    return os.path.join(CLAIMS_DIR, safe + ".claim.json")


def claim_packet(packet_id, slot, owner="dispatch_ready"):
    """Atomically become this packet's dispatch owner. Returns
    (True, None) on success, (False, existing_claim_dict) if a live claim
    exists. A stale claim (dead pid, dead-or-absent slot worker, no fresh
    cargoq lease) is taken over."""
    os.makedirs(CLAIMS_DIR, exist_ok=True)
    existing = read_claim(packet_id)
    if existing is not None:
        if claim_live(existing):
            return False, existing
        try:
            os.unlink(claim_path(packet_id))
        except OSError:
            pass
    claim = {"packet": packet_id, "slot": slot, "owner": owner,
             "pid": None, "since": time.time()}
    flags = os.O_CREAT | os.O_EXCL | os.O_WRONLY
    try:
        fd = os.open(claim_path(packet_id), flags)
    except FileExistsError:
        return False, read_claim(packet_id)
    with os.fdopen(fd, "w", encoding="utf-8") as f:
        json.dump(claim, f)
    return True, None


def read_claim(packet_id):
    try:
        with open(claim_path(packet_id), encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError):
        return None


def claim_live(claim):
    """A claim owns the packet while its slot is owned (live worker pid or
    fresh cargoq lease) or its recorded dispatch pid is alive. A slot with
    a RESULT FOR THIS PACKET is terminal-pending: the claim still holds --
    re-dispatch under a finished-but-unadjudicated attempt is the
    duplicate class this file exists to prevent. A RESULT for a DIFFERENT
    packet is landing residue (the CT-202-in-slot-1 class that wedged
    CT-000's claim for 5 operator cycles on 2026-09-15): it does not hold
    the claim."""
    if not isinstance(claim, dict):
        return False
    packet = claim.get("packet")
    slot = claim.get("slot")
    if slot is not None:
        slot_root = os.path.join(ROOT, "loop", "slots", str(slot))
        # Slot ownership holds the claim ONLY while the slot still runs
        # THIS packet: a re-forged slot runs a different packet whose
        # worker would otherwise hold the old packet's claim forever
        # (paid: CT-103's claim held by CT-102's worker, 2026-09-14
        # ~23:00).
        pkt_file = os.path.join(slot_root, "worker.packet")
        try:
            slot_packet = Path(pkt_file).read_text(
                encoding="ascii").strip().removesuffix(".md")
        except OSError:
            slot_packet = None
        if slot_packet == packet and slot_guard.slot_owned(slot_root):
            return True
        for res in (os.path.join(slot_root, "outbox", "RESULT.json"),
                    os.path.join(slot_root, "wt", "RESULT.json")):
            if os.path.isfile(res):
                try:
                    with open(res, encoding="utf-8-sig") as f:
                        rj = json.load(f)
                    rid = rj.get("packet") or rj.get("id")
                except (OSError, ValueError):
                    rid = None
                # Unreadable RESULT: assume it is this attempt's (hold).
                if rid is None or rid == packet:
                    # An honest stop is not a terminal-pending attempt: the
                    # dispatcher re-dispatches it (DEFECT-3), so it must not
                    # hold the claim. Every other RESULT for this packet is
                    # pending adjudication and does.
                    if (rid == packet and stopped_slot(
                            rj, slot_guard.slot_owned(slot_root),
                            events_age(slot_root))):
                        continue
                    return True
                # Residue from another packet: not ours, does not hold.
    pid = claim.get("pid")
    return bool(pid) and slot_guard.pid_alive(pid)


def release_claim(packet_id):
    try:
        os.unlink(claim_path(packet_id))
    except OSError:
        pass


def claim_record_worker(packet_id, slot):
    """After a successful dispatch, record the worker pid in the claim so
    staleness checks are precise."""
    claim = read_claim(packet_id)
    if claim is None:
        return
    claim["slot"] = slot
    try:
        with open(os.path.join(ROOT, "loop", "slots", str(slot),
                               "worker.pid"), encoding="ascii") as f:
            claim["pid"] = int(f.read().strip())
    except (OSError, ValueError):
        pass
    tmp = claim_path(packet_id) + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(claim, f)
    os.replace(tmp, claim_path(packet_id))


def landed(r):
    """The LANDED <sha> note marker is the truth (wave_manifest's
    convention), regardless of the status field: session 51 saw a row
    stuck at READY with the LANDED note and dispatch stayed blocked on a
    packet that was already merged."""
    s = (r.get("status") or "").lower()
    note = (r.get("note") or "").lower()
    return s == "done" or LANDED_RE.search(note) is not None


# kernel/mod.rs is the standard one-line pub-mod registration file: same-file
# work there is the DESIGNED textual conflict, resolved at merge (build spec
# section 4) - it does not block dispatch. The CC program's construct/mod.rs
# is the same convention (session 51).
EXPECTED = {"vendor/truck/truck-certified/src/kernel/mod.rs",
            "vendor/truck/truck-certified/src/construct/mod.rs"}


# ---------------------------------------------------------------------------
# Attempt identities (item 2) and the atomic claim/lease state machine.
# ---------------------------------------------------------------------------

def state_db_path(root=ROOT):
    return os.path.join(root, "loop", DB_NAME)


def state_enabled(env=None):
    env = os.environ if env is None else env
    return env.get("LOOK_STATE_DB") == "1"


def connect_state(path, timeout=30.0):
    """A WAL connection with a busy timeout long enough for claim contention.

    `isolation_level=None` puts the connection in autocommit so the explicit
    `BEGIN IMMEDIATE` below is the transaction boundary, not Python's implicit
    one. A second claimer blocks in `BEGIN IMMEDIATE` until the first commits,
    then its UPDATE finds the state already moved.
    """
    conn = sqlite3.connect(str(path), timeout=timeout, isolation_level=None)
    conn.row_factory = sqlite3.Row
    conn.execute("PRAGMA journal_mode=WAL")
    conn.execute("PRAGMA busy_timeout=30000")
    conn.execute("PRAGMA foreign_keys=ON")
    return conn


def init_state(conn):
    conn.executescript(STATE_SCHEMA)
    return conn


@contextmanager
def immediate(conn):
    conn.execute("BEGIN IMMEDIATE")
    try:
        yield conn
    except BaseException:
        conn.execute("ROLLBACK")
        raise
    conn.execute("COMMIT")


def _now():
    return int(time.time())


def attempt_no(attempt_id):
    """'PKT/0002' -> 2. The number is the immutable evidence slot."""
    return int(str(attempt_id).rsplit("/", 1)[-1])


def mint_attempt(conn, packet_id, base_sha, slot=None, state="READY",
                 lease_owner=None, lease_seconds=0):
    """Insert the next attempt for a packet. The caller owns the transaction."""
    row = conn.execute(
        "SELECT COALESCE(MAX(attempt_no), 0) AS n FROM attempts "
        "WHERE packet_id=?", (packet_id,)).fetchone()
    no = (row["n"] if row else 0) + 1
    aid = f"{packet_id}/{no:04d}"
    expires = (_now() + lease_seconds) if lease_owner else None
    conn.execute(
        "INSERT INTO attempts(attempt_id, packet_id, attempt_no, base_sha, "
        "slot, state, lease_owner, lease_expires) VALUES(?,?,?,?,?,?,?,?)",
        (aid, packet_id, no, base_sha, slot, state, lease_owner, expires))
    return aid


def claim_attempt(conn, attempt_id, slot, lease_owner,
                  lease_seconds=DEFAULT_LEASE_SECONDS):
    """CAS READY -> CLAIMED. Exactly one caller can win."""
    now = _now()
    with immediate(conn):
        cur = conn.execute(
            "UPDATE attempts SET state='CLAIMED', slot=?, lease_owner=?, "
            "lease_expires=? WHERE attempt_id=? AND state='READY'",
            (slot, lease_owner, now + lease_seconds, attempt_id))
        return cur.rowcount == 1


def _reap_in_tx(conn, now):
    return conn.execute(
        "UPDATE attempts SET state='READY', slot=NULL, lease_owner=NULL, "
        "lease_expires=NULL WHERE state IN ('CLAIMED','RUNNING') "
        "AND lease_expires IS NOT NULL AND lease_expires < ?", (now,))


def reap_expired(conn, now=None):
    """Return expired claims to READY. Crash-consistent: lease expiry is a
    timestamp, so a dead dispatcher's claim is reclaimed by the next cycle
    rather than wedging the packet forever."""
    now = _now() if now is None else now
    with immediate(conn):
        return _reap_in_tx(conn, now).rowcount


def latest_attempt(conn, packet_id):
    return conn.execute(
        "SELECT * FROM attempts WHERE packet_id=? "
        "ORDER BY attempt_no DESC LIMIT 1", (packet_id,)).fetchone()


def active_attempt(conn, packet_id):
    """The latest attempt while it still owns the packet, else None."""
    row = latest_attempt(conn, packet_id)
    if row is None or row["state"] in TERMINAL_STATES:
        return None
    return row


def claim_for_dispatch(conn, packet_id, base_sha, slot, lease_owner,
                       lease_seconds=DEFAULT_LEASE_SECONDS):
    """Mint-and-claim the next attempt, or return None if one is live.

    The reap, the live-attempt check, the attempt-number allocation and the
    insert all happen inside one `BEGIN IMMEDIATE`, so two dispatchers racing
    on the same packet cannot both mint attempt N+1.
    """
    now = _now()
    with immediate(conn):
        _reap_in_tx(conn, now)
        row = conn.execute(
            "SELECT attempt_no, state FROM attempts WHERE packet_id=? "
            "ORDER BY attempt_no DESC LIMIT 1", (packet_id,)).fetchone()
        if row is not None and row["state"] in BLOCKING_STATES:
            return None
        no = (row["attempt_no"] if row else 0) + 1
        aid = f"{packet_id}/{no:04d}"
        conn.execute(
            "INSERT INTO attempts(attempt_id, packet_id, attempt_no, base_sha, "
            "slot, state, lease_owner, lease_expires) VALUES(?,?,?,?,?,?,?,?)",
            (aid, packet_id, no, base_sha, slot, "CLAIMED", lease_owner,
             now + lease_seconds))
        return aid


def transition(conn, attempt_id, frm, to, **columns):
    """Generic guarded state move. Returns True iff a row moved."""
    if to not in ATTEMPT_STATES:
        raise ValueError(f"unknown attempt state {to!r}")
    states = (frm,) if isinstance(frm, str) else tuple(frm)
    sets = ["state=?"] + [f"{key}=?" for key in columns]
    values = [to, *columns.values()]
    placeholders = ",".join("?" for _ in states)
    values.extend([attempt_id, *states])
    sql = (f"UPDATE attempts SET {', '.join(sets)} "
           f"WHERE attempt_id=? AND state IN ({placeholders})")
    with immediate(conn):
        return conn.execute(sql, values).rowcount == 1


def claim_adjudication(conn, attempt_id):
    """FINISHED -> ADJUDICATING, claimed atomically by the landing side.

    Once here, no scheduler touches the packet: a competing dispatch sees
    ADJUDICATING and is refused, so an attempt cannot be landed twice.
    """
    with immediate(conn):
        cur = conn.execute(
            "UPDATE attempts SET state='ADJUDICATING', lease_owner=NULL, "
            "lease_expires=NULL WHERE attempt_id=? AND state='FINISHED'",
            (attempt_id,))
        return cur.rowcount == 1


def finish_attempt(conn, attempt_id, execution_status="COMPLETE", outcome=None,
                   findings=None, branch_sha=None):
    if execution_status not in EXECUTION_STATUSES:
        raise ValueError(f"unknown execution_status {execution_status!r}")
    if outcome is not None and outcome not in OUTCOMES:
        raise ValueError(f"unknown outcome {outcome!r}")
    with immediate(conn):
        cur = conn.execute(
            "UPDATE attempts SET state='FINISHED', execution_status=?, "
            "outcome=?, findings=?, "
            "branch_sha=COALESCE(?, branch_sha), lease_owner=NULL, "
            "lease_expires=NULL "
            "WHERE attempt_id=? AND state IN ('CLAIMED','RUNNING')",
            (execution_status, outcome,
             json.dumps(list(findings)) if findings is not None else None,
             branch_sha, attempt_id))
        return cur.rowcount == 1


def land_attempt(conn, attempt_id, branch_sha=None):
    with immediate(conn):
        cur = conn.execute(
            "UPDATE attempts SET state='LANDED', outcome='LANDED', "
            "execution_status='COMPLETE', "
            "branch_sha=COALESCE(?, branch_sha), lease_owner=NULL, "
            "lease_expires=NULL "
            "WHERE attempt_id=? AND state='ADJUDICATING'",
            (branch_sha, attempt_id))
        return cur.rowcount == 1


def record_outcome(conn, attempt_id, execution_status, outcome, findings=None,
                   blocked_by_capability=None, branch_sha=None):
    """Write the two-state outcome onto an attempt.

    `execution_status` says whether the worker finished; `outcome` says what
    the finished work was worth. G10 is COMPLETE + SPEC_GAP, not an ambiguous
    "DONE with a spec_gap field" -- that ambiguity is what this separates.
    """
    if execution_status not in EXECUTION_STATUSES:
        raise ValueError(f"unknown execution_status {execution_status!r}")
    if outcome not in OUTCOMES:
        raise ValueError(f"unknown outcome {outcome!r}")
    state = {"LANDED": "LANDED", "SPEC_GAP": "SPEC_GAP",
             "SUPERSEDED": "SUPERSEDED"}.get(outcome, "FINISHED")
    with immediate(conn):
        cur = conn.execute(
            "UPDATE attempts SET state=?, execution_status=?, outcome=?, "
            "findings=?, blocked_by_capability=?, "
            "branch_sha=COALESCE(?, branch_sha), lease_owner=NULL, "
            "lease_expires=NULL WHERE attempt_id=?",
            (state, execution_status, outcome,
             json.dumps(list(findings)) if findings is not None else None,
             json.dumps(list(blocked_by_capability))
             if blocked_by_capability else None,
             branch_sha, attempt_id))
        return cur.rowcount == 1


def build_result(packet_id, attempt_id, execution_status, outcome,
                 findings=None, blocked_by_capability=None, **extra):
    """The RESULT.json payload with the two states kept distinct."""
    if execution_status not in EXECUTION_STATUSES:
        raise ValueError(f"unknown execution_status {execution_status!r}")
    if outcome not in OUTCOMES:
        raise ValueError(f"unknown outcome {outcome!r}")
    result = {
        "id": packet_id,
        "attempt_id": attempt_id,
        "execution_status": execution_status,
        "outcome": outcome,
        "findings": list(findings or []),
    }
    if blocked_by_capability:
        result["blocked_by_capability"] = list(blocked_by_capability)
    result.update(extra)
    return result


def result_path(root, packet_id, attempt_no_value):
    return Path(root) / "loop" / "results" / packet_id / \
        f"{int(attempt_no_value):04d}.json"


def file_result(root, packet_id, attempt_no_value, result):
    """Write one attempt's evidence. Never overwrites an earlier attempt.

    Old attempts' evidence is the only record of what was tried and why it
    was rejected; a landing that reused the path would destroy exactly the
    artifact a later re-booking reads. The existence check makes that a hard
    error, not a convention.
    """
    path = result_path(root, packet_id, attempt_no_value)
    if path.exists():
        raise FileExistsError(
            f"attempt evidence is immutable: {path} already exists")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n",
                    encoding="utf-8")
    return path


def collect_result(slot_root, packet_id=None):
    """The worker's published result: outbox first, then the worktree root.

    The supervisor publishes to `slots/<N>/outbox/RESULT.json` (item 3); the
    worktree-root location is accepted so pre-machinery slots keep working.
    """
    for candidate in (Path(slot_root) / "outbox" / "RESULT.json",
                      Path(slot_root) / "wt" / "RESULT.json"):
        if candidate.is_file():
            try:
                data = json.loads(candidate.read_text(encoding="utf-8-sig"))
            except (ValueError, OSError):
                return None
            if packet_id is None or data.get("id") == packet_id \
                    or data.get("packet") == packet_id:
                return data
    return None


# ---------------------------------------------------------------------------
# Shadow-mode equivalence (item 1): the JSONL decision and the SQLite decision
# are computed from the same pure predicate; the mirror only has to be
# faithful for the two to agree.
# ---------------------------------------------------------------------------

def derive_state(row, landed_ids):
    if row["id"] in landed_ids:
        return "LANDED"
    status = (row.get("status") or "READY").upper()
    return {"RUNNING": "RUNNING", "BLOCKED": "SPEC_GAP",
            "SUPERSEDED": "SUPERSEDED", "DONE": "LANDED"}.get(status, "READY")


IN_SESSION_FILE = os.path.join(ROOT, "loop", "IN_SESSION_EDITS")
HOLD_FILE = os.path.join(ROOT, "loop", "OPERATOR_HOLD")


def hold_ids():
    """Owner-parked packet ids (loop/OPERATOR_HOLD, one id per line).

    The overnight operator's registry-hygiene step flips BLOCKED rows READY
    when their deps land; this file makes the hold mechanical so a flip
    cannot resurrect a parked packet.
    """
    try:
        with open(HOLD_FILE, encoding="utf-8") as f:
            return {line.split("#", 1)[0].strip() for line in f
                    if line.split("#", 1)[0].strip()}
    except OSError:
        return set()


def _scope_norm(path):
    # Write sets mix repo-relative paths (truck123d/...) with vendor-relative
    # ones (truck-shapeops/...) and globs; compare on one normalized prefix.
    p = path.replace("\\", "/").strip()
    if p.startswith("vendor/truck/"):
        p = p[len("vendor/truck/"):]
    return p.split("*", 1)[0]


def in_session_scope():
    """The `scope:` prefixes of loop/IN_SESSION_EDITS, or [] when no
    owner-authorized in-session edit exception is active (AGENTS.md)."""
    try:
        with open(IN_SESSION_FILE, encoding="utf-8") as f:
            lines = f.read().splitlines()
    except OSError:
        return []
    return [_scope_norm(line.split(":", 1)[1]) for line in lines
            if line.strip().startswith("scope:") and line.split(":", 1)[1].strip()]


def in_session_clash(writes, scope=None):
    """Write-set entries that overlap the active in-session edit scope."""
    scope = in_session_scope() if scope is None else scope
    held = []
    for w in writes:
        n = _scope_norm(w)
        if any(n.startswith(s) or s.startswith(n) for s in scope if s):
            held.append(w)
    return sorted(held)


def row_writes(row):
    """The packet's write set, normalized over BOTH registry key names.

    2026-10-23 defect (paid: the RZ-68/TT-1B live contact.rs collision):
    every read site used `row.get("writes", [])` only, but all modern
    registry rows (RZ-5x onward, TT-*, PZ-*) carry `write_allow` -- so
    the entire write-set disjointness machinery read an empty set for
    every packet registered in the current era and never held anything.
    """
    return (set(row.get("writes", []) or [])
            | set(row.get("write_allow", []) or []))


def dispatchable(row, state, landed_ids, assigned, dead, running_writes):
    if state != "READY":
        return False
    if row["id"] in hold_ids():
        return False
    if in_session_clash(row_writes(row)):
        return False
    if row["id"] in assigned or row["id"] in dead:
        return False
    # The dependency gate: BOTH the legacy marker list (`needs`) and the
    # yaml `depends_on` chain must be fully landed. The depends_on check is
    # the out-of-order-dispatch fix (the 2B/2C/2D incident: the chain
    # dispatched pre-dep because only `needs` was consulted).
    if any(n not in landed_ids for n in row.get("needs", [])):
        return False
    if any(n not in landed_ids for n in row.get("depends_on", [])):
        return False
    writes = row_writes(row)
    if (writes - EXPECTED) & (running_writes - EXPECTED):
        return False
    return True


def mirror_rows(conn, rows, landed_ids):
    with immediate(conn):
        for row in rows:
            state = derive_state(row, landed_ids)
            conn.execute(
                "INSERT OR REPLACE INTO attempts(attempt_id, packet_id, "
                "attempt_no, base_sha, state) VALUES(?,?,?,?,?)",
                (f"{row['id']}/0001", row["id"], 1, "", state))


def shadow_compare(rows_, assigned, dead, running_writes, db_path=None):
    """One dispatch cycle, decided twice: JSONL bookkeeping vs SQLite state."""
    jsonl_landed = {r["id"] for r in rows_ if landed(r)}
    jsonl_decisions = [
        r["id"] for r in rows_
        if dispatchable(r, derive_state(r, jsonl_landed), jsonl_landed,
                        assigned, dead, running_writes)]

    temp = None
    if db_path is None:
        handle, db_path = tempfile.mkstemp(prefix="look-state-", suffix=".sqlite")
        os.close(handle)
        temp = db_path
    conn = connect_state(db_path)
    try:
        init_state(conn)
        mirror_rows(conn, rows_, jsonl_landed)
        sqlite_landed = {row["packet_id"] for row in conn.execute(
            "SELECT packet_id FROM attempts WHERE state='LANDED'")}
        sqlite_decisions = []
        for row in rows_:
            state_row = conn.execute(
                "SELECT state FROM attempts WHERE packet_id=? "
                "ORDER BY attempt_no DESC LIMIT 1", (row["id"],)).fetchone()
            state = state_row["state"] if state_row else "READY"
            if dispatchable(row, state, sqlite_landed, assigned, dead,
                            running_writes):
                sqlite_decisions.append(row["id"])
    finally:
        conn.close()
        if temp:
            for suffix in ("", "-wal", "-shm"):
                try:
                    os.remove(temp + suffix)
                except OSError:
                    pass
    return {"equal": jsonl_decisions == sqlite_decisions,
            "jsonl": jsonl_decisions, "sqlite": sqlite_decisions}


def slots():
    d = os.path.join(ROOT, "loop", "slots")
    res = {}
    if os.path.isdir(d):
        for name in sorted(os.listdir(d), key=lambda x: int(x) if
                           x.isdigit() else 999):
            st = sh([sys.executable, os.path.join(ROOT, "loop",
                    "slot_status.py")], )
            break  # slot_status prints all; parse below instead
    return res


def slot_states():
    out = sh([sys.executable, os.path.join(ROOT, "loop", "slot_status.py")])
    states = {}
    assigned = set()
    dead = set()   # FINISHED with no RESULT.json in the wt = dead dispatch
    slot_of = {}   # packet id -> slot number
    pending = {}   # slot -> packet id: FINISHED with a MATCHED, unlanded
                   # RESULT - awaiting adjudication, NEVER free (the
                   # original CT-000 sin: a heartbeat re-fork destroyed a
                   # finished, green implementation; paid again with
                   # CT-300's pending landing on 2026-09-15 00:34)
    stopped = {}   # slot -> packet id: FINISHED, matched stop-class RESULT,
                   # dead worker, stale events - re-dispatched like a dead
                   # dispatch (DEFECT-3). SPEC_GAP stays in `pending`.
    for line in out.stdout.splitlines():
        parts = line.split()
        if len(parts) >= 2 and parts[0] == "slot" and parts[1].isdigit():
            states[parts[1]] = parts[2]
            pkt = None
            if len(parts) >= 4 and parts[3].startswith("packet="):
                pkt = parts[3][len("packet="):].removesuffix(".md")
            if pkt:
                slot_of[pkt] = parts[1]
                # Session-54 belt-and-suspenders: a transient liveness
                # misread (OpenProcess failing under peak load) read live
                # slots as free and raced re-dispatches. Events fresher
                # than 3 minutes force RUNNING regardless of the probe.
                try:
                    ev = os.path.join(ROOT, "loop", "slots", parts[1],
                                      "events.jsonl")
                    ev_age = time.time() - os.path.getmtime(ev)
                except OSError:
                    ev_age = None
                state = parts[2]
                if state != "RUNNING" and ev_age is not None and ev_age < 180 \
                        and pkt and not os.path.isfile(
                            os.path.join(ROOT, "loop", "slots", parts[1],
                                         "wt", "RESULT.json")):
                    state = "RUNNING"
                    states[parts[1]] = "RUNNING"
                res = os.path.join(ROOT, "loop", "slots", parts[1],
                                   "wt", "RESULT.json")
                res_id = None
                rj = None
                if os.path.isfile(res):
                    try:
                        with open(res, encoding="utf-8-sig") as f:
                            rj = json.load(f)
                        res_id = (rj.get("packet") or rj.get("id") or "")
                    except Exception:
                        rj = None
                        res_id = "?unreadable"
                if parts[2] == "RUNNING" or res_id == pkt:
                    if (parts[2] == "FINISHED" and res_id == pkt
                            and stopped_slot(rj, slot_guard.slot_owned(
                                os.path.join(ROOT, "loop", "slots", parts[1])),
                                ev_age)):
                        # DEFECT-3: an honest stop on a dead, stale slot is
                        # not pending adjudication - it is re-dispatched.
                        stopped[parts[1]] = pkt
                    else:
                        assigned.add(pkt)
                        if parts[2] == "FINISHED" and res_id == pkt:
                            pending[parts[1]] = pkt
                elif slot_guard.slot_owned(
                        os.path.join(ROOT, "loop", "slots", parts[1])):
                    # Alive worker pid or fresh cargoq wait lease: the
                    # attempt owns this slot even though events are stale
                    # and no RESULT exists. 2026-09-14: an alive-but-quiet
                    # worker (blocked on a wedged cargoq) was classified a
                    # dead dispatch and the packet re-dispatched elsewhere,
                    # producing two live workers on CT-102.
                    assigned.add(pkt)
                else:
                    # Stale RESULT from another packet (or none), and the
                    # slot provably holds no live worker: garbage - the
                    # filed copy lives in loop/results/. The slot is free
                    # for THIS packet after the stale file goes.
                    dead.add(pkt)
    return states, assigned, dead, slot_of, pending, stopped


def main():
    dry = "--dry-run" in sys.argv
    # 4, not 6: the session-51 re-derived RAM arithmetic caps clean warm
    # builds at 4 workers; above that, concurrent prewarms re-enter the
    # 0xc0000409 zone (recorded 2026-09-05: CTE-000 lost the warm-build
    # lottery twice and CTE-006/CL-005 collided at the same second while 6
    # ran). Dead workers make the machine slower, not faster.
    max_workers = 4
    for a in sys.argv:
        if a.startswith("--max-workers="):
            max_workers = int(a.split("=")[1])
    rs = rows()
    by_id = {r["id"]: r for r in rs}
    states, assigned, dead, slot_of, pending, stopped = slot_states()
    # Owner holds also cover the dead-dispatch and honest-stop re-dispatch
    # paths, which bypass dispatchable().
    parked = hold_ids()
    dead -= parked
    stopped = {slot: pkt for slot, pkt in stopped.items() if pkt not in parked}
    stopped_pkts = set(stopped.values())
    # Session-54 fix (paid by CFP-001 x BREP-002): the running write-set
    # came from rows with status == "RUNNING", but this program's rows stay
    # READY with the LANDED-marker-in-note convention, so every in-flight
    # packet was invisible to the clash check and BREP-002 dispatched into
    # assemble.rs while CFP-001 (same defect, same file) was live. Slot
    # ground truth beats row bookkeeping (the session-50 doctrine).
    running = [by_id[p] for p, s in slot_of.items()
               if states.get(s) == "RUNNING" and p in by_id
               and not landed(by_id[p])]
    running_writes = {w for r in running for w in row_writes(r)}
    # A FINISHED slot whose matched RESULT is not yet landed (registry row
    # not DONE) is PENDING ADJUDICATION - the slot is not free, its
    # worktree holds the only copy of the worker's evidence. Landed
    # residue (row already DONE) is genuinely free.
    pending_free = {s for s, p in pending.items()
                    if p in by_id and landed(by_id[p])}
    pending_hold = {s for s in pending if s not in pending_free}
    free = [s for s, st in states.items()
            if st in ("IDLE", "FINISHED") and s not in pending_hold]
    next_slot = max((int(s) for s in states), default=-1) + 1
    busy = sum(1 for st in states.values() if st == "RUNNING")

    # Shadow-mode equivalence (item 1): decide the same cycle from the JSONL
    # bookkeeping and from a mirrored SQLite state, and refuse to call the
    # migration equivalent until the two agree.
    if "--shadow-compare" in sys.argv:
        report = shadow_compare(rs, assigned, dead, running_writes)
        print(f"shadow-compare jsonl:  {report['jsonl']}")
        print(f"shadow-compare sqlite: {report['sqlite']}")
        print("shadow-compare: " + ("EQUAL" if report["equal"] else "DIVERGED"))
        return 0 if report["equal"] else 1

    state_conn = None
    if state_enabled():
        state_conn = init_state(connect_state(state_db_path()))
        reaped = reap_expired(state_conn)
        if reaped:
            print(f"state.sqlite: reaped {reaped} expired claim(s)")

    print(f"slots: {len(states)} ({busy} running, {len(free)} free); "
          f"slot-assigned packets: {len(assigned)}")
    acted = 0
    for r in rs:
        if acted + busy >= max_workers or not free and acted == 0:
            if acted + busy >= max_workers:
                break
        if r.get("status") != "READY":
            continue
        if r["id"] in parked:
            continue
        if landed(r):
            # LANDED marker beats a stale READY status (session-51: 307
            # was re-dispatched onto a slot minutes after its merge
            # because only the status field was read). Its claim, if any,
            # is litter now.
            release_claim(r["id"])
            continue
        if r["id"] in assigned:
            continue  # already in a slot (ground truth beats row status)
        if r["id"] in dead or r["id"] in stopped_pkts:
            # A dead dispatch holds nothing (no RESULT, no code); a stopped
            # dispatch holds a stop-class RESULT. Both are reset and
            # re-dispatched the same way (DEFECT-3). BUT reset-only RESTORES
            # the filed RESULT.json (its semantics), so the stale file is
            # removed AFTER the reset - otherwise the machinery resurrects
            # the very file that marks the slot dead.
            s = slot_of.get(r["id"])
            why = ("STOPPED (stop-class RESULT, dead worker, stale events)"
                   if r["id"] in stopped_pkts
                   else "DEAD dispatch (slot holds no matching RESULT)")
            if s and dry:
                print(f"  {r['id']}: {why} (slot {s}) - would reset + delete "
                      f"+ redispatch")
                continue
            if s:
                reset = sh([sys.executable, os.path.join(ROOT, "loop",
                            "run_packet.py"), "--slot", s, "--reset-only",
                            "--packet", os.path.join(ROOT, "loop", "packets",
                            r["id"] + ".md")])
                if reset.returncode != 0:
                    # The reset guard refused: the slot's worker is alive
                    # (the 2026-09-14 orphan class). This is not a dead
                    # dispatch after all -- leave everything in place.
                    print(f"  {r['id']}: reset REFUSED (slot {s} worker "
                          f"alive or cargoq wait active) - leaving it "
                          f"alone: {(reset.stderr or '').strip()[-200:]}")
                    continue
                res = os.path.join(ROOT, "loop", "slots", s, "wt",
                                   "RESULT.json")
                if os.path.isfile(res):
                    os.remove(res)
                free.append(s)
        # The depends_on gate MUST be consulted here too: the 649821f7 fix
        # landed it in dispatchable()/mirror_rows only, and the 2N wave
        # (2026-09-17) proved the inline path still dispatched pre-dep
        # when rows carried depends_on without needs. Both lists gate.
        needs = r.get("needs", []) + r.get("depends_on", [])
        unmet = [n for n in needs
                 if n not in by_id or not landed(by_id[n])]
        if unmet:
            print(f"  {r['id']}: blocked on {unmet}")
            continue
        writes = row_writes(r)
        # kernel/mod.rs is the standard one-line pub-mod registration file:
        # same-file work there is the DESIGNED textual conflict, resolved at
        # merge (build spec section 4) - it does not block dispatch. The CC
        # program's construct/mod.rs is the same convention (session 51).
        clash = (writes - EXPECTED) & (running_writes - EXPECTED)
        if clash:
            print(f"  {r['id']}: write-set clash with a RUNNING row: "
                  f"{sorted(clash)[:2]}")
            continue
        held = in_session_clash(writes)
        if held:
            print(f"  {r['id']}: in-session scope holds {held[:2]} "
                  f"(loop/IN_SESSION_EDITS)")
            continue
        pk = os.path.join(ROOT, "loop", "packets", r["id"] + ".md")
        chk = sh([sys.executable, os.path.join(ROOT, "loop",
                  "gen_packet.py"), "--check", pk])
        if chk.returncode != 0:
            print(f"  {r['id']}: ANCHOR CHECK FAILED - fix before "
                  f"dispatch:\n{chk.stdout[-400:]}")
            continue
        lint = sh([sys.executable, os.path.join(ROOT, "loop",
                   "packet_lint.py"), pk])
        if "FAIL" in lint.stdout:
            print(f"  {r['id']}: LINT FAIL:\n{lint.stdout[-300:]}")
            continue
        # All pre-flight checks passed: atomically claim the packet. In a
        # dry-run never create the file (it would block the real dispatch).
        ok, existing = ((True, None) if dry
                        else claim_packet(r["id"], slot=slot_of.get(r["id"])))
        if not ok:
            print(f"  {r['id']}: claim held by slot "
                  f"{existing.get('slot') if existing else '?'} "
                  f"(pid {existing.get('pid') if existing else '?'} live "
                  f"or RESULT pending) - not dispatching a duplicate")
            continue
        slot = free.pop(0) if free else str(next_slot)
        next_slot = max(next_slot, int(slot) + 1)
        branch = "packet/" + r["id"]
        print(f"  {r['id']} -> slot {slot} ({branch})")
        if dry:
            acted += 1
            # The dry-run plan must reflect the serialization a real run
            # performs: without this, two same-write-set READY packets both
            # appear in the plan and the plan lies (paid 2026-10-04: the
            # dry-run showed LP-REFINE-ATTRIB-1 + LP-PERF-INSTR-1 both
            # dispatched onto bd_bridge.rs).
            running_writes |= writes
            continue
        shared_target = os.environ.get(
            "LOOK_SHARED_TARGET",
            os.path.join(ROOT, "loop", "target-shared"))
        slot_wt = os.path.join(ROOT, "loop", "slots", str(slot), "wt")
        # A NEW slot (past the adjudicated-slot pool) has no worktree yet:
        # reset-only refuses missing worktrees, so new_slot must run FIRST
        # for fresh slots or they deadlock forever (watched failing
        # 2026-09-19: TRACER-EXIT/E5 refused "no worktree at slots\8\wt"
        # on every heartbeat cycle, never dispatching). For an existing
        # slot the original order stands: reset-only guards liveness,
        # then new_slot re-forks the branch.
        fresh_slot = not os.path.isdir(slot_wt)
        # Session 71: a class:survey packet never runs cargo - warm its slot
        # with --no-warm (new_slot's own recommendation) so survey dispatches
        # cost the worktree only and trip the 3 GB no-warm floor instead of
        # the 8 GB warm-build floor (paid: three audit surveys held on the
        # floor while the machine sat above 7.5 GB).
        survey_class = False
        try:
            with open(pk, encoding="utf-8") as _fh:
                for _line in _fh:
                    if _line.strip().startswith("class:"):
                        survey_class = "survey" in _line.split(":", 1)[1].lower()
                        break
        except OSError:
            pass
        ns_args = [sys.executable, os.path.join(ROOT, "loop", "new_slot.py"),
                   "--slot", str(slot), "--branch", branch]
        if survey_class:
            ns_args.append("--no-warm")
        if fresh_slot:
            ns = sh(ns_args,
                    env={**os.environ, "LOOK_SHARED_TARGET": shared_target})
            if ns.returncode != 0:
                print(f"  {r['id']}: new_slot FAILED (fresh slot {slot}):\n"
                      f"{ns.stderr[-300:]}")
                release_claim(r["id"])
                continue
        pre = sh([sys.executable, os.path.join(ROOT, "loop", "run_packet.py"),
                  "--slot", slot, "--reset-only", "--packet", pk],
                 env={**os.environ, "LOOK_SHARED_TARGET": shared_target})
        if pre.returncode != 0:
            # The reset guard refused: this slot's worker is alive or
            # inside a cargo invocation -- the slot is not actually free.
            print(f"  {r['id']}: pre-dispatch reset REFUSED for slot "
                  f"{slot}: {(pre.stderr or pre.stdout or '').strip()[-200:]}")
            release_claim(r["id"])
            continue
        if not fresh_slot:
            ns = sh(ns_args,
                    env={**os.environ, "LOOK_SHARED_TARGET": shared_target})
            if ns.returncode != 0:
                print(f"  {r['id']}: new_slot FAILED:\n{ns.stderr[-300:]}")
                release_claim(r["id"])
                continue
        env_path = QUEUE + os.pathsep + os.environ.get("PATH", "")
        # LOOK_SHARED_TARGET (session-50 machinery, switched on 2026-09-13):
        # workers share ONE warm target tree - cargoq serializes invocations
        # so it is race-free, re-dispatches stop paying the full workspace
        # warm build (new_slot skips it when the shared tree has content),
        # and the worker's first scoped check catches up incrementally.
        # Per-attempt full compiles violate the one-verify architecture.
        rp = subprocess.run(
            [sys.executable, os.path.join(ROOT, "loop", "run_packet.py"),
             "--slot", slot, "--packet", pk],
            env={**os.environ, "PATH": env_path,
                 "CARGO_BUILD_JOBS": "2",
                 "LOOK_SHARED_TARGET": shared_target})
        if rp.returncode == 0:
            # register the dispatch in PACKETS.jsonl
            r["status"] = "RUNNING"
            acted += 1
            running_writes |= writes
            # The dispatch claim now records the live worker pid: it stays
            # the packet's owner until a terminal result, or until the pid
            # is dead and the slot provably holds no live worker.
            claim_record_worker(r["id"], slot)
        else:
            print(f"  {r['id']}: run_packet FAILED (see above)")
            release_claim(r["id"])
    if state_conn is not None:
        state_conn.close()
    print(f"dispatched {acted}; workers now ~{busy + acted}/{max_workers}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
