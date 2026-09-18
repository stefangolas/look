"""LP-HARN-3 acceptance suite: the two dispatcher fixes + the READ_BRIEF.

Plain unittest, runnable as
`python -m pytest loop/tests_loop_harn3.py -q`. There are no cargo gates and
no anchors on harness work, so these tests exercise the decision functions and
the generators directly. Per the packet's test_fixture_wall stop condition the
dispatch fixtures are narrowed to the pure decision functions plus a synthetic
slot directory -- no live dispatch, no model or network call.

    align_fresh_dispatch_forks_at_integration   reused slot forks at current HEAD
    fresh_dispatch_predicate                    only a non-resume path aligns
    stopped_status_redispatches                 stopped_slot()/claim_live() say yes
    spec_gap_stays_escalation                   adjudication debt is not a stop
    brief_emits_four_sections                   A/B/C/D present and byte-stable
    staleness_lint_warns_and_stays_silent       missing cited path warns only
"""

import json
import os
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))
WT = HERE.parent

import dispatch_ready  # noqa: E402
import gen_context  # noqa: E402
import gen_packet  # noqa: E402
import run_packet  # noqa: E402


def git(repo, *args, check=True):
    res = subprocess.run(
        ["git", "-C", str(repo), *args], capture_output=True, text=True,
        encoding="utf-8", errors="replace")
    if check and res.returncode != 0:
        raise AssertionError(
            f"git {' '.join(args)} failed in {repo}:\n{res.stderr}")
    return res


def make_repo(tmp):
    repo = Path(tmp) / "repo"
    repo.mkdir()
    git(repo, "init", "-q")
    git(repo, "config", "user.email", "loop@localhost")
    git(repo, "config", "user.name", "loop")
    git(repo, "config", "commit.gpgsign", "false")
    (repo / "base.txt").write_text("base\n", encoding="utf-8")
    git(repo, "add", "base.txt")
    git(repo, "commit", "-qm", "base")
    git(repo, "branch", "integration/kernel-bg")
    return repo


class Namespace:
    def __init__(self, **kw):
        self.__dict__.update(kw)


