#!/usr/bin/env python3
"""Tests of pr_gate.py on recorded shapes of the GitHub answers. Offline."""

import json
import os
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import pr_gate  # noqa: E402

SHA = "a" * 64
OTHER = "b" * 64
REPO = "someone/thing"


def env(**changes):
    base = {"GITHUB_EVENT_NAME": "pull_request", "GITHUB_REPOSITORY": REPO, "HEAD_REPO": REPO,
            "HEAD_SHA": SHA, "GITHUB_API_URL": "https://api.invalid", "GITHUB_TOKEN": "t"}
    return {**base, **changes}


def status(state, sha=SHA, context="pc/verify", kind="User"):
    return {"state": state, "context": context, "creator": kind and {"type": kind},
            "url": f"https://api.invalid/repos/{REPO}/statuses/{sha}"}


def answers(*lists):
    """One answer per call, the last one repeated; an exception is raised."""
    calls = []

    def get(url, _token):
        reply = lists[min(len(calls), len(lists) - 1)]
        calls.append(url)
        if isinstance(reply, Exception):
            raise reply
        return reply
    get.calls = calls
    return get


def never(*_):
    raise AssertionError("GitHub was asked")


class Clock:
    def __init__(self):
        self.now = 0

    def __call__(self):
        return self.now

    def pause(self, seconds):
        self.now += seconds


def needs(verify="success", bench="success"):
    return {"pc-status": {"result": "success"}, "verify": {"result": verify},
            "lms-bench": {"result": bench}}


class PcStatus(unittest.TestCase):
    def green(self, e, get):
        self.clock = Clock()
        return pr_gate.pc_green(e, get, self.clock, self.clock.pause)[0]

    def test_green(self):
        get = answers([status("success")])
        self.assertTrue(self.green(env(), get))
        self.assertEqual(self.clock.now, 0)
        self.assertEqual(get.calls,
                         [f"https://api.invalid/repos/{REPO}/commits/{SHA}/statuses?per_page=100"])

    def test_red_is_known_at_once(self):
        for told in (status("failure"), status("error"), status("success", kind="Bot")):
            self.assertFalse(self.green(env(), answers([told])))
            self.assertEqual(self.clock.now, 0)

    def test_absent_is_waited_for_then_given_up(self):
        self.assertFalse(self.green(env(), answers([])))
        self.assertEqual(self.clock.now, pr_gate.WAIT_S)

    def test_told_just_after_the_push(self):
        self.assertTrue(self.green(env(), answers([], [], [status("success")])))
        self.assertEqual(self.clock.now, 2 * pr_gate.POLL_S)

    def test_a_failed_answer_is_asked_again(self):
        get = answers(pr_gate.Unreadable("HTTP 502"), [status("success")])
        self.assertTrue(self.green(env(), get))

    def test_unreadable_to_the_end(self):
        self.assertFalse(self.green(env(), answers(pr_gate.Unreadable("HTTP 502"))))

    def test_fork_neither_waits_nor_asks(self):
        for head in ("stranger/thing", "", None):
            self.assertFalse(self.green(env(HEAD_REPO=head), never))
            self.assertEqual(self.clock.now, 0)

    def test_push_neither_waits_nor_asks(self):
        self.assertFalse(self.green(env(GITHUB_EVENT_NAME="push"), never))


class State(unittest.TestCase):
    def state(self, *statuses, **changes):
        return pr_gate.pc_state(env(**changes), answers(list(statuses)))

    def test_latest_one_counts(self):
        self.assertEqual(self.state(status("failure"), status("success")), "failure")
        self.assertEqual(self.state(status("success"), status("failure")), "success")

    def test_other_sha(self):
        self.assertEqual(self.state(status("success", sha=OTHER)), "absent")

    def test_other_context(self):
        self.assertEqual(self.state(status("success", context="verify")), "absent")
        self.assertEqual(
            self.state(status("failure", context="x"), status("success")), "success")

    def test_only_a_person(self):
        for kind in ("Bot", "Organization", None):
            for state in ("success", "failure", "pending"):
                self.assertEqual(self.state(status(state, kind=kind)), "error")

    def test_a_refused_one_does_not_uncover_an_older_one(self):
        self.assertEqual(self.state(status("failure", kind="Bot"), status("success")), "error")

    def test_no_usable_sha(self):
        for sha in ("", "main", SHA[:12], f"{SHA}/../x"):
            self.assertEqual(pr_gate.pc_state(env(HEAD_SHA=sha), never), "absent")

    def test_not_a_list(self):
        with self.assertRaises(pr_gate.Unreadable):
            pr_gate.pc_state(env(), answers({"message": "Not Found"}))


