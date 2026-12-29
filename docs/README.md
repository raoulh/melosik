# Melosik documentation

Open-source network radio alarm clock, Lyrion Music Server client, successor to the Squeezebox
Radio. For an overview, start with the concept page: [concept/index.html](concept/index.html).
To work on the project: [../CLAUDE.md](../CLAUDE.md).

## Project tracking

| File | Role |
|---|---|
| [BOARD.md](BOARD.md) | active or to-do tasks |
| [tasks/](tasks/) | one task file per task, `SQ-<n>.md` |
| [REPRISE.md](REPRISE.md) | current state on one page |
| [DECISIONS.md](DECISIONS.md) | decisions made and their reason |
| [PROPOSALS.md](PROPOSALS.md) | proposed tooling changes |
| [archive/](archive/) | finished task files |

## Hardware: [hardware/](hardware/README.md)

| File | Subject |
|---|---|
| [hardware/cpu-display.md](hardware/cpu-display.md) | Luckfox boards, CPU choice, 720×720 screen |
| [hardware/audio.md](hardware/audio.md) | amps, speaker, passive radiator |
| [hardware/power.md](hardware/power.md) | 3S UPS module, battery, rails, mains, PoE |
| [hardware/enclosure-a.md](hardware/enclosure-a.md) | enclosure A: layout, dimensions, wiring, assembly |
| [hardware/controls.md](hardware/controls.md) | rotary encoder, snooze pad, standby button, sensor |
| [hardware/bom.md](hardware/bom.md) | parts to buy, suppliers, recorded prices |

Hardware project (drawing generator, CAD, acoustics): [../hw/](../hw/README.md).

## Software: [software/](software/README.md)

| File | Subject |
|---|---|
| [software/architecture.md](software/architecture.md) | software contract: crates and their API, threads, persistent data, logging, libraries |
| [software/config.md](software/config.md) | config file and command-line options, examples |
| [software/tests.md](software/tests.md) | test levels, CI order, coverage, mutants, screenshots |
| [software/ui.md](software/ui.md) | Slint interface from the SPEC, adaptation to the screen |
| [software/lms.md](software/lms.md) | LMS controller: JSON-RPC, Cometd, SlimBrowse, player identity |
| [software/audio.md](software/audio.md) | built-in player, ALSA, amp driver, equalization |
| [software/system.md](software/system.md) | Buildroot, device tree, rootfs, RAUC update |
| [software/alarm.md](software/alarm.md) | LMS alarms and local fallback alarm |

Code: [../src/](../src/README.md).

## Interface design: [design/ui/](design/ui/SPEC.md)

- [design/ui/SPEC.md](design/ui/SPEC.md): handoff spec, authoritative for the UI.
- [design/ui/SPEC-wide.md](design/ui/SPEC-wide.md): the wide layout of landscape screens.
- [design/ui/SPEC-strip.md](design/ui/SPEC-strip.md): the layout of a strip screen, such as 1280×400.
- [design/ui/current.html](design/ui/current.html): the 60 validated screens, to open in a browser.
- [design/ui/DECISIONS.md](design/ui/DECISIONS.md) and [design/ui/BRIEF.md](design/ui/BRIEF.md): choices of the rounds and initial brief.

## Working rules: [rules/](rules/)

[tasks](rules/tasks.md) · [review](rules/review.md) · [merge](rules/merge.md) ·
[build](rules/build.md) · [routing](rules/routing.md) · [archi](rules/archi.md) ·
tools: [../bin/README.md](../bin/README.md).
