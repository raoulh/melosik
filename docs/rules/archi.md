# Evolving the tooling

The project tooling (`docs/rules/`, `bin/`, `.claude/`, `CLAUDE.md`, task file format) and
claude-config (global agents and skills, hooks) evolve with the tasks. Every change is
**proposed automatically** and **approved by the human**; no agent works around a gap.

## How a gap comes up
1. An agent does not find the tool, rule or skill it needs, or a rule contradicts it: it
   raises `[outillage]` in POINTS REMONTÉS, without a homemade script or detour, and returns
   `blocked` if it cannot continue.
2. A hook refuses a legitimate action: the agent returns `blocked` with the hook message.
3. The orchestrator itself notices a gap (unsuitable agent, step repeated by hand, task file
   too big for lack of a split rule…).

## What the orchestrator does
It adds an entry to `docs/PROPOSALS.md`, before moving on:

```
## P-<n> — <short title>                       state: proposed
- Repository: melosik | claude-config
- Revealed by: <task>, <agent or hook>, <date>
- Gap: <what is missing or contradictory, 2 lines>
- Proposal: <file(s) to create or modify, content in 3-5 lines>
- Impact: <blocked tasks, risk, cost>
```

Then it presents the pending proposals to the human: immediately if a task is blocked,
otherwise at each milestone (merge, end of a series, resume). It never modifies
`docs/rules/`, `bin/`, `.claude/`, `CLAUDE.md` or claude-config itself: the hook refuses.

## After the decision
- **Approved**: state `approved <date>`; a task file `docs/tasks/P-<n>.md` and a line in the
  board; implementer-light (or implementer) in `.wt/P-<n>-melosik` (or a claude-config
  worktree); reviewer; merge. State `applied <date> <sha>`.
- **Refused**: state `refused <date>: <reason>`; the blocked task is replanned another way.
- A task waiting for a proposal is `🧑` in the board, with the number P-<n>.

## What is not a proposal
A fix to a task file, the board, REPRISE or DECISIONS: the orchestrator writes them itself,
it is its state.
