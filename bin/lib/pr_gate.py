#!/usr/bin/env python3
"""Decisions of the verify workflow. Contract: bin/README.md, section "CI".

pr_gate.py pc-status   prints and outputs green=true when a trusted PC verified the head commit,
                       so that the heavy jobs are skipped
pr_gate.py decide      the one result the branch protection requires; exit 0 green, 1 red

Input is the environment only: GITHUB_* as set by the runner, GITHUB_TOKEN, HEAD_SHA, HEAD_REPO
and, for decide, NEEDS (toJSON(needs)). Any doubt means that the heavy jobs have to run.
"""

import json
import os
import re
import sys
import time
import urllib.error
import urllib.request

CONTEXT = "pc/verify"
HEAVY = ("verify", "lms-bench")
RED = {
    "failure": "the PC verified this commit: red",
    "error": f"the latest {CONTEXT} status is in error or was not written by a user account",
}
# The PC may tell its result just after the push that started the workflow.
WAIT_S = 120
POLL_S = 10


class Unreadable(Exception):
    """GitHub gave no usable answer."""


def fetch(url, token):
    request = urllib.request.Request(url, headers={
        "Accept": "application/vnd.github+json",
        "Authorization": f"Bearer {token}",
        "X-GitHub-Api-Version": "2022-11-28",
    })
    try:
        with urllib.request.urlopen(request, timeout=20) as reply:
            return json.load(reply)
    except (OSError, ValueError) as e:
        raise Unreadable(f"{type(e).__name__}: {e}") from e


def pc_state(env, get=fetch):
    """State of the latest PC status of HEAD_SHA: success, failure, error, pending or absent.

    error also stands for a status that no person wrote."""
    sha = env.get("HEAD_SHA", "")
    if not re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}", sha):
        return "absent"
    api = env.get("GITHUB_API_URL", "https://api.github.com")
    path = f"{api}/repos/{env['GITHUB_REPOSITORY']}"
    statuses = get(f"{path}/commits/{sha}/statuses?per_page=100", env.get("GITHUB_TOKEN", ""))
    if not isinstance(statuses, list):
        raise Unreadable("the statuses are not a list")
    # Latest first: an older green one no longer counts.
    for status in statuses:
        if status.get("context") != CONTEXT:
            continue
        if not str(status.get("url", "")).endswith(f"/statuses/{sha}"):
            return "absent"
        # A workflow token of this repository can write a status too. Taken as absent, it would
        # hide a red result of the PC behind a green CI.
        if (status.get("creator") or {}).get("type") != "User":
            return "error"
        return status.get("state", "absent")
    return "absent"


def may_use_pc(env):
    """Pull requests of this repository only: the PC does not verify the code of a fork."""
    repo = env.get("GITHUB_REPOSITORY")
    return (env.get("GITHUB_EVENT_NAME") == "pull_request"
            and bool(repo) and env.get("HEAD_REPO") == repo)


def pc_green(env, get=fetch, clock=time.monotonic, pause=time.sleep):
    """(green, reason). Waits for a status that is not there yet."""
    if not may_use_pc(env):
        return False, "not a pull request of a branch of this repository"
    deadline = clock() + WAIT_S
    while True:
        try:
            state = pc_state(env, get)
        except Unreadable as e:
            state = f"unreadable ({e})"
        if state == "success":
            return True, "the PC verified this commit: green"
        if state in RED:
            return False, RED[state]
        if clock() >= deadline:
            return False, f"no result of the PC for this commit: {state}"
        pause(POLL_S)


def decide(env, needs, get=fetch):
    """(green, reason) from the results of the other jobs and the status of the PC."""
    results = {job: (needs.get(job) or {}).get("result", "missing") for job in HEAVY}
    told = ", ".join(f"{job} {result}" for job, result in results.items())
    ran_green = all(result == "success" for result in results.values())
    if "failure" in results.values() or "missing" in results.values():
        return False, told
    if not may_use_pc(env):
        return ran_green, told
    try:
        state = pc_state(env, get)
    except Unreadable as e:
        return False, f"{told}; status of the PC unreadable ({e}): run this job again"
    if state == "success":
        return True, f"{told}; the PC verified this commit: green"
    if state in RED:
        return False, f"{told}; {RED[state]}"
    return ran_green, f"{told}; no result of the PC for this commit"


def tell(env, line):
    print(line)
    if env.get("GITHUB_STEP_SUMMARY"):
        with open(env["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as f:
            f.write(line + "\n")


def main(argv, env):
    if argv == ["pc-status"]:
        green, reason = pc_green(env)
        tell(env, reason)
        with open(env["GITHUB_OUTPUT"], "a", encoding="utf-8") as f:
            f.write(f"green={'true' if green else 'false'}\n")
        return 0
    if argv == ["decide"]:
        green, reason = decide(env, json.loads(env["NEEDS"]))
        tell(env, f"{'GREEN' if green else 'RED'}: {reason}")
        return 0 if green else 1
    print("usage: pr_gate.py pc-status|decide", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:], os.environ))
