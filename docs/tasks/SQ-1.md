---
id: SQ-1
feature: prototype-a
repos: [melosik]
branch: sq-1-software-contract
base: main
depends: []
agent: implementer
complexity: high
review: [reviewer]
skills: [rust-app, slint-ui, lms-client, luckfox-bsp]
mutation: false
status: todo
---

# SQ-1 — Software contract: crates, config, adaptable UI, tests

## Context
There is no code yet. The human has set five requirements (D-14 to D-18):

- the app is written in Rust;
- it runs on any Linux, with board-specific details coming from the config;
- the UI adapts to the screen size;
- the app replaces squeezelite and Jive;
- all code is tested in CI.

All code tasks need the same split, the same boundaries and the same test strategy before the
first line is written. These are the build chain, the player, the LMS client, the hardware
layer, the UI and the alarm. The contract must hold on the Pico Ultra W (RV1106G3, one A7
core, 256 MB), on the Lyra Ultra W (RK3506B, three cores, 512 MB) and on a Linux development
machine.

## Contract
- Requirements: `../DECISIONS.md`, D-14 to D-18.
- Proposed structure and open questions: `../software/architecture.md`, which this task
  turns into a contract.
- Rendering rules without a GPU: `../design/ui/SPEC.md`, section 5.

## Work
1. Rewrite `docs/software/architecture.md` as a contract. Each item of the section "To be
   decided in SQ-1" gets a choice and its reason in one line. The document fixes:
   - the crates, their allowed dependencies (a graph without cycles, the logic depending on
     no adapter) and the public API of each, as signatures or messages;
   - the thread model: UI thread, network runtime, audio thread, cover art thread, and the
     channels between them;
   - the player / controller boundary, and how the audio output is shared with the local
     alarm sound;
   - persistent data: settings, local alarms, player identity, cover art cache. For each,
     the format, the location on the board and on a desktop, and safe writing in case of
     power loss;
   - logging and measurements: boot time, frames per second, audio underruns.
2. Write `docs/software/config.md`: the full schema of the config file and the command-line
   options, the default values, the locations, the rule "section absent, feature disabled",
   the error messages, and the mapping to the squeezelite options that are kept. Attach two
   examples, a desktop without hardware and the enclosure A board (values marked "to be read
   off by SQ-17").
3. Write `docs/software/tests.md`: the test levels, what CI runs and in what order, the
   proposed coverage threshold and the list of allowed exclusions, the crates that get
   mutants, and the screen sizes of the screenshots.
4. In `architecture.md`, compare the candidate libraries for decoding, ALSA, HTTP, Cometd,
   evdev and GPIO in one page. Criteria: license compatible with the project's
   GPL-3.0-or-later (D-21), maturity, armv7 support, codecs covered, size. Whatever is not
   verified is marked "to be checked".
5. Update `../../src/README.md` with the chosen tree.
6. In the PR description, ask the human closed questions:
   - alarm A or B;
   - equalization (EQ) in the player or through CamillaDSP;
   - coverage threshold;
   - squeezelite options to keep.

   After the answer, record the decisions in `docs/DECISIONS.md`: date, choice, reason.

## Out of scope
- Code, containers, and any change to `bin/`: that is SQ-2.
- The LMS request format (SQ-6), the SlimProto messages (SQ-20), the alarm logic (SQ-8). The
  contract fixes the boundaries, not the implementations.
- Mockups of a strip layout: later, by ui-designer.

## Done criteria
- `architecture.md`, `config.md` and `tests.md` cover items 1 to 4, and each choice has its
  reason.
- No element of the contract requires Rockchip-specific code outside `src/system/` (D-15).
- All UI sizes go through the theme and the scale (D-16).
- The human's decisions are recorded in `docs/DECISIONS.md`.
- The task files SQ-2, SQ-6, SQ-7, SQ-8, SQ-20 and SQ-22 stay consistent with the contract.
  Otherwise, the differences are listed in POINTS REMONTÉS.

## Expected tests
No code in this task. `bin/test .wt/SQ-1-melosik` stays green: doc links, concept page,
drawings in `hw/`.

## References
- `../software/architecture.md`, `../software/README.md`, `../software/lms.md`,
  `../software/audio.md`, `../software/alarm.md`, `../software/system.md`,
  `../software/ui.md`
- `../design/ui/SPEC.md`; enclosure B (strip 1280×400): `../hardware/enclosure-a.md`,
  section "Enclosures B and C"
- Slint, backends and renderers:
  https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backends_and_renderers/
- Reference player: squeezelite, https://github.com/ralph-irving/squeezelite
- Player protocol on the server side: LMS code, https://github.com/LMS-Community/slimserver
  (`Slim/Networking/Slimproto.pm`)