class Decide(unittest.TestCase):
    def green(self, jobs, *statuses, **changes):
        return pr_gate.decide(env(**changes), jobs, answers(list(statuses)))[0]

    def test_full_ci(self):
        self.assertTrue(self.green(needs()))

    def test_skipped_for_a_green_pc(self):
        self.assertTrue(self.green(needs("skipped", "skipped"), status("success")))

    def test_cancelled_after_a_late_green_pc(self):
        self.assertTrue(self.green(needs("cancelled", "skipped"), status("success")))

    def test_not_run_without_the_pc(self):
        for result in ("skipped", "cancelled", "failure"):
            self.assertFalse(self.green(needs(verify=result)), result)
            self.assertFalse(self.green(needs(bench=result)), result)
            self.assertFalse(self.green(needs(result, result)), result)

    def test_not_run_and_the_pc_result_is_not_usable(self):
        skipped = needs("skipped", "skipped")
        for bad in (status("success", sha=OTHER), status("pending"), status("failure"),
                    status("error"), status("success", kind="Bot"),
                    status("success", context="verify")):
            self.assertFalse(self.green(skipped, bad), bad)

    def test_a_failure_wins_over_a_green_pc(self):
        self.assertFalse(self.green(needs(verify="failure"), status("success")))
        self.assertFalse(self.green(needs(bench="failure"), status("success")))

    def test_a_red_pc_wins_over_a_green_ci(self):
        self.assertFalse(self.green(needs(), status("failure")))

    def test_a_workflow_cannot_cover_a_red_pc(self):
        for state in ("success", "pending"):
            covered = (status(state, kind="Bot"), status("failure"))
            green, reason = pr_gate.decide(env(), needs(), answers(list(covered)))
            self.assertFalse(green)
            self.assertIn("not written by a user account", reason)

    def test_fork(self):
        fork = env(HEAD_REPO="stranger/thing")
        self.assertTrue(pr_gate.decide(fork, needs(), never)[0])
        for result in ("skipped", "cancelled", "failure"):
            self.assertFalse(pr_gate.decide(fork, needs(result, result), never)[0], result)

    def test_push(self):
        push = env(GITHUB_EVENT_NAME="push", HEAD_REPO="")
        self.assertTrue(pr_gate.decide(push, needs(), never)[0])
        self.assertFalse(pr_gate.decide(push, needs("skipped", "skipped"), never)[0])

    def test_a_job_missing_from_the_workflow(self):
        jobs = needs()
        del jobs["lms-bench"]
        self.assertFalse(self.green(jobs, status("success")))

    def test_unreadable_status(self):
        get = answers(pr_gate.Unreadable("HTTP 502"))
        self.assertFalse(pr_gate.decide(env(), needs("skipped", "skipped"), get)[0])


class Main(unittest.TestCase):
    """Without a request: a push, whose decision needs no status."""

    def run_main(self, argv, **changes):
        with tempfile.TemporaryDirectory() as d:
            e = env(GITHUB_EVENT_NAME="push", GITHUB_OUTPUT=f"{d}/out", **changes)
            rc = pr_gate.main(argv, e)
            out = open(f"{d}/out", encoding="utf-8").read() if os.path.exists(f"{d}/out") else ""
        return rc, out

    def test_output(self):
        self.assertEqual(self.run_main(["pc-status"]), (0, "green=false\n"))

    def test_exit_codes(self):
        self.assertEqual(self.run_main(["decide"], NEEDS=json.dumps(needs()))[0], 0)
        self.assertEqual(self.run_main(["decide"], NEEDS=json.dumps(needs("skipped")))[0], 1)
        self.assertEqual(self.run_main(["other"])[0], 2)


class Workflow(unittest.TestCase):
    """What the gate relies on in the workflow."""

    def setUp(self):
        path = os.path.join(os.path.dirname(os.path.abspath(__file__)),
                            "../../.github/workflows/verify.yml")
        with open(path, encoding="utf-8") as f:
            self.text = f.read()

    def test_a_merge_does_not_cancel_the_waiting_run_of_another(self):
        groups = [line.strip() for line in self.text.splitlines()
                  if line.strip().startswith("group:")]
        self.assertEqual(
            groups, ["group: verify-${{ github.event.pull_request.number || github.sha }}"])
        self.assertIn(
            "\n  cancel-in-progress: ${{ github.event_name == 'pull_request' }}\n", self.text)

    def test_jobs(self):
        text = self.text
        for job in (*pr_gate.HEAVY, "pc-status", "merge-gate"):
            self.assertIn(f"\n  {job}:\n", text)
            self.assertNotEqual(job, pr_gate.CONTEXT)
        self.assertIn(f"needs: [pc-status, {', '.join(pr_gate.HEAVY)}]", text)
        self.assertNotIn(": write", text)


if __name__ == "__main__":
    unittest.main()
