# Tooling change proposals

Rules: [rules/archi.md](rules/archi.md). One entry per proposal, the most recent on top.
Proposals applied or refused for more than a month move to `archive/proposals.md`.

## P-1 — Where UI captures go                       state: proposed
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
