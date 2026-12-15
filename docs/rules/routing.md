# Routing and push

## Where a task runs
| Work | Where |
|---|---|
| by default, and all reviews | local subagents |
| Luckfox SDK build, Buildroot, CAD, test LMS | local Docker containers, via `bin/` |
| test on the board, listening, measurement, printing | the human, on a protocol returned by the task (state ⏸) |

No remote machine for now. If a board becomes remotely accessible (serial console, SSH), the
exact tool and its limits are added here through a proposal (`rules/archi.md`).

## Hardware
- Agents have no access to the physical board. A task that touches it returns a test protocol: exact
  commands, expected result, what to send back (filtered log, measurement, photo).
- The human's feedback is written in `scratch/<ID>/essai.md`; the orchestrator then relaunches
  a new agent with this file if corrections are needed.

## Push and remote repository
- The remote `origin` (github.com/raoulh/melosik) exists, but there are no pull requests
  until SQ-23: agents never push, branches stay local and are merged ff-only
  (`rules/merge.md`), and the human approves each push of `main`.
- **Every push: never without the human's approval**, except what `docs/DECISIONS.md` explicitly allows.
- An authorization given for one push does not cover the next one.
- Publishing the concept page (artifact) and any parts order: always with the human's
  approval.
