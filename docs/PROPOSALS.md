# Tooling change proposals

Rules: [rules/archi.md](rules/archi.md). One entry per proposal, the most recent on top.
Proposals applied or refused for more than a month move to `archive/proposals.md`.

## P-36 — `hw_cad` is longer than a command of a sub-agent    state: proposed
- Repository: melosik (`bin/`, `docs/rules/`)
- Revealed by: SQ-251, 2027-01-02
- Gap: `hw_cad` lasts about 45 minutes and a command of a sub-agent is capped at 10, so a
  `hw-designer` cannot bring this suite green by itself.
- Proposal: a list of its checks that can be run one by one, or the run done by the main session as
  for `bin/verify`.
- Impact: until then, someone else than the author runs the whole suite.

## P-35 — The guard refuses commands that only read    state: proposed
- Repository: claude-config (subagent hooks)
- Revealed by: SQ-249, 2027-01-02
- Gap: the guard refuses a read-only `du` or `df` whose arguments or globs reach folders named after
  mutation or coverage runs. On the same task it also refused a `grep` over a saved output and a
  script editing a contract test, neither of which runs such a tool.
- Proposal: reading commands pass, as in P-14. To study with SQ-243 or SQ-246; a security audit is
  needed.
- Impact: until then, an agent that meets such a refusal stops, even with nothing to run.

## P-34 — The build caches of closed tasks fill the disk    state: approved 2027-01-02
- Repository: melosik (`bin/`)
- Revealed by: SQ-248, 2027-01-02
- Gap: the disk was full (22 MB left of 393 GB) and a `bin/verify --report` ran 48 minutes to end
  red for want of space, with no defect of the branch. 260 GB were the build caches of four merged
  tasks, whose worktrees had been removed without them. `bin/verify` records such a red for the
  SHA like any other result (only a failed fetch of the advisory database is left out), so the
  same commit is not run again.
- Proposal: (1) the cleanup of a closed task also removes its build caches under
  `scratch/cache/target/` (the main one, the bridge one, those of the contract tests), see P-26;
  (2) `bin/verify`, and `bin/build` if simple, refuse to start under a floor of free space, with a
  message that names the largest caches without a worktree; (3) a red caused by a full disk is not
  recorded, so that the same commit can be verified again.
- Impact: `bin/` only, so the full CI.
- Decision of the human: approved on 2027-01-02. Task [SQ-249](tasks/SQ-249.md).

## P-33 — `hw_cad` stays green when it skips the checks of a maker's model    state: proposed
- Repository: melosik (`bin/`, `hw/cad/`, `docs/rules/`)
- Revealed by: SQ-248, 2027-01-02
- Gap: the comparisons with the makers' models (Luckfox, Amp4) end in an information line when the
  file is not in `hw/vendor/`, and the run stays green. These files are ignored by git: a new
  worktree does not have them, and neither does the CI, whose checkout fetches the repository only
  and whose cache is `scratch/cache`. So the CI skips these checks too (read in `verify.yml` and
  `.gitignore`, not on the log of a run).
- Proposal: the summary of `bin/test` names the skipped checks with their count, and the worktree
  rule says to copy `hw/vendor/`.
- Impact: until then, only a run on a worktree that holds the files proves these clearances.

## P-32 — The board is far over its size limit    state: proposed
- Repository: melosik (`docs/BOARD.md`, `docs/rules/tasks.md`)
- Revealed by: SQ-239, orchestrator, 2027-01-02
- Gap: `docs/BOARD.md` is 143 KB for a limit of 20 KB. The rules say that a finished task leaves the
  board and that its task file goes to `archive/tasks/`; no file takes the rows. Of the 143 KB, the
  table is 46 KB, nearly all rows waiting for the human, and "Noted follow-ups" is 97 KB.
- Proposal: move the done rows to an archive file, and the old follow-ups with them; say in the rules
  where each goes. Moving the done rows alone does not reach the limit.
- Impact: every session that reads the board pays for its size.