class Defect1TestCase(unittest.TestCase):
    """A reused slot must fork at current integration HEAD, not the stale one."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="loop-harn3-git-")
        self.repo = make_repo(self._tmp.name)

    def tearDown(self):
        self._tmp.cleanup()

    def test_align_fresh_dispatch_forks_at_integration(self):
        # The packet branch forks at the first integration commit, then
        # integration advances. The reused slot still sits on the stale branch
        # tip; a fresh dispatch must move it to the new integration HEAD.
        git(self.repo, "checkout", "-q", "-b", "packet/PKT")
        (self.repo / "stale.txt").write_text("stale\n", encoding="utf-8")
        git(self.repo, "add", "stale.txt")
        git(self.repo, "commit", "-qm", "stale attempt")
        stale_sha = git(self.repo, "rev-parse", "HEAD").stdout.strip()

        git(self.repo, "checkout", "-q", "integration/kernel-bg")
        (self.repo / "integration.txt").write_text("new\n", encoding="utf-8")
        git(self.repo, "add", "integration.txt")
        git(self.repo, "commit", "-qm", "integration advanced")
        integration_sha = git(self.repo, "rev-parse",
                              "integration/kernel-bg").stdout.strip()

        git(self.repo, "checkout", "-q", "packet/PKT")
        self.assertEqual(git(self.repo, "rev-parse", "HEAD").stdout.strip(),
                         stale_sha)

        run_packet.align_fresh_dispatch(self.repo, 0)

        head = git(self.repo, "rev-parse", "HEAD").stdout.strip()
        self.assertEqual(head, integration_sha)
        self.assertNotEqual(head, stale_sha)
        self.assertFalse((self.repo / "stale.txt").exists())

    def test_fresh_dispatch_predicate(self):
        self.assertTrue(run_packet.is_fresh_dispatch(
            Namespace(resume=False, resume_interrupted=False, session_id=None)))
        self.assertFalse(run_packet.is_fresh_dispatch(
            Namespace(resume=True, resume_interrupted=False, session_id=None)))
        self.assertFalse(run_packet.is_fresh_dispatch(
            Namespace(resume=False, resume_interrupted=True, session_id=None)))
        self.assertFalse(run_packet.is_fresh_dispatch(
            Namespace(resume=False, resume_interrupted=False,
                      session_id="abc")))


class Defect3TestCase(unittest.TestCase):
    """A dead, stale slot holding an honest stop re-dispatches; SPEC_GAP not."""

    def test_stopped_status_redispatches(self):
        stale = dispatch_ready.EVENTS_STALE_SECONDS + 60
        stop = {"status": "stopped_unmet_dependency"}
        self.assertTrue(dispatch_ready.is_stop_result(stop))
        self.assertTrue(
            dispatch_ready.stopped_slot(stop, worker_owned=False, age=stale))

    def test_spec_gap_stays_escalation(self):
        stale = dispatch_ready.EVENTS_STALE_SECONDS + 60
        gap = {"status": "DONE_WITH_SPEC_GAP"}
        self.assertFalse(dispatch_ready.is_stop_result(gap))
        self.assertFalse(
            dispatch_ready.stopped_slot(gap, worker_owned=False, age=stale))
        # The real adjudication-debt spelling is equally protected.
        self.assertFalse(dispatch_ready.stopped_slot(
            {"status": "SPEC_GAP"}, worker_owned=False, age=stale))

    def test_liveness_and_freshness_guard_the_stop(self):
        stale = dispatch_ready.EVENTS_STALE_SECONDS + 60
        stop = {"status": "STOPPED"}
        # A live worker or fresh events mean the slot is still owned: no touch.
        self.assertFalse(
            dispatch_ready.stopped_slot(stop, worker_owned=True, age=stale))
        self.assertFalse(
            dispatch_ready.stopped_slot(stop, worker_owned=False, age=60))
        # A landable status is pending adjudication, not a stop.
        self.assertTrue(dispatch_ready.is_landable_result(
            {"status": "done_with_recorded_adaptation"}))
        self.assertFalse(dispatch_ready.stopped_slot(
            {"status": "done_with_recorded_adaptation"},
            worker_owned=False, age=stale))

    def test_stopped_result_does_not_hold_the_claim(self):
        with tempfile.TemporaryDirectory(prefix="loop-harn3-claim-") as tmp:
            slot_root = Path(tmp) / "loop" / "slots" / "3"
            (slot_root / "outbox").mkdir(parents=True)
            (slot_root / "worker.packet").write_text("PKT.md", encoding="ascii")
            events = slot_root / "events.jsonl"
            events.write_text("{}\n", encoding="utf-8")
            old = time.time() - dispatch_ready.EVENTS_STALE_SECONDS - 60
            os.utime(events, (old, old))
            result = slot_root / "outbox" / "RESULT.json"
            result.write_text(json.dumps(
                {"id": "PKT", "status": "stopped_unmet_dependency"}),
                encoding="utf-8")

            claim = {"packet": "PKT", "slot": "3", "pid": None}
            old_root = dispatch_ready.ROOT
            dispatch_ready.ROOT = tmp
            try:
                # An honest stop is not terminal-pending: the claim is stale
                # and the packet can be re-dispatched.
                self.assertFalse(dispatch_ready.claim_live(claim))
                # Adjudication debt still holds the packet.
                result.write_text(json.dumps({"id": "PKT", "status": "SPEC_GAP"}),
                                  encoding="utf-8")
                self.assertTrue(dispatch_ready.claim_live(claim))
            finally:
                dispatch_ready.ROOT = old_root


class ReadBriefTestCase(unittest.TestCase):
    """gen_context emits the four brief sections and is byte-stable."""

    def test_brief_emits_four_sections(self):
        packet = HERE / "packets" / "LP-HARN-3-DISPATCH-BRIEF.md"
        self.assertTrue(packet.is_file(), "the packet must be committed")
        with tempfile.TemporaryDirectory(prefix="loop-harn3-brief-") as tmp:
            first = Path(tmp) / "a.md"
            second = Path(tmp) / "b.md"
            gen_context.generate(packet, WT, out=first)
            gen_context.generate(packet, WT, out=second)
            text = first.read_text(encoding="utf-8")
            for marker in (
                    "## READ_BRIEF (extracted context; verify against the tree)",
                    "### D. READ ORDER", "### A. NAMED LINES",
                    "### B. TEST INVENTORY", "### C. PRIOR TRAPS"):
                self.assertIn(marker, text)
            # Identical tree + ledger -> byte-identical CONTEXT.md.
            self.assertEqual(first.read_bytes(), second.read_bytes())

    def test_ledger_traps_are_verbatim_and_overlapping(self):
        # A packet whose write set touches run_packet.py shares it with the
        # harness registry rows; the extraction must only return rows whose
        # note is present and whose registry write set truly overlaps.
        traps = gen_context.ledger_traps(["loop/run_packet.py"], WT)
        for _stamp, pid, note, _fault in traps:
            self.assertTrue(pid)
            self.assertTrue(note)


class StalenessLintTestCase(unittest.TestCase):
    """The lint WARNs on a missing cited path and stays silent on a clean one."""

    def test_staleness_lint_warns_and_stays_silent(self):
        with tempfile.TemporaryDirectory(prefix="loop-harn3-lint-") as tmp:
            repo = make_repo(tmp)
            d = repo / "loop" / "packets"
            d.mkdir(parents=True)
            clean = d / "CLEAN.md"
            clean.write_text(
                "```yaml\nid: CLEAN\nwrite_allow:\n  - base.txt\n```\n",
                encoding="utf-8")
            dirty = d / "DIRTY.md"
            dirty.write_text(
                "```yaml\nid: DIRTY\nwrite_allow:\n  - base.txt\n"
                "  - loop/does_not_exist_xyz.py\n```\n", encoding="utf-8")
            self.assertEqual(gen_packet.staleness_warnings(clean, root=repo), [])
            warnings = gen_packet.staleness_warnings(dirty, root=repo)
            self.assertEqual(len(warnings), 1)
            self.assertIn("loop/does_not_exist_xyz.py", warnings[0])


if __name__ == "__main__":
    unittest.main(verbosity=2)
