"""Runs the mutants of docs/tasks/<ID>.mut.json (format: docs/rules/tasks.md).

usage: mut_json.py <worktree> <task-id> <mirror>

Each mutant is applied to a copy of src/app in <mirror>, never to the worktree, then its
expected tests run in the Rust container. Exit 0 when every mutant is killed.
"""

import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

LIB = Path(__file__).resolve().parent
RESULT = re.compile(r"^test result: \w+\. (\d+) passed; (\d+) failed", re.M)


def cargo_test(mirror: Path, filters: list[str]) -> tuple[int, str]:
    script = '. "$0/common.sh"; . "$0/rust.sh"; sq_rust "$@"'
    cmd = ["bash", "-c", script, str(LIB), str(mirror),
           "cargo", "test", "--workspace", "--locked", "--no-fail-fast", "--", *filters]
    proc = subprocess.run(cmd, capture_output=True, text=True)
    return proc.returncode, proc.stdout + proc.stderr


def outcome(rc: int, out: str) -> str:
    counts = [(int(p), int(f)) for p, f in RESULT.findall(out)]
    ran = sum(p + f for p, f in counts)
    if any(f for _, f in counts):
        return "killed"
    if rc != 0:
        return "error: does not compile or the tests could not run"
    if ran == 0:
        return "error: no expected test found"
    return "SURVIVED"


def mirror_tree(wt: Path, mirror: Path) -> None:
    app = mirror / "src" / "app"
    if app.exists():
        shutil.rmtree(app)
    shutil.copytree(wt / "src" / "app", app,
                    ignore=shutil.ignore_patterns("target", "mutants.out*"))
    (mirror / "src" / "container").mkdir(parents=True, exist_ok=True)
    shutil.copy2(wt / "src" / "container" / "Dockerfile",
                 mirror / "src" / "container" / "Dockerfile")


def main() -> int:
    wt, task, mirror = Path(sys.argv[1]), sys.argv[2], Path(sys.argv[3])
    spec_path = wt / "docs" / "tasks" / f"{task}.mut.json"
    if not spec_path.is_file():
        print(f"summary: mut.json: error, {spec_path.name} missing")
        return 1
    mutants = json.loads(spec_path.read_text(encoding="utf-8"))["mutants"]
    mirror_tree(wt, mirror)

    rc, out = cargo_test(mirror, [])
    if rc != 0:
        print(out[-3000:])
        print("summary: mut.json: error, the tests fail without any mutant")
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
            rc, out = cargo_test(mirror, m["expect"])
        finally:
            path.write_text(text, encoding="utf-8")
        results.append((m["id"], outcome(rc, out)))

    for mid, res in results:
        print(f"{mid}: {res}")
    killed = sum(res == "killed" for _, res in results)
    survived = sum(res == "SURVIVED" for _, res in results)
    errors = len(results) - killed - survived
    print(f"summary: mut.json: {killed}/{len(results)} killed, {survived} survived, {errors} in error")
    return 0 if killed == len(results) else 1


if __name__ == "__main__":
    sys.exit(main())