## P-31 — The root of the hook suite    state: approved 2027-01-02
- Repository: claude-config (hook test runner, agent rules)
- Revealed by: SQ-239, security-auditor, 2027-01-02
- Gap: the agent rules run the hook suite with `--root ~/repos/calaos`, which has no `.claude` on
  this host: the runner crashes. The auditor gave it a folder made in the task scratch.
- Proposal: the suite makes its own root, or the rule names one that always exists. The 11 failures
  of the base may have the same cause: look at them in the same task.
- Impact: the test runner and one line of the rules.
- Decision of the human: approved on 2027-01-02. Task [SQ-246](tasks/SQ-246.md).

## P-30 — Running a CI job again after a failure of GitHub    state: approved 2027-01-02
- Repository: melosik (`.claude/orchestrator_guard.json`)
- Revealed by: SQ-233, run 53215646967, orchestrator
- Gap: an internal error of GitHub Actions cut a job after 53 minutes with no check failed.
  `gh run rerun` is refused to sub-agents and is not in the list of the orchestrator.
- Proposal: the orchestrator alone may run `gh run rerun <id> --failed` on a PR of a `sq-*` branch.
- Impact: one line of the guard; about an hour of runner at each use.
- Decision of the human: approved on 2027-01-02. Task [SQ-246](tasks/SQ-246.md).

## P-29 — The values of `status` in a task file    state: approved 2027-01-02
- Repository: melosik (`docs/rules/tasks.md`)
- Revealed by: SQ-232, which used `in-review`, 2027-01-01
- Gap: the rules do not list the allowed values of `status`.
- Proposal: list them.
- Impact: one line.
- Decision of the human: approved on 2027-01-02. Task [SQ-246](tasks/SQ-246.md).

## P-28 — Merging removes the worktree before its ignored files are looked at    state: approved 2027-01-02
- Repository: melosik (`docs/rules/merge.md`, `.claude/orchestrator_guard.json`)
- Revealed by: the merges of #192, #193 and #194, 2027-01-01
- Gap: `gh pr merge --delete-branch` also removes the worktree of the branch (gh 2.108.0); ignored
  files do not stop it. Three worktrees were lost before anyone looked at them.
- Proposal: rules and guard take `gh pr merge <n> --merge` alone; remote branch and worktree are
  removed later, after a look at the ignored files. Settle `git worktree prune` with it.
- Impact: one rule, one guard line.
- Decision of the human: approved on 2027-01-02. Task [SQ-246](tasks/SQ-246.md).

## P-27 — The control run of the LMS bench fails on a loaded runner    state: proposed
- Repository: melosik (LMS bench, `docs/software/tests.md`)
- Revealed by: the CI of `main` after #192, 2027-01-01
- Gap: `two_grouped_references_read_in_sync_on_their_stamps` turned `main` red with no defect: the
  runner was too loaded on the first try and on both retries.
- Proposal: study as a task: `CONTROL_BLIND` = 8 gives up before the number of passes the test
  document says to raise; or a control too loaded ends "not measured" instead of red.
- Impact: done badly, a weaker proof of group sync; reviewer on it. Not urgent.

## P-26 — The cleanup scripts named by the orchestrator do not exist    state: approved 2027-01-02
- Repository: melosik (`bin/`, `docs/rules/merge.md`)
- Revealed by: the merges of SQ-232 and SQ-235, 2027-01-01
- Gap: `bin/cleanup-task` and `bin/cleanup-stale` are not in this repository; the rules give the
  steps by hand, which leave the build caches of the task in place (P-34).
- Proposal: write both (the first refuses while another task points to the scratch folder or while
  an ignored file exists only in the worktree), or say that the cleanup is by hand.
- Impact: two scripts and their tests, two guard lines.
- Decision of the human: approved on 2027-01-02, the cleanup stays done by hand. Task [SQ-246](tasks/SQ-246.md).

## P-25 — A stopped build leaves its container running    state: approved 2027-01-02
- Repository: melosik (`bin/build`, `bin/test`)
- Revealed by: SQ-233, 2027-01-01
- Gap: stopping a `bin/build --target cad` run leaves its container alive (P-15 covers `bin/test`).
- Proposal: both scripts stop their container when they are interrupted.
- Impact: two scripts, a test.
- Decision of the human: approved on 2027-01-02. Task [SQ-246](tasks/SQ-246.md).

