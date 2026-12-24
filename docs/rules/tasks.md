# Tasks: task file format and splitting

## Where task files live

- `docs/BOARD.md`: one line per active or to-do task, under 20 KB. A finished task leaves the
  board and its task file goes to `docs/archive/tasks/`.
- `docs/tasks/<ID>.md`: the task file, self-contained, 2 to 3 pages at most. ID `SQ-<n>`, or
  `P-<n>` for a tooling change (`rules/archi.md`).
- `docs/tasks/<ID>.mut.json`: the hand-written mutants (see "Mutants" below).
- `scratch/<ID>/`: temporary files of the task (review pack, diff, review, notes). Never
  versioned.
- Worktree: `.wt/<ID>-melosik`, branch `sq-<n>-<word>`, starting from `main`.

## Board line

```
| ID | Task | Branch / PR | Depends on | Agent (model) | Review | State | Next action |
```

States: `📋` to do · `🔨` in progress · `⏳` verify running · `👀` in review ·
`🔧` fixes · `✅` merged (the line leaves the board) · `🧑` needs-human · `💤` postponed ·
`⏸` waiting for an external event (board test, parts received).

## Task file `tasks/<ID>.md`

```markdown
---
id: SQ-1
feature: prototype-a
repos: [melosik]
branch: sq-1-<word>
base: main
depends: []
agent: implementer            # implementer | implementer-light | hw-designer | ui-designer | human
model: opus                   # only if different from the agent's default model
complexity: high              # low | medium | high
review: [reviewer]            # + embedded-reviewer, ui-reviewer, security-auditor, hw-reviewer
skills: [luckfox-bsp]
mutation: false
status: todo
---

# <ID> — <title>

## Context
Why this task, in 5 to 10 lines. No history.

## Contract
The exact excerpt of the spec or doc that is needed, with a link to the full section
(`docs/software/lms.md#…`, `docs/design/ui/SPEC.md`). Never the full copy.

## Work
Numbered list, files or modules involved.

## Out of scope
What the agent does not touch, even if it sees it.

## Done criteria
Verifiable: named tests, observable behavior, doc updated. If the task touches the board:
first what the agent proves (build, host tests), then the on-board test protocol that the
human runs (the task goes to ⏸ until the human reports back).

## Expected tests
The tests to write, and the `bin/test` command that runs them.

## Invariants to protect        (when the task has guards worth proving)
The properties taken from the spec that a mutant must break. The implementer does not
translate them into mutants: that is the role of the reviewer or test-engineer, after the
implementation. A task file never asks the implementer to remove a guard to see its test
fail: it names the guard here instead.

## References
Links to the full sections of docs/, hw/ and src/.
```

## Mutants `tasks/<ID>.mut.json`

Written after the implementation, never by the implementer: by test-engineer before the review
with `mutation: true`, otherwise by the reviewer, five guards at most. Run by `bin/verify`
whenever the file exists, also once archived in `docs/archive/tasks/` (see `bin/README.md`).
The list is never empty.

```json
{
  "task": "SQ-6",
  "repo": "melosik",
  "mutants": [
    {
      "id": "M01",
      "file": "src/app/lms/cometd.rs",
      "old": "if attempt < MAX_BACKOFF {",
      "new": "if false {",
      "why": "Cometd reconnection resumes after a server outage",
      "expect": ["cometd_reconnect"]
    }
  ]
}
```

- `old` must appear exactly once in `file`, otherwise the mutant is in error
  ("mutant not found", red in summary.md). It is never ignored.
- `expect`: the tests run for this mutant; it is killed if at least one fails.

## Size

A task takes about 100 agent turns at most. Beyond that, it must be split. An agent that
returns `blocked` because the task is too big proposes a split. The orchestrator writes it
into the board instead of relaunching the same agent with more turns.

## Hardware and software

- A "contract" task (doc only) goes before the tasks that code against it.
- Two parallel tasks do not modify the same files. Hot spots:
  `docs/concept/index.html` (text, budget, drawing sheets), `docs/hardware/bom.md`,
  `hw/enclosure-a/plan.py`. If unavoidable, a dependency serializes them.
- A human task (order, measurement, on-board test, decision) has its task file like the
  others, `agent: human`, state `🧑`; the orchestrator presents it to the human instead of
  launching it.
- Never a branch starting from another unmerged branch.

## Splitting prompt

To use once a plan is validated:

```
Split the plan <docs/…> into tasks for docs/tasks/, following docs/rules/tasks.md.

- Start with the "contract" tasks, then code and hardware, then integration.
- Each task file is self-contained (2 to 3 pages): the excerpt of the plan and of the
  contract that is needed, with a link to the full sections. Never a full copy.
- For each task: agent, model if different, branch, dependencies, complexity,
  reviewers, skills, mutation: true if the task protects an invariant (and list them).
- Aim for at most ~100 agent turns per task; split beyond that.
- Two parallel tasks do not modify the same files.
- Write the task files in docs/tasks/, add one line per task to docs/BOARD.md, and return
  the list of tasks with their dependencies (15 lines max).
```
