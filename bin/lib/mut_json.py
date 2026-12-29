"""Runs the mutants of <ID>.mut.json, in docs/tasks/ or docs/archive/tasks/
(format: docs/rules/tasks.md).

usage: mut_json.py <worktree> <task-id> <mirror>

Each mutant is applied to a copy of src/app in <mirror>, never to the worktree, then its
expected tests run in the Rust container. Exit 0 when every mutant is killed.

A mutant can make a test wait forever: the tests run under `timeout` inside the container, so
that cargo and the container stop with it, and a mutant past its bound counts as killed.
"""

import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

LIB = Path(__file__).resolve().parent
RESULT = re.compile(r"^test result: \w+\. (\d+) passed; (\d+) failed", re.M)


# Seconds the tests of one mutant may run, the build excluded; the run without a mutant gets
# the longer bound. SQ_MUT_TIMEOUT lowers it for the bin_contract fixture.
MUTANT_TIMEOUT = int(os.environ.get("SQ_MUT_TIMEOUT", "180"))
BASELINE_TIMEOUT = 900
TIMED_OUT = (124, 137)
# The build runs unbounded, then `timeout` replaces the shell as the container's main process:
# on expiry it kills cargo and the test binaries, and the container ends.
IN_CONTAINER = ('cargo test --workspace --locked --no-run && exec timeout --kill-after=10 "$0" '
                'cargo test --workspace --locked --no-fail-fast -- "$@"')


def cargo_test(mirror: Path, filters: list[str], bound: int) -> tuple[int, str]:
    script = '. "$0/common.sh"; . "$0/rust.sh"; sq_rust "$@"'
    cmd = ["bash", "-c", script, str(LIB), str(mirror),
           "bash", "-c", IN_CONTAINER, str(bound), *filters]
    proc = subprocess.run(cmd, capture_output=True, text=True)
    return proc.returncode, proc.stdout + proc.stderr


def outcome(rc: int, out: str) -> str:
    counts = [(int(p), int(f)) for p, f in RESULT.findall(out)]
    ran = sum(p + f for p, f in counts)
    if any(f for _, f in counts):
        return "killed"
    if rc in TIMED_OUT:
        return "killed (timeout)"
    if rc != 0:
        return "error: does not compile or the tests could not run"
    if ran == 0:
        return "error: no expected test found"
    return "SURVIVED"


def mirror_tree(wt: Path, mirror: Path) -> None:
    app = mirror / "src" / "app"
    if app.exists():
        shutil.rmtree(app)
    # Not the default copy2: with the dates of the worktree, cargo finds the build of the last
    # mutant newer than the sources and keeps it.
    shutil.copytree(wt / "src" / "app", app, copy_function=shutil.copy,
                    ignore=shutil.ignore_patterns("target", "mutants.out*"))
    (mirror / "src" / "container").mkdir(parents=True, exist_ok=True)
    shutil.copy2(wt / "src" / "container" / "Dockerfile",
                 mirror / "src" / "container" / "Dockerfile")


def main() -> int:
    wt, task, mirror = Path(sys.argv[1]), sys.argv[2], Path(sys.argv[3])
    name = f"{task}.mut.json"
    paths = [wt / "docs" / folder / name for folder in ("tasks", "archive/tasks")]
    spec_path = next((p for p in paths if p.is_file()), None)
    if spec_path is None:
        print(f"summary: mut.json: error, {name} missing")
        return 1
    try:
        mutants = json.loads(spec_path.read_text(encoding="utf-8"))["mutants"]
    except (ValueError, KeyError, TypeError) as e:
        print(f"summary: mut.json: error, {name} is not a mutant list ({type(e).__name__})")
        return 1
    # "0/0 killed" would pass without proving anything.
    if not isinstance(mutants, list) or not mutants:
        print(f"summary: mut.json: error, no mutant in {name}")
        return 1
    mirror_tree(wt, mirror)

    rc, out = cargo_test(mirror, [], BASELINE_TIMEOUT)
    if rc != 0:
        print(out[-3000:])
        why = f"time out after {BASELINE_TIMEOUT} s" if rc in TIMED_OUT else "fail"
        print(f"summary: mut.json: error, the tests {why} without any mutant")
        return 1

    results = []
    for m in mutants:
        rel = m["file"]
        if not rel.startswith("src/app/"):
            results.append((m["id"], f"error: {rel} is outside src/app/"))
            continue
        path = mirror / rel
        text = path.read_text(encoding="utf-8") if path.is_file() else ""
        found = text.count(m["old"])
        if found != 1:
            results.append((m["id"], f"error: mutant not found ('old' appears {found} times)"))
            continue
        path.write_text(text.replace(m["old"], m["new"]), encoding="utf-8")
        try:
            rc, out = cargo_test(mirror, m["expect"], MUTANT_TIMEOUT)
        finally:
            path.write_text(text, encoding="utf-8")
        results.append((m["id"], outcome(rc, out)))

    for mid, res in results:
        print(f"{mid}: {res}")
    killed = sum(res.startswith("killed") for _, res in results)
    timed_out = sum(res == "killed (timeout)" for _, res in results)
    survived = sum(res == "SURVIVED" for _, res in results)
    errors = len(results) - killed - survived
    print(f"summary: mut.json: {killed}/{len(results)} killed ({timed_out} by timeout), "
          f"{survived} survived, {errors} in error")
    return 0 if killed == len(results) else 1


if __name__ == "__main__":
    sys.exit(main())