## P-24 — A pull request that changes `bin/` cannot be verified by its own copy    state: approved 2027-01-02
- Repository: melosik (`.claude/orchestrator_guard.json` or `docs/rules/merge.md`)
- Revealed by: SQ-232, orchestrator, 2027-01-01
- Gap: the merge rules ask for `<worktree>/bin/verify`, which the guard refuses to the orchestrator,
  even when only `bin/README.md` changed.
- Proposal: the guard allows `.wt/<ID>-melosik/bin/verify [--report] .wt/<ID>-melosik`, same ID
  twice; or the rule leaves `bin/README.md` out.
- Impact: one guard line, read by security-auditor since it runs a script of a branch.
- Decision of the human: approved on 2027-01-02 in a reduced form, `bin/README.md` is left out of
  the rule; the guard gets no new form. Task [SQ-246](tasks/SQ-246.md).

## P-23 — The older holes of the command guard    state: approved 2027-01-01
- Repository: claude-config (sub-agent hooks)
- Revealed by: the security audit of SQ-239, 2027-01-01
- Gap: holes older than SQ-239 let a sub-agent get past a protection of the hooks.
- Proposal: one task, SQ-243, after SQ-239 is merged there.
- Impact: more refusals for the sub-agents, none for the reads; tests and security-auditor.
- Decision of the human: accepted on 2027-01-01 as a separate task.

## P-22 — Waiting for a test that a stopped agent left running    state: approved 2027-01-02
- Repository: melosik (`bin/`, `.claude/orchestrator_guard.json`)
- Revealed by: SQ-232, SQ-233 and SQ-236, 2027-01-01
- Gap: an agent ends its turn while `bin/test` still runs; neither the orchestrator nor the next
  agent may wait for it, so nothing surely wakes the session and a target can stay unrun.
- Proposal: `bin/wait-test <worktree>`, which ends with the run and prints its verdict, allowed by
  the guard.
- Impact: one small script, one guard line.
- Decision of the human: approved on 2027-01-02. Task [SQ-246](tasks/SQ-246.md).

## P-21 — The guard of the orchestrator after the renaming of the folder    state: applied 2027-01-01 1176e9f8
- Repository: melosik (`.claude/orchestrator_guard.json`)
- Revealed by: the resume of SQ-232 to SQ-236, 2027-01-01
- Gap: the guard names the memory folder of the old checkout, so the notes of the session cannot be
  read nor written; and after a move of the folder every worktree link is broken, which
  `git worktree repair` mends, a command that the guard refuses.
- Proposal: the new memory folder; `git worktree repair .wt/<task>-melosik` allowed.
- Impact: no task blocked. Done with P-20, in the same branch.
- Decision of the human: approved with the plan of the session, 2027-01-01.

## P-20 — Circuit boards checked and exported by bin/    state: applied 2027-01-01 b2723d5d
- Repository: melosik (`bin/build`, `bin/test`, `bin/lib/kicad.sh`, `docs/rules/build.md`)
- Revealed by: SQ-234 and SQ-235, 2027-01-01
- Gap: boards are ordered from files of the repository (D-68), and nothing checks that they pass the
  rules of KiCad, that the files to order follow the sources, or that they hold no private data.
  KiCad is not on the host.
- Proposal: the official KiCad images pinned by digest; `bin/build --target pcb` exports the files;
  `bin/test hw_pcb` runs ERC and DRC and compares the committed files with the sources.
- Impact: two images. `bin/test hw_pcb`, so the CI when the tree holds a board: 0.82 GB to download,
  3.5 GB once unpacked. `bin/build --target pcb`, with the 3D models: 1.45 GB to download, 7.55 GB
  once unpacked.
- Decision of the human: approved with the plan of the session, 2027-01-01.

## P-19 — A HE-AAC file in the library of the LMS bench    state: approved 2027-01-02
- Repository: melosik (`bin/lib/lms_bench.sh`, one line)
- Revealed by: SQ-223, implementer, 2026-12-31
- Gap: the bench copies a fixed list of audio fixtures into the library of its test server. The new
  HE-AAC file is not in it, so its case, already written, would not find the file.
