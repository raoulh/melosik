# Board: prototype A

Format and states: [rules/tasks.md](rules/tasks.md). A merged task leaves the board and its
task file goes to `archive/tasks/`.

| ID | Task | Branch / PR | Depends on | Agent (model) | Review | State | Next action |
|---|---|---|---|---|---|---|---|
| [SQ-2](tasks/SQ-2.md) | Portable Rust toolchain: container, workspace, bin/, coverage | merged (`c3c47d4`) | — | implementer | reviewer | ⏸ | human: on-board protocol in `scratch/SQ-2/notes.md` |
| [SQ-25](tasks/SQ-25.md) | Workspace skeleton and shared core types | sq-25-workspace-skeleton | SQ-2 | implementer-light | reviewer | 🔨 | implementation |
| [SQ-22](tasks/SQ-22.md) | Portable config and hardware layer | sq-22-hardware-config | SQ-25 | implementer | reviewer, embedded-reviewer | 📋 | wait for SQ-25 |
| [SQ-20](tasks/SQ-20.md) | Basic SlimProto player | sq-20-player | SQ-6, SQ-22 | implementer | reviewer, embedded-reviewer | 📋 | wait for SQ-6 and SQ-22 |
| [SQ-21](tasks/SQ-21.md) | Player: squeezelite parity, to be split | to be split | SQ-20 | implementer | reviewer, embedded-reviewer | 📋 | split when SQ-20 is merged |
| [SQ-6](tasks/SQ-6.md) | LMS client without UI, tested against an LMS in a container | sq-6-lms-client | SQ-25 | implementer | reviewer | 📋 | wait for SQ-25 |
| [SQ-3](tasks/SQ-3.md) | Slint 720×720 benchmark on Pico Ultra W | sq-3-slint-bench | SQ-2 | implementer | reviewer | 🔨 | implementation; on the board after step 1 of the SQ-2 protocol (glibc) |
| [SQ-7](tasks/SQ-7.md) | UI: clock and now playing | sq-7-ui-clock-playback | SQ-3, SQ-6, SQ-22 | implementer | reviewer, ui-reviewer | 📋 | wait for SQ-3, SQ-6 and SQ-22 |
| [SQ-8](tasks/SQ-8.md) | Local alarm on the RTC | sq-8-local-alarm | SQ-6, SQ-20, SQ-22 | implementer | reviewer | 📋 | wait for SQ-6, SQ-20 and SQ-22 |
| [SQ-19](tasks/SQ-19.md) | UI: remaining screens, to be split | to be split | SQ-7, SQ-16 | implementer | reviewer, ui-reviewer | 📋 | split when SQ-7 and SQ-16 are merged |
| [SQ-23](tasks/SQ-23.md) | GitHub Actions CI | sq-23-ci | SQ-2 | implementer-light | reviewer | 📋 | launch |
| [SQ-4](tasks/SQ-4.md) | Buildroot external tree for Pico Ultra W | sq-4-buildroot | SQ-2 | implementer | reviewer | 📋 | launch |
| [SQ-17](tasks/SQ-17.md) | Board controls and sensors: pins, DT, config | sq-17-inputs-sensors | SQ-4, SQ-22 | implementer | reviewer, embedded-reviewer | 📋 | wait for SQ-4 and SQ-22 |
| [SQ-5](tasks/SQ-5.md) | Audio: I2S0, amp driver, ALSA | sq-5-audio | SQ-4, SQ-13, SQ-17 | implementer | reviewer, embedded-reviewer | 📋 | wait for SQ-13 and SQ-17 |
| [SQ-9](tasks/SQ-9.md) | RAUC A/B update | sq-9-rauc | SQ-4 | implementer | reviewer, security-auditor | 📋 | wait for SQ-4 |
| [SQ-18](tasks/SQ-18.md) | Speaker equalization | sq-18-equalization | SQ-11, SQ-20 | implementer | reviewer, embedded-reviewer | 📋 | wait for SQ-11 and SQ-20 |
| [SQ-10](tasks/SQ-10.md) | Parametric CAD of enclosure A | sq-10-enclosure-a-cad | — | hw-designer | hw-reviewer | 📋 | launch |
| [SQ-11](tasks/SQ-11.md) | Acoustic simulation RS100-4 + DMA105-PR | sq-11-acoustic-simulation | — | hw-designer | hw-reviewer | 📋 | launch |
| [SQ-12](tasks/SQ-12.md) | 720×720 DSI screen for the Lyra | sq-12-lyra-dsi-display | — | hw-designer | hw-reviewer | 📋 | launch |
| [SQ-13](tasks/SQ-13.md) | Amp choice | — | — | human | — | 🧑 | decision: Amp4, AMP Pro or Louder |
| [SQ-14](tasks/SQ-14.md) | Parts order | — | SQ-13 | human | — | 🧑 | order after SQ-13 |
| [SQ-15](tasks/SQ-15.md) | Measurements on receipt, carried into plan.py | sq-15-measured-dimensions | SQ-14 | human, then hw-designer | hw-reviewer | 💤 | wait for the parts |
| [SQ-16](tasks/SQ-16.md) | Remaining UI screens: mockups | — | — | ui-designer | human | 📋 | launch round 1 |
| [SQ-24](tasks/SQ-24.md) | Concept page, mockups and drawing generator in English | sq-24-english-pages | — | implementer-light | reviewer, ui-reviewer | 📋 | launch; asks the human the on-screen language |

SQ-10, SQ-11 and SQ-12 can run together: only SQ-10 modifies `hw/boitier-a/`, the concept
page, `enclosure-a.md`, `controls.md` and `bom.md`; SQ-11 writes `audio.md` and
`hw/acoustique/`; SQ-12 writes `cpu-display.md`.

SQ-24 rewrites `plan.py`, the concept page and `hw/boitier-a/`: never at the same time as
SQ-10 or SQ-15.

SQ-25 creates every crate and splits the shared ones into one module file per owner. Then
SQ-6 and SQ-22 run together, each in its own files (ownership in `tasks/SQ-25.md`); SQ-20
follows them (config, LMS bench, discovery). SQ-3 runs alongside SQ-25. The shared
workspace files (root `Cargo.toml`, lock file) are merged at merge time.

## Noted follow-ups

- Release binary of about 23 MB, not stripped: strip, LTO and `opt-level` to set before the
  board image (SQ-4) or in a tooling task.
- The armv7 binary needs glibc 2.35, the assumed glibc of the board image, with no margin:
  confirmed or not by step 1 of the SQ-2 protocol.