- Proposal: add `sine-he.m4a` to that list. Nothing else changes in the bench.
- Impact: without it, a HE-AAC file served by a real LMS is not checked before each merge. SQ-223 is
  merged without this case, which is added with the line. No cost: a quarter of a second of sound.
- Decision of the human: approved on 2027-01-02. Task [SQ-246](tasks/SQ-246.md).

## P-18 — Guards of a gathered branch, and what a red run says    state: approved 2027-01-02
- Repository: melosik (`bin/verify`, `bin/lib/mut_json.py`, `.github/workflows/verify.yml`)
- Revealed by: SQ-202 to SQ-211 and SQ-215, orchestrator, 2026-12-30
- Gap:
  - `bin/verify` runs the guards of the task that names the worktree only. When one branch closes
    several tasks, the guards of the others are run by hand, with a script outside the repository.
  - When the suite is red before any guard, `mut_json.py` prints the last 3000 characters: with 40
    test programs the name of the failed test is not in them. It was lost once at GitHub (run
    52766837455), and its cause can no longer be proven.
  - The `verify` job of GitHub is stopped at 120 minutes. With five guards it took 116.
- Proposal: `bin/verify` runs the guards of every task that the branch closes, one series after the
  other; `mut_json.py` prints the names and messages of the failed tests; the guards get a GitHub
  job of their own, required by `merge-gate` like the two others.
- Impact: no task blocked. A gathered branch takes about 3 minutes more per guard on the PC. The
  third point touches the CI, so its PR goes through GitHub.
- Decision of the human: approved on 2027-01-02. Task [SQ-247](tasks/SQ-247.md).

## P-17 — A build takes the desktop session down with it    state: applied 2026-12-30
- Repository: melosik (`bin/lib/rust.sh`)
- Revealed by: the PC of the human, 2026-12-30, 06:47
- Gap: four series of guards at once filled the memory. The containers run with an
  `oom_score_adj` of 0 and the desktop programs with 200, so the kernel killed the programs of the
  human, then their session closed, and the builds went on.
- Proposal: `--oom-score-adj 500` on the Rust containers. The kernel then ends the build first.
- Impact: a build ended this way stops with code 137, which is a lack of memory and not a defect of
  the code: it is run again.
- Decision of the human: written by the human in their checkout, then "oui" to its merge,
  2026-12-30. Task SQ-214.

## P-16 — The long bench run is never tried again on a loaded host    state: applied 2026-12-29
- Repository: melosik (`bin/lib/tests.sh`, `bin/lib/bin_contract.sh`)
- Revealed by: run 52459240327 of `main` (merge of #149), orchestrator, 2026-12-29
- Gap: `sq_load_verdicts` reads the failed tests on lines `test <name> ... FAILED`. The long run
  is started with `--nocapture`, which prints the panic between the name and `FAILED`, so no
  test is found and its `[bench-load]` verdict turns the job red at once, while `tests.md`
  promises two more tries. `bin_contract` only plays logs without `--nocapture`.
- Proposal: take the names from the final list `failures:` of the log, the same in both
  outputs; one case in `bin_contract` with a log of `--nocapture`, red before the fix. The
  marker, the number of tries and the thresholds do not change.
- Impact: no task blocked. Until then a loaded GitHub runner turns `main` red, and the job
  `lms-bench` has to be run again by hand: 27 minutes without a merge.
- Decision of the human: yes, 2026-12-29. Task SQ-195.

## P-15 — Verifications disturbed by other runs and by their own leftovers    state: applied 2026-12-29
- Repository: melosik (`bin/test`, `bin/lib/mut_json.py`, `bin/lib/bin_contract.sh`,
  `bin/lib/lms_bench.sh`), claude-config (hook `subagent_sandbox`)
- Revealed by: SQ-150, SQ-184 and SQ-187, orchestrator, 2026-12-28 and 2026-12-29
- Gap: the PC runs a full verification and several tasks at once since D-58.
  - The containers of `bin/test` run on every core, those of the LMS bench in progress included, and
    `lms_bench` started by hand does not take the lock of the bench. The measures in real time then
    fail for the load: two verifications lost, about half an hour each.
  - A second verification of the same commit keeps the build of the last mutant, because the sources
    are copied with their old dates. The mutants lane then ends with "the tests fail without any
    mutant".
  - `bin_contract` stopped halfway leaves a shallow git clone that makes the next run fail.
  - A `bin/test` stopped halfway leaves its container running.
  - No way to run one test, or one test of the LMS bench: a correction of one test costs the whole
    suite, 8 minutes or 28.
- Proposal: `bin/test` stays off the cores of the bench while a verification runs, and its
  `lms_bench` takes the lock; the mutants copy gives new dates to the files it restores;
  `bin_contract` starts from a new folder; `bin/test` removes its containers when it is stopped;
  `bin/test <worktree> <name> --only <filter>` runs a part of a suite, says so in its result, and is
  never accepted by `bin/verify`.
- Impact: no task blocked. Until then two scripts of the session, outside the repository, do the
  first two points.
- Decision of the human: yes, 2026-12-29. Task SQ-195.

## P-14 — Stale instructions after D-56 and D-58, hook false positives    state: applied 2027-01-02 5e9b9919
- Repository: melosik (`CLAUDE.md`, `.claude/skills/luckfox-bsp/SKILL.md`, `bin/verify`),
  claude-config (hook `subagent_sandbox`)
- Revealed by: SQ-157, SQ-158 and SQ-160, orchestrator, 2026-12-28
- Gap: the skill `luckfox-bsp` still describes the buttons and the encoder on the Luckfox
  (`gpio-keys`, `rotary-encoder`, 3.3 kΩ pull-ups); they are on the RP2040 of the bridge (D-56).
  `CLAUDE.md` asks for "a green CI" where the rule is a green `merge-gate`, given by the PC or by
  GitHub (D-58). The hook takes a read-only command that names `bin/verify` (`git diff`, `grep`)
  for a launch and refuses it: seen in five tasks. `bin/verify` killed hard leaves its lock folder,
  and the next run says "already running".
- Proposal: bring the skill and the line of `CLAUDE.md` to the decisions; let the hook pass a
  command that only reads; `bin/verify` writes its process id in the lock and takes over a lock
  whose process is gone.
- Further false refusals, 2027-01-01:
  - the `grep` that names `bin/verify`, again (P-20);
  - read-only commands that name `scratch/verify`: beside variable assignments (reviewer of P-20), an
    `ls` of it beside `git grep` (reviewer of SQ-236), beside `git show` or through a pipe
    (embedded-reviewer of SQ-236);
  - a `grep` over `scratch/*/*.md` in the same command as `git merge`, refused as a write to that
    folder because the glob reaches it (merger of P-20);
  - an edit refused by `no_busy_wait` for a `sleep 3` inside a heredoc (SQ-236);
  - a command that writes into a document a prose which quotes the name of that folder (closing of
    P-20).
- Not a hook: `SubagentHandback` delivers one report per agent. An agent that used it to say
  "waiting" has to send its final report with `SendMessage` (SQ-236). Proposal: the agents keep it for
  the final report and say "waiting" with `SendMessage`.
- Impact: no task blocked. An agent on the board config could wire the buttons to the wrong board.
- Decision of the human: accepted on 2027-01-01, guard change in claude-config included. Task SQ-239.
- Applied: commit 5e9b9919 of claude-config, merged and pushed by the human on 2027-01-02.

## P-13 — The PC of the human verifies, GitHub accepts its result    state: approved 2026-12-27
- Repository: melosik (`bin/verify`, `.github/workflows/verify.yml`, `docs/rules/`), and the
  protection of `main` on GitHub
- Revealed by: the human, 2026-12-27: each task takes longer than the one before
- Gap: a green CI run went from 28 to about 50 minutes in a week (median of the day), 90 at worst,
  and a task needs about three, because each merge makes every other PR run again. The runner has 4
  cores; the PC has 64 and runs the same scripts, one step after the other.
- Proposal: the PC verifies the exact commit of the PR, steps in parallel, and tells GitHub;
  `main` requires one result, given by the PC or by the full CI. GitHub runs everything on `main`
  after each merge; red there stops the merges. A PR from someone else gets the full CI, as today.
  No self-hosted runner: the repository is public. The LMS bench, real time, runs before the merge
  only when the PR can change it.
- Impact: the check by a neutral machine comes after the merge instead of before. One GitHub setting
  changes.
- Decision of the human: yes, 2026-12-27. Task SQ-160.

## P-12 — The CI job is at its time limit and its cache is lost    state: applied 2026-12-25 150e58d
- Repository: melosik (`.github/workflows/verify.yml`, `bin/verify`)
- Revealed by: SQ-103, then SQ-104 and SQ-113, orchestrator, 2026-12-25
- Gap: the job is cut at 90 minutes. With the cache of `main`, a PR with its five mutants takes 84
  to 85 minutes, and two runs were cut (SQ-103, SQ-92). In the last one the tests and the LMS bench
  were green after 69 minutes: 6 to set up, 38 for the build and the default tests (`rust_test`
  alone 16), 25 for the bench; the mutants build everything again in a folder never cached.
  Since 2026-12-25 there is no cache at all: GitHub keeps 10 GB per repository, `main` saved 9.8,
  then 12.5, then 12.9 GB, and both last entries were deleted. Without a cache a PR takes 89
  minutes before its mutants (SQ-104), so a PR with mutants cannot pass, and `main` is cut before
  it saves a new cache. In a target folder of 47 GB, about 30 are the crates of the project and
  their incremental state, which a PR compiles again anyway, and each run of `main` keeps the
  files of the previous ones.
- Proposal, in this order:
  1. `timeout-minutes: 120`;
  2. a cache under 10 GB: `CARGO_INCREMENTAL=0` in the CI, and before saving, the files of the
     project's own crates deleted, so that only the dependencies and the images stay; the job
     prints the size saved and warns above 9 GB;
  3. the LMS bench (`lms_bench`, `lms_long`) in a second job beside the first one, both required for
     a merge; `bin/verify` run by hand keeps doing everything;
  4. the duration of each step in the summary.
- Impact: 1 and 2 unblock the merges. 3 saves about 25 minutes per run, minus what the second job
  needs to restore the cache and build; adding a required check is a GitHub setting.

## P-11 — `bin/verify` in CI does not know the tasks `P-<n>`    state: approved 2027-01-02
- Repository: melosik (`.github/workflows/verify.yml`, `.claude/skills/lms-client/SKILL.md`)
- Revealed by: P-5, implementer-light, 2026-12-24
- Gap: the workflow takes the task id from a branch `sq-<n>-…` only. On `sq-p5-tools` it is
  empty: a `docs/tasks/P-<n>.mut.json` would never run in CI, and its row would say "not run".
  Apart from it, the skill `lms-client` still holds lines from before the player existed ("until
  SQ-20 is merged", "SQ-1 decides", alarms "to be checked").
- Proposal: accept `sq-p<n>-…` as task `P-<n>` too; bring the stale lines of the skill to the
  merged code.
- Impact: no task blocked; agents read a skill that describes a past state.
- Decision of the human: approved on 2027-01-02. Task [SQ-246](tasks/SQ-246.md).

## P-10 — Subagent hooks: `scratch/` itself is not protected    state: proposed
- Repository: claude-config
- Revealed by: P-6, reviewer and implementer-light, hook `subagent_sandbox`, 2026-12-24
- Gap: the hook protects the results of `bin/verify` when a command names their folder or a pattern
  that covers it. A sub-agent can still remove them through the folder above, with a command that
  does not name them in a way the hook recognises. All such forms passed before P-6 too. Never seen
  in a task: a mistake would do it. The details are left to [SQ-243](tasks/SQ-243.md).
- Proposal: refuse to a subagent any deletion or move whose target is `scratch` itself, a folder
  above it, or a path under it that is not resolved (variable, `..`, glob on the first level). A
  task keeps the right to clean `scratch/<its id>/…`. One case for each form of the gap in
  `tests/run_hook_tests.py`, and what stays out of reach written under "Limits".
- Impact: `scratch/` is not in git: keys, reviews, notes and measurements of every task would be
  lost, the results of verify included.
- Its forms are taken by [SQ-243](tasks/SQ-243.md).

## P-9 — Guard removal: task files ask for it, a hook refuses it    state: applied 2026-12-24 1c762af
- Repository: melosik (`docs/rules/tasks.md`), claude-config if the hook changes
- Revealed by: SQ-82 and SQ-81, implementers, hook `subagent_sandbox`, 2026-12-23
- Gap: SQ-79 and SQ-81 ask the implementer to remove each guard once and see its test fail. The
  hook keeps such runs for `bin/verify`, started by the orchestrator, and refused one in SQ-82.
  `bin/verify` only runs them with `mutation: true`, which also runs cargo-mutants on every
  changed line: too long for a large task.
- Proposal: `bin/verify` runs `docs/tasks/<ID>.mut.json` whenever the file exists, and
  cargo-mutants only with `mutation: true`. The reviewer writes the file, five guards at most.
  Task files stop asking the implementer for it.
- Impact: until then these proofs are not done, and the PR says so.

## P-8 — `hw-designer` is compacted after 50 000 tokens of work    state: applied 2026-12-24 3dfb47a
- Repository: melosik
- Revealed by: SQ-10, two hw-designer runs, 2026-12-22
- Gap: `.claude/agents/hw-designer.md` sets `autoCompactWindow: 120000`. The agent starts at
  about 38 000 tokens and is compacted at about 87 000: about 50 000 are left to work. Two
  runs stopped for it, one without a line of code.
- Proposal: 150000, as `implementer`. Lots and briefs stay narrow anyway.
- Impact: the CAD lots of SQ-10 cost one agent each, some of them two.

## P-7 — Skill `enclosure-cad`: old export folder and names    state: applied 2026-12-24 3dfb47a
- Repository: melosik
- Revealed by: SQ-10, 2026-12-22
- Gap: `.claude/skills/enclosure-cad/SKILL.md` still gives `hw/cao/build/` and French STL
  names (`a-coque-avant`, `a-tiroir`, `a-fond-chambre`), and says that no CAD tool is chosen.
- Proposal: `hw/cad/build/`, the English names of `hw/cad/parts.py`, build123d in the image of
  SQ-10. With it, one line of the skill `lms-client`: the knob sends an absolute volume since
  SQ-107, no longer `+N` / `-N`.
- Impact: every hardware agent reads two paths that do not exist.

## P-6 — Subagent hooks: writes and listings still refused    state: applied 2026-12-24 ec8846d
- Repository: claude-config
- Revealed by: SQ-72 and SQ-73, implementer, hooks `no_busy_wait` and `subagent_sandbox`,
  2026-12-22
- Gap: five of the seven refusals of these two tasks hit harmless commands: a `python3 -`
  heredoc editing a Rust test, a `cat > notes.md` heredoc, two `ls scratch/*` whose glob
  covers `scratch/verify`, and a `grep` naming `bin/verify`. P-2 covered part of these cases.
- Proposal: the five commands, kept in `scratch/P-6/refused.json`, become cases of
  `tests/run_hook_tests.py`; the two hooks let them through; the two other refusals (real
  waits) stay refused, as cases too.
- Impact: no task blocked; each false refusal costs an agent a few turns.

## P-5 — `lms_ctl`: the "private copy" check reads the process once    state: applied 2026-12-24 c833558
- Repository: melosik
- Revealed by: SQ-73, CI run 51039548494 on edb3cfb, 2026-12-22; again the same day, run
  51063907255 on cb51d02, a branch without code; then SQ-81, SQ-107 (run 51404935644, first
  attempt) and SQ-97 (run 51408489501, first attempt), 2026-12-23
- Gap: `bin/lib/test_lms_bench.sh:139` reads `/proc/<pid>/cmdline` once, right after `up`.
  It failed five times on the 2-core runner on branches that do not touch `bin/`; six local
  repeats pass. Cause not proven: the failure prints neither the command line read nor which
  half of the check failed.
- Proposal: read again for up to 5 s, split the check in two (command line, identical copy)
  and print the command line on failure; the check stays red when the loop runs the original.
  With it, a small one in `bin/`: `WT=$(sq_worktree …)` in `bin/test`, `bin/build` and
  `bin/verify` goes on with an empty worktree when the argument is not a folder (seen with
  `--help`); stop there.
- Impact: a false red costs a CI run, about an hour, and holds the merges behind it.

## P-4 — `bin/test` replays the acoustic model    state: applied 2026-12-24 1c762af
- Repository: melosik
- Revealed by: SQ-11, orchestrator, 2026-12-22
- Gap: `bin/test` runs `plan.py --check` but has no step for the other checks of `hw/`; the
  task asks that the acoustic model be replayed there.
- Proposal: one step `hw_acoustics` in `bin/lib/tests.sh`, next to `hw_plan`, running the
  `--check` of the script in `hw/acoustics/` (standard library only), in the default list;
  one line in `bin/README.md`.
- Impact: SQ-11 can merge without it; the check would then only run by hand.

## P-3 — `check_slint.py` reads a ternary offset as a width    state: applied 2026-12-20 3d1d8c2
- Repository: melosik
- Revealed by: SQ-59, implementer, `bin/lib/check_slint.py`, 2026-12-20
- Gap: the `SIZE` pattern (line 28) only refuses a word character or a dash before
  `width`, so in `x: page == now-playing ? -parent.width : 0;` it reads `width : 0` as a
  zero width and fails `ui_slint`; the implementer kept the other order of the ternary.
- Proposal: refuse a dot before the property name too (`(?<![\w.-])`, as `ASSIGN` does);
  one case in `bin/lib/test_check_slint.py`.
- Impact: no task blocked; a false red on a valid binding costs a workaround.

## P-2 — Subagent hooks: false positives on edit scripts and reads    state: applied 2026-12-20 af1095d
- Repository: claude-config
- Revealed by: SQ-52 and SQ-53, implementer-light and embedded-reviewer, hooks
  `no_busy_wait` and `subagent_sandbox`, 2026-12-19
- Gap: `no_busy_wait` reads the heredoc body of `python3 -` as shell and refuses it when the
  edited text holds `while` or `until` and `sleep`; `subagent_sandbox` refuses a read-only
  `grep` of `bin/test` and `bin/verify` because a word such as `verify` is in its arguments;
  it also refuses a `git commit -m` whose message cites a `scratch/verify/…` path or names
  coverage or mutation tools, and an inline Python script holding the word `verify` (SQ-55).
  Agents lose turns and switch to Edit, Write and `git commit -F`.
- Proposal: `hooks/no_busy_wait.py`: a heredoc fed to a non-shell interpreter (python, perl,
  node) is checked for that language's waiting loop (`while …:` with `time.sleep(`), not for
  shell keywords; `hooks/subagent_sandbox.py`: the heavy words count in command position
  (`bin/verify`, `cargo llvm-cov`, `cargo mutants`), not as arguments of a reader (grep, rg,
  cat, sed -n, git grep) nor inside a quoted commit message or heredoc body; one case for
  each in `tests/run_hook_tests.py`.
- Impact: no task blocked; each false positive costs an agent a few turns and a workaround.

## P-1 — Where UI captures go                       state: applied 2026-12-19 f2257f2
- Repository: melosik
- Revealed by: SQ-7, implementer, 2026-12-19
- Gap: `bin/README.md` says nothing about where screenshots land, nor how ui-reviewer finds
  them for a commit; `docs/software/tests.md` speaks of committed reference captures.
- Proposal: `bin/test` step `ui_captures` writes the PNGs to
  `scratch/cache/target/<worktree>/captures/` (in place in SQ-7); `bin/verify` copies that
  folder into `captures/` of its output folder for the SHA and lists it in `summary.md`, so
  ui-reviewer reads them by SHA. Reference captures stay uncommitted until a pixel
  comparison with a tolerance is decided; `docs/software/tests.md` "Screenshots" says so.
- Impact: ui-reviewer of SQ-7 needs a stable path; a few MB per run of `bin/verify`.
