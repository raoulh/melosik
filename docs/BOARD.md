# Board: prototype A

Format and states: [rules/tasks.md](rules/tasks.md). A merged task leaves the board and its
task file goes to `archive/tasks/`.

| ID | Task | Branch / PR | Depends on | Agent (model) | Review | State | Next action |
|---|---|---|---|---|---|---|---|
| [SQ-29](tasks/SQ-29.md) | Player in the binary: identity, supervision, LMS bench | merged (`7194f57`) | SQ-26, SQ-27, SQ-28 | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-29/notes.md` (55 steps, includes those of SQ-27 and SQ-28), after SQ-4 and SQ-5 |
| [SQ-8](tasks/SQ-8.md) | Local alarm on the RTC | merged (`cc62fda`) | SQ-6, SQ-22, SQ-29 | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-8/notes.md` (21 cases), after SQ-4, SQ-5 and SQ-17 |
| [SQ-73](tasks/SQ-73.md) | Player: a decoder panic or a stuck start never silences the alarm | merged (PR #40) | SQ-8, SQ-29, SQ-35 | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-73/notes.md` (sections 1 to 8, and the alarm cases of the task file), with those of SQ-8 |
| [SQ-31](tasks/SQ-31.md) | Player: gapless and replay gain | merged (`023b8a4`) | SQ-8, SQ-30 | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-31/notes.md` (13 steps), after SQ-4 and SQ-5 |
| [SQ-35](tasks/SQ-35.md) | Player: AAC, ALAC and Ogg Vorbis | merged (`d77f585`) | SQ-34 | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-35/notes.md` (A1 to A11 and N3, B1 to B7, cases 8 to 18), after SQ-4 and SQ-5 |
| [SQ-32](tasks/SQ-32.md) | Player: fades and crossfade requested by LMS | merged (`73442d9`) | SQ-31 | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-32/notes.md` (26 cases), after SQ-4 and SQ-5 |
| [SQ-33](tasks/SQ-33.md) | Player: resampling, `-u`/`-R`, `-C`, option audit | merged (`f7dc275`) | SQ-32 | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-33/notes.md` (A1 to A6, B1 to B6, C1 to C4, D1 to D3, E1 to E14, F1 to F6), after SQ-4 and SQ-5 |
| [SQ-36](tasks/SQ-36.md) | Player: Opus | merged (`898ec2c`) | SQ-35 | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-36/notes.md` (19 steps), after SQ-4 and SQ-5 |
| [SQ-37](tasks/SQ-37.md) | Player: group sync, timed commands | merged (`7b65160`) | SQ-30, SQ-33 | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-37/notes.md` (S1 to S10, P1 to P8), after SQ-4 and SQ-5 |
| [SQ-38](tasks/SQ-38.md) | Player: group sync elapsed fixes | merged (`b28d13d`) | SQ-37 | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-38/notes.md` (E1, E1b, E2 to E6, B3), after SQ-4 and SQ-5 |
| [SQ-40](tasks/SQ-40.md) | Player: group sync offset measured on the bench | merged (PR #7) | SQ-39, SQ-41 | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-40/notes.md` (G1 to G4, O1, C1, D1, D1b, D2, D3); G4, C1, D2 and D3 with the board kit now, the rest after SQ-4 and SQ-5; the expected results of G3 and G4 are replaced by R2 to R5 of `scratch/SQ-46/notes.md` |
| [SQ-4](tasks/SQ-4.md) | Buildroot external tree for Pico Ultra W | merged (PR #10) | SQ-2 | implementer | reviewer | ⏸ | flashed on 2026-12-24, runs on the board since 2026-12-25 (network, picture, touch, sound, 107 min of playback); left: power cuts (3b), damaged `/data` (3c) and boot time in `scratch/SQ-4/notes.md`, on the image of SQ-119 |
| [SQ-46](tasks/SQ-46.md) | Player: group offset after a pause and resume | merged (PR #11) | SQ-40 | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-46/notes.md` (R0 to R11); R0, R3, R5 and R6 with the board kit, the others after SQ-4 and SQ-5 |
| [SQ-49](tasks/SQ-49.md) | Player: pause accounting at a group resume | sq-49-pause-accounting | SQ-46, SQ-5 | implementer | reviewer, embedded-reviewer | 📋 | wait for the human's R2 to R4 results (`scratch/SQ-46/notes.md`); a group with a squeezelite zone heard in sync by the human on 2026-12-28, board on Wi-Fi and battery |
| [SQ-47](tasks/SQ-47.md) | UI: the binary runs the `melosik-ui` screens | merged (PR #13) | SQ-7 | implementer | reviewer, embedded-reviewer, ui-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-47/notes.md` (steps 1 to 10), after SQ-4 |
| [SQ-51](tasks/SQ-51.md) | UI: art thread, cover decoded and blurred off the UI thread | merged (PR #19) | SQ-47 | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-51/notes.md` (steps 1 to 13), after SQ-4 |
| [SQ-78](tasks/SQ-78.md) | Local alarm: follow the alarm state of the server | merged (PR #48) | SQ-8, SQ-61 | implementer | reviewer, embedded-reviewer | ⏸ | human: the 21 steps of `scratch/SQ-78/notes.md` on the board |
| [SQ-52](tasks/SQ-52.md) | UI: next-alarm card fed by the local alarm | merged (PR #15) | SQ-47 | implementer-light | reviewer | ⏸ | human: on-board check in `scratch/SQ-52/notes.md` (steps 1 to 9), after SQ-4 |
| [SQ-48](tasks/SQ-48.md) | UI: LMS controller and covers in the binary | merged (PR #21) | SQ-47, SQ-51 | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-48/notes.md` (steps 1 to 13), after SQ-4 |
| [SQ-58](tasks/SQ-58.md) | LMS controller and covers: what SQ-48 left | merged (PR #23) | SQ-48 | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board steps in `scratch/SQ-58/notes.md` (steps 1 to 6), with SQ-48's protocol |
| [SQ-79](tasks/SQ-79.md) | Covers: memory and disk bounds that hold in every case | merged (PR #51) | SQ-58, SQ-64 | implementer | reviewer, embedded-reviewer | ⏸ | human: parts A to D of `scratch/SQ-79/notes.md` on the board |
| [SQ-60](tasks/SQ-60.md) | UI: Browse screen | sq-60-ui-browse | SQ-59, SQ-62, SQ-63, SQ-64 | implementer | reviewer, embedded-reviewer, ui-reviewer | ⏸ | merged (PR #34); human: the 8 board checks in the task file (steps in `scratch/SQ-60/notes.md`) |
| [SQ-69](tasks/SQ-69.md) | UI: Queue screen | merged (PR #36) | SQ-60, SQ-62, SQ-64 | implementer | reviewer, embedded-reviewer, ui-reviewer | ⏸ | human: the 10 board checks in the task file (Notes at merge), steps in `scratch/SQ-69/notes.md` |
| [SQ-72](tasks/SQ-72.md) | UI: SPEC gaps of the merged screens | merged (PR #41) | SQ-60, SQ-68, SQ-69 | implementer | reviewer, ui-reviewer | ⏸ | human: the 3 board checks of the task file, steps in `scratch/SQ-72/notes.md` |
| [SQ-76](tasks/SQ-76.md) | UI: the bottom banner no longer hides the last rows | merged (PR #47) | SQ-72 | implementer-light | reviewer, ui-reviewer | ⏸ | human: with the steps of SQ-60 and SQ-69, scroll to the last row of Browse and the Queue with the network cut |
| [SQ-80](tasks/SQ-80.md) | UI: the waveform on Now Playing, drawn from given levels | merged (PR #52) | SQ-7, SQ-72 | implementer | reviewer, ui-reviewer | ⏸ | human: step 5 of `scratch/SQ-80/notes.md`; steps 1 to 4 are steps 13 to 16 of SQ-81 |
| [SQ-81](tasks/SQ-81.md) | Waveform levels computed from the track, in the background | merged (PR #54) | SQ-79, SQ-80 | implementer | reviewer, embedded-reviewer | ⏸ | human: the steps of `scratch/SQ-81/notes.md` on the board, B2, B3, B4, B8 and B9 first |
| [SQ-70](tasks/SQ-70.md) | Bridge: amplifier diagnostics over USB serial | merged (PR #38) | — | implementer | reviewer, embedded-reviewer | ⏸ | human: the 8 board checks in the task file (Notes at merge), steps in `scratch/SQ-70/notes.md`; from a desktop until the board kernel has CDC ACM |
| [SQ-71](tasks/SQ-71.md) | Bridge: amplifier commands in the core, data test, CDC ACM on the board | merged (PR #39) | — | implementer | reviewer, embedded-reviewer | ⏸ | human: the board checks in the task file (Notes at merge), steps in `scratch/SQ-71/notes.md`; the bridge board is ready for them |
| [SQ-59](tasks/SQ-59.md) | UI: full-screen menu and page navigation | merged (PR #24) | SQ-48 | implementer | reviewer, embedded-reviewer, ui-reviewer | ⏸ | human: on-board steps in `scratch/SQ-59/notes.md`, after SQ-4 |
| [SQ-62](tasks/SQ-62.md) | UI: command path from the UI to the io thread | merged (PR #26) | SQ-59 | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board steps in `scratch/SQ-62/notes.md` (steps 1 to 7), after SQ-4 |
| [SQ-66](tasks/SQ-66.md) | UI: ringing alarm screen | merged (PR #32) | SQ-61 | implementer | reviewer, embedded-reviewer, ui-reviewer | ⏸ | human: on-board steps in `scratch/SQ-66/notes.md` (steps 1 to 16) |
| [SQ-67](tasks/SQ-67.md) | UI: Alarms list | merged (PR #33) | SQ-61, SQ-66 | implementer | reviewer, embedded-reviewer, ui-reviewer | ⏸ | human: steps 1 to 12 in `scratch/SQ-67/notes.md` and the 11 board checks in the task file |
| [SQ-68](tasks/SQ-68.md) | UI: alarm editor | merged (PR #35) | SQ-67 | implementer | reviewer, embedded-reviewer, ui-reviewer | ⏸ | human: steps 1 to 8 in `scratch/SQ-68/notes.md` and the 9 board checks in the task file |
| [SQ-17](tasks/SQ-17.md) | Board controls and sensors: pins, DT, config | merged (PR #14) | SQ-4, SQ-22 | implementer | reviewer, embedded-reviewer, hw-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-17/notes.md`, wiring checks first (R10, JPAD3, RTC cell); the light sensor is wired as in SQ-172 |
| [SQ-5](tasks/SQ-5.md) | Audio on the board: USB audio card, ALSA, board config | merged (PR #37) | SQ-4, SQ-42 | implementer | reviewer, embedded-reviewer | ⏸ | human: the 10 board checks in the task file (Notes at merge), steps in `scratch/SQ-5/notes.md`; USB-C unplugged, board on its 5 V pins |
| [SQ-42](tasks/SQ-42.md) | USB to I2S bridge on an RP2040 | merged (PR #5) | — | implementer, hw-designer | reviewer, embedded-reviewer, hw-reviewer | ⏸ | human: the board of SQ-100 plays at 48 and 44.1 kHz (2026-12-24, SQ-117); left: the listening and latency steps of `src/bridge/README.md` and the board checks in the task file |
| [SQ-101](tasks/SQ-101.md) | Bridge: booster, enable and mute lines driven as the Linux driver does | merged (PR #61) | SQ-71 | implementer | reviewer, embedded-reviewer | ⏸ | human: first power-up done on 2026-12-24; left: the levels of the lines on the header, steps 5 to 11 of `scratch/SQ-101/notes.md` |
| [SQ-100](tasks/SQ-100.md) | Bridge board on the AMP Pro: KiCad schematic | merged (PR #60) | SQ-42 | hw-designer | hw-reviewer, embedded-reviewer | ⏸ | human: board built by hand on a prototyping board, no PCB to order; the sizes of the board in `hw/bridge-board/README.md` still to measure for the enclosure |
| [SQ-9](tasks/SQ-9.md) | RAUC A/B update | merged (PR #20) | SQ-4 | implementer | reviewer, security-auditor | ⏸ | human: build the image from `main` (`bin/build . --target image`), flash the full set (`env.img` changed layout), then the on-board protocol in `scratch/SQ-9/notes.md` (sections 0 to 7, with 5b) |
| [SQ-57](tasks/SQ-57.md) | Board image: hardware watchdog | merged (PR #22) | SQ-4, SQ-9 | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-57/notes.md` (sections 1 to 8), on the image of SQ-9's protocol |
| [SQ-53](tasks/SQ-53.md) | The app confirms its slot once alive (`system.healthy_command`) | merged (PR #17) | SQ-47 | implementer-light | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-53/notes.md` (cases 1 to 9), on the image of SQ-9's protocol |
| [SQ-56](tasks/SQ-56.md) | Board image: a `/data` holding another filesystem is never formatted | merged (PR #18) | SQ-4 | implementer-light | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-56/notes.md` (step 0 at the first flash, steps 1 to 14), with the board image |
| [SQ-74](tasks/SQ-74.md) | Supervisor: let the app end its own stuck start | merged (PR #43) | SQ-73 | implementer-light | embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-74/notes.md` (steps 1 to 5), with those of SQ-73 |
| [SQ-75](tasks/SQ-75.md) | Supervisor: ready signal outside the log, an app that cannot be killed | merged (PR #46) | SQ-74 | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-75/notes.md` (steps 1 to 4), with those of SQ-73 and SQ-74 |
| [SQ-77](tasks/SQ-77.md) | Supervisor: a reboot that always happens, a supervisor that always comes back | merged (PR #50) | SQ-75 | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-77/notes.md` (sections 1 to 9), with those of SQ-57 and SQ-75 |
| [SQ-18](tasks/SQ-18.md) | Speaker equalization and protection | merged (PR #45) | SQ-11, SQ-29 | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-18/notes.md`; the voltage at full scale is measured for the AMP Pro (SQ-117), not for the Amp4 |
| [SQ-10](tasks/SQ-10.md) | Parametric CAD of enclosure A | merged (PR #44) | — | hw-designer | hw-reviewer | ⏸ | human: these parts are replaced by the Hublot form (SQ-110); measurements only, `docs/hardware/enclosure-a.md` (To be measured on receipt) |
| [SQ-11](tasks/SQ-11.md) | Acoustic simulation RS100-4 + DMA105-PR | merged (PR #42) | — | hw-designer | hw-reviewer | ⏸ | human: impedance measurement of `docs/hardware/audio.md` (Tuning) once the chamber is printed; stay under 12 W with the filter running, 3.8 W without it |
| [SQ-12](tasks/SQ-12.md) | 720×720 DSI screen for the Lyra | sq-12-lyra-dsi-display | — | hw-designer | hw-reviewer | 📋 | launch |
| [SQ-14](tasks/SQ-14.md) | Parts order | — | — | human | — | 🧑 | most parts in hand, Amp4 ordered (D-28): note what was bought and what is missing in `scratch/SQ-14/commande.md`; BH1750 light sensor boards received on 2026-12-28 and measured (SQ-172) |
| [SQ-15](tasks/SQ-15.md) | Measurements on receipt, carried into plan.py | sq-15-measured-dimensions | SQ-14 | human, then hw-designer | hw-reviewer | 🧑 | human: measure the parts in hand into `scratch/SQ-15/mesures.md`, the RP2040 board included; then hw-designer carries them into `hw/enclosure-a/plan.py` |
| [SQ-82](tasks/SQ-82.md) | UI: Settings screen, settings file, language | merged (PR #53) | SQ-80 | implementer | reviewer, embedded-reviewer, ui-reviewer | ⏸ | human: the 17 steps of `scratch/SQ-82/notes.md` on the board |
| [SQ-83](tasks/SQ-83.md) | Alarm volume: one alarm and the default | merged (PR #57) | SQ-78, SQ-82 | implementer | reviewer, embedded-reviewer, ui-reviewer | ⏸ | human: the steps of `scratch/SQ-83/notes.md` on the board |
| [SQ-84](tasks/SQ-84.md) | Night mode: dark clock, three themes, backlight | merged (PR #55) | SQ-82 | implementer | reviewer, embedded-reviewer, ui-reviewer | ⏸ | human: the steps of `scratch/SQ-84/notes.md` on the board, lux readings first |
| [SQ-85](tasks/SQ-85.md) | UI: no server found, choice of the server | merged (PR #79) | SQ-82, SQ-86, SQ-90 | implementer | reviewer, embedded-reviewer, ui-reviewer | ⏸ | human: the 38 steps of `scratch/SQ-85/notes.md`, with two real LMS servers from step 14 on (change of server, alarm rung during the change) |
| [SQ-87](tasks/SQ-87.md) | UI: delete an alarm, header of the local ring | merged (PR #56) | SQ-78, SQ-80 | implementer | reviewer, embedded-reviewer, ui-reviewer | ⏸ | human: the steps of `scratch/SQ-87/notes.md` on the board, 17 and 18 first |
| [SQ-88](tasks/SQ-88.md) | UI: choose what an alarm plays | merged (PR #77) | SQ-83 | implementer | reviewer, embedded-reviewer, ui-reviewer | ⏸ | human: the 43 steps of `scratch/SQ-88/notes.md` (a radio, an album, the built-in sound with and without the network, Stop and Snooze, two alarms at the same minute) |
| [SQ-89](tasks/SQ-89.md) | Alarms: the "all alarms off" switch of the player no longer erases each alarm's own state | merged (PR #70) | SQ-83 | implementer | reviewer, embedded-reviewer | ⏸ | human: the steps of `scratch/SQ-89/notes.md` on the board |
| [SQ-90](tasks/SQ-90.md) | UI: on-screen keyboard, player name | merged (PR #73) | SQ-83, SQ-86 | implementer | reviewer, embedded-reviewer, ui-reviewer | ⏸ | human: `scratch/SQ-90/notes.md` on the board, typing speed and missed keys first |
| [SQ-91](tasks/SQ-91.md) | Network: Wi-Fi and wired state, joining a network, without the screens | merged (PR #63) | SQ-86 | implementer | reviewer, embedded-reviewer, security-auditor | ⏸ | human: part 1 of `scratch/SQ-91/notes.md` on the board (13 steps, by hand with `wpa_cli`), part 2 with SQ-92 |
| [SQ-92](tasks/SQ-92.md) | UI: Network screens | merged (PR #85) | SQ-86, SQ-90, SQ-91 | implementer | reviewer, ui-reviewer, security-auditor | ⏸ | human: the steps of `scratch/SQ-92/notes.md` on the board, after part 1 of `scratch/SQ-91/notes.md`; choose whether any known network can be forgotten (follow-ups) |
| [SQ-93](tasks/SQ-93.md) | UI: full-screen preview of the night theme | merged (PR #74) | SQ-83, SQ-84, SQ-86 | implementer-light | reviewer, ui-reviewer | ⏸ | human: the 15 steps of `scratch/SQ-93/notes.md` on the board, step 15 in the dark |
| [SQ-94](tasks/SQ-94.md) | UI: volume banner, back key, place kept in Browse | merged (PR #62) | SQ-82, SQ-87 | implementer | reviewer, embedded-reviewer | ⏸ | human: the 19 steps of `scratch/SQ-94/notes.md` on the board |
| [SQ-95](tasks/SQ-95.md) | UI: every key and row shows that it is pressed | merged (PR #76) | SQ-83, SQ-84, SQ-98 | implementer-light | reviewer, ui-reviewer | ⏸ | human: the 12 steps of `scratch/SQ-95/notes.md` (is the 100 ms delay felt, is the pressed fill strong enough on the panel, day and night) |
| [SQ-96](tasks/SQ-96.md) | UI: soft change of track, cover, background and waveform | merged (PR #64) | SQ-81, SQ-84 | implementer | reviewer, embedded-reviewer, ui-reviewer | ⏸ | human: the steps of `scratch/SQ-96/notes.md` on the board, frame rate first |
| [SQ-97](tasks/SQ-97.md) | UI: pages slide, the queue is ready before it shows | merged (PR #65) | SQ-84, SQ-94 | implementer | reviewer, embedded-reviewer, ui-reviewer | ⏸ | human: the steps of `scratch/SQ-97/notes.md` on the board, bench first |
| [SQ-99](tasks/SQ-99.md) | Enclosure A: form study | sq-99-enclosure-form | SQ-10 | general-purpose (fable, asked by the human) | human | ⏸ | merged (PR #66): form and finish chosen (D-45, D-46), test pieces ready and sliced. Human: print the three files of `scratch/SQ-99/essais.md`, black and screen first, send the measures back. SQ-110 carries the form into the CAD |
| [SQ-103](tasks/SQ-103.md) | UI: the menu of an item, in Browse and Now playing | merged (PR #81) | SQ-94, SQ-95, SQ-97, SQ-102 | implementer | reviewer, embedded-reviewer, ui-reviewer | ⏸ | human: `scratch/SQ-103/notes.md` on the board, the hold time first |
| [SQ-104](tasks/SQ-104.md) | UI: move, remove and clear in the queue | merged (PR #88) | SQ-103 | implementer | reviewer, embedded-reviewer, ui-reviewer | ⏸ | human: the steps of `scratch/SQ-104/notes.md` on the board, the move mode first (frame rate) |
| [SQ-105](tasks/SQ-105.md) | UI: save the queue as a playlist | merged (PR #98) | SQ-90, SQ-104 | implementer-light | reviewer, ui-reviewer | ⏸ | human: save a queue, save it again under the same name, on the board (`scratch/SQ-105/notes.md`) |
| [SQ-106](tasks/SQ-106.md) | Bridge: restart in BOOTSEL from the serial port | merged (PR #69) | SQ-100, SQ-101 | implementer-light | reviewer, embedded-reviewer | ⏸ | human: `scratch/SQ-106/notes.md` on the bridge board, which now plays |
| [SQ-107](tasks/SQ-107.md) | Knob: LMS gets the volume shown, no late jump | merged (PR #67) | SQ-83, SQ-94 | implementer | reviewer, embedded-reviewer | ⏸ | human: the steps of `scratch/SQ-107/notes.md` on the board |
| [SQ-108](tasks/SQ-108.md) | System: Wi-Fi back after a daemon crash or a damaged configuration | merged (PR #72) | SQ-77, SQ-91 | implementer-light | embedded-reviewer | ⏸ | human: the steps of `scratch/SQ-108/notes.md` on the board, from the serial console |
| [SQ-110](tasks/SQ-110.md) | Enclosure A: the Hublot form in the CAD | merged (PR #75) | SQ-10, SQ-99, SQ-100 | hw-designer | hw-reviewer | ⏸ | human: print the test pieces of SQ-99 and measure (`docs/hardware/enclosure-a.md`, To be measured on receipt); the choices are drawn (SQ-111) |
| [SQ-111](tasks/SQ-111.md) | Enclosure A: the choices of the human in the model | merged (PR #82) | SQ-110 | hw-designer | hw-reviewer | ⏸ | human: buy the feet, a thin USB-C data cable and a tie (`docs/hardware/bom.md`); the parts are printed |
| [SQ-112](tasks/SQ-112.md) | An alarm survives a restart and a server cut | merged (PR #78) | SQ-88 | implementer | reviewer, embedded-reviewer | ⏸ | human: the steps of `scratch/SQ-112/notes.md`, first of all: does the board keep the time with mains and battery cut for 15 min? |
| [SQ-113](tasks/SQ-113.md) | Alarms: those of the usual server survive a server found by the search | merged (PR #86) | SQ-85, SQ-112, SQ-114 | implementer | reviewer, embedded-reviewer, ui-reviewer | ⏸ | human: the steps of `scratch/SQ-113/notes.md` on the board, with two LMS; first: stop the usual one and wait for an alarm |
| [SQ-114](tasks/SQ-114.md) | Mockup round 8: Stop during a snooze, "Current playlist", alarms of an absent server | merged (PR #83) | SQ-88, SQ-98 | ui-designer | the human's choices | ✅ | round 8 chosen and in the reference mockup; the code is SQ-115 and SQ-113 |
| [SQ-115](tasks/SQ-115.md) | UI: Stop during a snooze, "Current playlist", minimum volume of an alarm | merged (PR #95) | SQ-85, SQ-103, SQ-114 | implementer | reviewer, embedded-reviewer, ui-reviewer | ⏸ | human: the steps of `scratch/SQ-115/notes.md` on the board, the hold and the night key first |
| [SQ-116](tasks/SQ-116.md) | Wires and fuse between the UPS module and the amp | merged (PR #87) | SQ-111 | hw-designer | hw-reviewer | ⏸ | human: buy the lead, the holder, the fuses, the base and the sleeve (`docs/hardware/bom.md`), measure (`scratch/SQ-116/notes.md`), then the checks of `docs/hardware/power.md`; the amp stays off the battery until then |
| [SQ-117](tasks/SQ-117.md) | I2S of the bridge on GP1 to GP3, as the board is built | merged (PR #84) | SQ-100, SQ-101 | hw-designer | hw-reviewer | ⏸ | human: one hour of playback in a row, then step 11 of the first power-up in `src/bridge/README.md`; only images built from SQ-117 or later go on this board |
| [SQ-119](tasks/SQ-119.md) | Image: what the first boot on the board showed | merged (PR #90) | SQ-4, SQ-5, SQ-9, SQ-77 | implementer | reviewer, embedded-reviewer | ⏸ | human: with the bridge unplugged (3.3), and `aplay` on the default device (3.2) with the kernel of SQ-129, now on the board; the rest of `scratch/SQ-119/notes.md` passed, the cold starts included (2026-12-26); the `rauc install` is with SQ-130 |
| [SQ-120](tasks/SQ-120.md) | Mockup rounds 9 and 10: volume, repeat and shuffle, play a whole list, search | merged (PR #91) | SQ-90, SQ-103, SQ-114 | ui-designer | the human's choices | ✅ | rounds 9 and 10 chosen and in the reference mockup; the code is SQ-123, SQ-124, SQ-125, then SQ-121, one after the other (same files) |
| [SQ-123](tasks/SQ-123.md) | UI: the volume banner between the two keys of the header | merged (PR #99) | SQ-115, SQ-120, SQ-122 | implementer-light | reviewer, ui-reviewer | ⏸ | human: the banner on the board, `scratch/SQ-123/notes.md`, with the next image |
| [SQ-124](tasks/SQ-124.md) | Repeat and shuffle, on Now playing and on the Queue | merged (PR #100) | SQ-104, SQ-120, SQ-122, SQ-123 | implementer | reviewer, ui-reviewer | ⏸ | human: repeat, shuffle and "Playlist saved" on the board (`scratch/SQ-124/notes.md`) |
| [SQ-125](tasks/SQ-125.md) | UI: play a whole album, playlist or folder from its own page | merged (PR #102) | SQ-104, SQ-120, SQ-124 | implementer | reviewer, ui-reviewer | ⏸ | human: play all, shuffle and add to end on the board (`scratch/SQ-125/notes.md`) |
| [SQ-126](tasks/SQ-126.md) | Square corners for the glass of the screen, assumed values listed before each print | merged (PR #92) | SQ-111 | hw-designer | hw-reviewer | ⏸ | human: measure both sides of the glass (stop above 84.2 mm), then lay it in the filed face or in the new one (`scratch/SQ-126/notes.md`) |
| [SQ-129](tasks/SQ-129.md) | Image: the default sound device opens | merged (PR #97) | SQ-119, SQ-127 | implementer-light | reviewer | ⏸ | human: the trial of `scratch/SQ-129/notes.md` with the amp and the bridge plugged in; its kernel is in the image on the board since 2026-12-26 |
| [SQ-130](tasks/SQ-130.md) | System: an update installs on the board | merged (PR #101) | SQ-9 | implementer-light | reviewer, embedded-reviewer | ⏸ | human: agree to a real update of the board, both slots one after the other (`scratch/SQ-130/notes.md`), with an image of the main of that day |
| [SQ-128](tasks/SQ-128.md) | UI: on the board, a frame draws only what changed | merged (PR #96) | - | implementer | reviewer, embedded-reviewer | ⏸ | human: tearing by eye and sound during slides, once an image carries SQ-122 and SQ-128 |
| [SQ-122](tasks/SQ-122.md) | UI: a change of track without a stutter | merged (PR #94) | SQ-96, SQ-97 | implementer | reviewer, embedded-reviewer, ui-reviewer | ⏸ | human: listen to a few changes of track on the board, once an image carries SQ-122 and SQ-128 |
| [SQ-141](tasks/SQ-141.md) | About: version, project, network and licences | merged (PR #111) | SQ-140 | implementer | reviewer, ui-reviewer | ⏸ | human: About on the board, QR code read by a phone, scroll of a licence (`scratch/SQ-141/notes.md`) |
| [SQ-140](tasks/SQ-140.md) | Settings: one scrolling list under four titles | merged (PR #110) | SQ-133 | implementer | reviewer, ui-reviewer | ⏸ | human: scroll and press of the settings on the board (`scratch/SQ-140/notes.md`) |
| [SQ-133](tasks/SQ-133.md) | Mockup round 11: settings of the device, night, standby, date and time, About | merged (PR #105) | SQ-84, SQ-93, SQ-120 | ui-designer | the human's choices | ⏸ | human: author name of About, scan of its QR code (point A1 of `docs/design/ui/round-11.html`) |
| [SQ-135](tasks/SQ-135.md) | Image: Melosik's logo at boot, and a backlight that fades in | merged (PR #103) | SQ-119, SQ-127, SQ-129 | implementer | reviewer, embedded-reviewer | ⏸ | human: logo and rise of the light at a cold start (`scratch/SQ-135/notes.md`) |
| [SQ-132](tasks/SQ-132.md) | UI: the spinners turn | merged (PR #106) | SQ-128 | implementer-light | reviewer, ui-reviewer | ⏸ | human: a spinner turns and the page stays smooth (`scratch/SQ-132/notes.md`) |
| [SQ-131](tasks/SQ-131.md) | The menu of an item opens at once, a slow LMS no longer empties the lists | merged (PR #120) | SQ-125, SQ-132 | implementer | reviewer, ui-reviewer | ⏸ | human: sheet, one touch on "More…" and the slow line on the board (`scratch/SQ-131/notes.md`) |
| [SQ-137](tasks/SQ-137.md) | The app knows the state of its battery, and tells its UI | merged (PR #108) | — | implementer | reviewer, embedded-reviewer | ⏸ | human: states of the battery on the board, with loud music too (`scratch/SQ-137/notes.md`) |
| [SQ-136](tasks/SQ-136.md) | Mockup round 12: the app on a wide screen | merged (PR #109) | SQ-120 | ui-designer | the human's choices | ✅ | rounds 12, 15, 17 and 18 chosen; the wide layouts are in `SPEC-wide.md`, whose last table splits their code; the square menu is redrawn too |
| [SQ-134](tasks/SQ-134.md) | Standby follows LMS, and the screen starts without a flash | merged (PR #104) | SQ-84, SQ-115 | implementer | reviewer, embedded-reviewer | ⏸ | human: power off and on from LMS, by day and by night (`scratch/SQ-134/notes.md`) |
| [SQ-138](tasks/SQ-138.md) | Image: one command sets the time zone, the network time and the clock | merged (PR #107) | — | implementer | reviewer, embedded-reviewer | ⏸ | human: the command on the board, and the RTC without power (`scratch/SQ-138/notes.md`) |
| [SQ-233](tasks/SQ-233.md) | A drawer without a battery, for the Amp4 first | `sq-233-mains-drawer` | — | hw-designer | hw-reviewer | ⏸ | drawn and checked, nothing printed; the Amp4 is measured (SQ-248), waits for the human: [jack and plug](hardware/enclosure-a.md#to-be-measured-on-the-first-amp4) and the [rest](tasks/SQ-233.md#closing) |
| [SQ-234](tasks/SQ-234.md) | The bridge as a board ordered with its parts soldered, for both amps | `sq-234-bridge-pcb` | — | hw-designer | hw-reviewer, embedded-reviewer | ⏸ | 10 boards ordered on 2027-01-02, Amp4 measured (SQ-248); to be received and tried by the human: [README](../hw/pcb/bridge/README.md) |
| [SQ-236](tasks/SQ-236.md) | One image plays safely on both amps, with or without battery, sensor and Snooze | `sq-236-amp4-software` | — | implementer | reviewer, embedded-reviewer | ⏸ | merged once green on the host; first power-up of the Amp4 to be run by the human: [guide](../src/bridge/README.md#first-power-up-of-an-amp4); rest of the protocol in `scratch/SQ-236/protocol-board.md` |
| [SQ-235](tasks/SQ-235.md) | The circuits of the Standby and Snooze buttons as ordered boards | `sq-235-button-pcbs` | — | hw-designer | hw-reviewer | ⏸ | replaced by SQ-251 for the switches and the plugs: nothing to order from it |
| [SQ-251](tasks/SQ-251.md) | Standby and Snooze boards without a connector, wires soldered, ordered bare | `sq-251-buttons` | — | hw-designer | hw-reviewer | ⏸ | 15 bare [Standby](../hw/pcb/standby/README.md) and 15 bare [Snooze](../hw/pcb/snooze/README.md) ordered on 2027-01-02; human: on reception, solder and check one of each; the next radio needs Standby only |
| [SQ-223](tasks/SQ-223.md) | HE-AAC radios and files play at their full bandwidth | merged (PR #187) | — | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board check in `scratch/SQ-223/notes.md`, about 31 min |
| [SQ-230](tasks/SQ-230.md) | Short power cuts do not bring an older version back | merged (PR #186) | — | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board check in `scratch/SQ-230/notes.md` (power cuts, serial console) |
| [SQ-228](tasks/SQ-228.md) | A slow menu page no longer holds the keys | merged (PR #183) | — | implementer | reviewer | ⏸ | human: on-board check in `scratch/SQ-228/notes.md` (4 min), with a slow menu |
| [SQ-221](tasks/SQ-221.md) | a one-shot alarm rung by a wrong clock rings at its real time | merged (PR #179) | — | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-221/notes.md` (13 min, by day), with the test LMS |
| [SQ-220](tasks/SQ-220.md) | M4A files: long ones play, a seek plays, no gap between tracks | merged (PR #177) | — | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-220/notes.md` |
| [SQ-218](tasks/SQ-218.md) | A one-shot alarm rings once, with or without the server | merged (PR #176) | — | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-218/notes.md` (11 min), with the test LMS |
| [SQ-217](tasks/SQ-217.md) | A ring is never left at the volume of the music | merged (PR #174) | — | implementer | reviewer, embedded-reviewer | ⏸ | human: on-board protocol in `scratch/SQ-217/notes.md` (10 min), to be done with the one of SQ-213 |
| [SQ-178](tasks/SQ-178.md) | Drawer: a plate over the cells, the 12.6 V jack in a slide | merged (PR #171) | — | hw-designer | hw-reviewer | ⏸ | drawer printed, its jack holds well (2026-12-31); human: shorten four screws, try the module and its plate in their slits, cut the notch of the rear cap, then the assembly page `scratch/SQ-118/montage-tiroir.md` |
| [SQ-213](tasks/SQ-213.md) | Right volume after a replugged card and in a ring that follows a notch | merged (PR #167) | — | implementer | reviewer, embedded-reviewer | ⏸ | human: the bridge unplugged then plugged back, `scratch/SQ-213/notes.md` |
| [SQ-164](tasks/SQ-164.md) | The percentage of the battery follows a discharge curve | merged (PR #166) | SQ-137, SQ-148 | implementer | reviewer, embedded-reviewer | ⏸ | human: loud music on battery and starts on mains, `scratch/SQ-164/notes.md` |
| [SQ-198](tasks/SQ-198.md) | The volume of the knob is heard at once | merged (PR #163) | — | implementer | reviewer, embedded-reviewer | ⏸ | human: the volume at once, with and without Wi-Fi, `scratch/SQ-198/notes.md` |
| [SQ-196](tasks/SQ-196.md) | Night theme and alarm volume at full width | merged (PR #161) | — | implementer | reviewer, ui-reviewer | ⏸ | human, optional: the pages in a wide window on a PC, `scratch/wide/essai-large.sh` |
| [SQ-192](tasks/SQ-192.md) | Play/pause: from a press of the knob, and never lost while the track loads | merged (PR #157) | — | implementer | reviewer | ⏸ | human: the press of the knob and a pause on a slow radio, `scratch/SQ-192/notes.md` |
| [SQ-191](tasks/SQ-191.md) | A list stops where it is left, and nothing behind a dialog moves | merged (PR #156) | — | implementer | reviewer, ui-reviewer | ⏸ | human, optional: flick a list of Browse, touch Back at once, the list above must not move |
| [SQ-189](tasks/SQ-189.md) | What the hardware says reaches the log, the sync and the Settings page | merged (PR #154) | — | implementer | reviewer, embedded-reviewer | ⏸ | human: with the next board image, the trial of `scratch/SQ-189/notes.md` |
| [SQ-190](tasks/SQ-190.md) | `--metrics` measures what the device really draws | merged (PR #152) | — | implementer | reviewer, embedded-reviewer | ⏸ | human: with the next board image, the trial of `scratch/SQ-190/notes.md` (about 15 min) |
| [SQ-186](tasks/SQ-186.md) | The knob sets the volume of a ring; an answer or a clock change is never lost | merged (PR #151) | — | implementer | reviewer, embedded-reviewer | ⏸ | human: with the next board image, the 38 trials of `scratch/SQ-186/notes.md` |
| [SQ-180](tasks/SQ-180.md) | The wide layout: alarm editor | merged (PR #150) | — | implementer | reviewer, ui-reviewer | ⏸ | human, optional: the pages in a wide window on a PC, `scratch/wide/essai-large.sh` |
| [SQ-181](tasks/SQ-181.md) | The wide layout: grid of Browse and opened album | merged (PR #150) | — | implementer | reviewer, ui-reviewer | ⏸ | human, optional: the pages in a wide window on a PC, `scratch/wide/essai-large.sh` |
| [SQ-182](tasks/SQ-182.md) | The wide layout: menu of an item | merged (PR #150) | — | implementer | reviewer, ui-reviewer | ⏸ | human, optional: the pages in a wide window on a PC, `scratch/wide/essai-large.sh` |
| [SQ-183](tasks/SQ-183.md) | The wide layout: keyboard | merged (PR #150) | — | implementer | reviewer, ui-reviewer | ⏸ | human, optional: the pages in a wide window on a PC, `scratch/wide/essai-large.sh` |
| [SQ-187](tasks/SQ-187.md) | An answer of LMS that says no is told, and nothing is replaced unseen | merged (PR #149) | — | implementer-light | reviewer | ⏸ | human: with the next board image, the trials of `scratch/SQ-187/notes.md` |
| [SQ-185](tasks/SQ-185.md) | A missing sound card holds the music instead of running through the queue | merged (PR #148) | — | implementer | reviewer, embedded-reviewer | ⏸ | human: with the next board image, the trials of `scratch/SQ-185/notes.md` |
| [SQ-184](tasks/SQ-184.md) | A version that already worked is not rolled back because its sound card is gone | merged (PR #146) | — | implementer-light | reviewer, embedded-reviewer | ⏸ | human: with the next board image, the steps of `scratch/SQ-184/notes.md` |
| [SQ-152](tasks/SQ-152.md) | The wide layout: off view, ringing alarm and snooze | merged (PR #145) | SQ-151 | implementer | reviewer, ui-reviewer | ⏸ | human, optional: the pages in a wide window on a PC, `scratch/wide/essai-large.sh` |
| [SQ-175](tasks/SQ-175.md) | The wide layout: queue, lists, alarms and sources | merged (PR #145) | SQ-151 | implementer | reviewer, ui-reviewer | ⏸ | human, optional: the pages in a wide window on a PC, `scratch/wide/essai-large.sh` |
| [SQ-174](tasks/SQ-174.md) | The wide layout: Now playing | merged (PR #145) | SQ-151 | implementer | reviewer, ui-reviewer | ⏸ | human, optional: the pages in a wide window on a PC, `scratch/wide/essai-large.sh` |
| [SQ-177](tasks/SQ-177.md) | The wide layout: full-screen menu | merged (PR #145) | SQ-151 | implementer | reviewer, ui-reviewer | ⏸ | human, optional: the pages in a wide window on a PC, `scratch/wide/essai-large.sh` |
| [SQ-179](tasks/SQ-179.md) | The knob: direction and steps per detent set by the config | merged (PR #144) | — | implementer-light | reviewer | ⏸ | human: with the next board image, the steps of `scratch/SQ-179/notes.md` |
| [SQ-171](tasks/SQ-171.md) | A track that LMS cannot open is told on the screen | merged (PR #143) | — | implementer | reviewer, ui-reviewer | ⏸ | human: `scratch/SQ-171/notes.md` on the board, eleven steps, with a deleted file in a queue |
| [SQ-176](tasks/SQ-176.md) | The wide layout: settings in two columns and their pages | merged (PR #145) | SQ-150, SQ-151 | implementer | reviewer, ui-reviewer | ⏸ | human, optional: the pages in a wide window on a PC, `scratch/wide/essai-large.sh` |
| [SQ-150](tasks/SQ-150.md) | 24 h or 12 h, and four ways to write the date | merged (PR #142) | — | implementer | reviewer, ui-reviewer | ⏸ | human: the short protocol of `scratch/SQ-150/notes.md` on the board |
| [SQ-173](tasks/SQ-173.md) | The board follows its cable and keeps its last logs | merged (PR #141) | — | implementer-light | reviewer, embedded-reviewer | ⏸ | human: the steps of `scratch/SQ-173/notes.md` on the board, from the serial console |
| [SQ-172](tasks/SQ-172.md) | Light sensor: the real board in the printed slot, and its wiring | merged (PR #140) | — | hw-designer | hw-reviewer | ⏸ | human: dry fit of the bare board, then `scratch/SQ-172/montage-capteur.md` once the discharge is over; then the light read on the board |
| [SQ-167](tasks/SQ-167.md) | A Wi-Fi that no longer sends recovers by itself | merged (PR #139) | — | implementer-light | reviewer, embedded-reviewer | ⏸ | human: the steps of `scratch/SQ-167/notes.md` on the board, from the serial console |
| [SQ-170](tasks/SQ-170.md) | Speaker ring: a whole wall around the screw heads | merged (PR #136) | — | hw-designer | hw-reviewer | ⏸ | human: print the ring, white dot under the magnets, judge the wall and the marks (`scratch/SQ-170/notes.md`); six steel screws M3 × 10 ISO 7380-1 for the speaker, no washer, each tried alone in its hole |
| [SQ-145](tasks/SQ-145.md) | The off view turns into the Clock, and back | merged (PR #134) | SQ-144, SQ-136, SQ-148 | implementer | reviewer, embedded-reviewer | ⏸ | human: smoothness of the wake on the board, steps of `scratch/SQ-145/notes.md` |
| [SQ-142](tasks/SQ-142.md) | The Date and time pages: zone, network time, setting the clock | merged (PR #133) | SQ-139, SQ-140 | implementer | reviewer, ui-reviewer | ⏸ | human: the pages on the board with the real clock command, steps of `scratch/SQ-142/notes.md` |
| [SQ-148](tasks/SQ-148.md) | The battery on the screen | merged (PR #127) | SQ-137, SQ-144, SQ-146 | implementer | reviewer, ui-reviewer | ⏸ | human: low battery banner, seen at the end of the discharge that SQ-164 needs; icon and setting: seen on 2026-12-28 |
| [SQ-161](tasks/SQ-161.md) | An input that comes back is heard at once | merged (PR #126) | — | implementer-light | reviewer | ⏸ | human: the checks of `scratch/SQ-161/notes.md`, with the buttons wired to the bridge |
| [SQ-158](tasks/SQ-158.md) | The board image carries and flashes the bridge firmware | merged (PR #122) | SQ-154 | implementer | reviewer, embedded-reviewer | ⏸ | human: power cut during the writing and bridge unplugged at start (`scratch/SQ-158/notes.md`), before the drawer is closed for good; the first real update passed on 2026-12-28 |
| [SQ-156](tasks/SQ-156.md) | Rear cap: a rounded edge that prints flat, without supports | merged (PR #121) | — | hw-designer | hw-reviewer | ⏸ | printed by the human on 2026-12-30; human: look at the edge and at the joint at the assembly, once its notch is cut (SQ-178) |
| [SQ-154](tasks/SQ-154.md) | The bridge drives no line into an amp that has no supply | merged (PR #118) | - | implementer | embedded-reviewer, reviewer | ⏸ | human: bench protocol "Supplies in any order" of `src/bridge/README.md`, with the amp (`scratch/SQ-154/notes.md`) |
| [SQ-118](tasks/SQ-118.md) | The drawer, from the measurements of its parts | merged (PR #115) | SQ-116 | hw-designer | hw-reviewer | ⏸ | human: buy the M2.5 screws, dry fit then assembly (`scratch/SQ-118/montage-tiroir.md`); depth of the passive radiator |
| [SQ-157](tasks/SQ-157.md) | Buttons and encoder on the RP2040 bridge | merged (PR #123) | SQ-154 | implementer, hw-designer | reviewer, embedded-reviewer, hw-reviewer | ⏸ | human: solder the snooze and standby keys (the encoder and its push switch are checked on a PC), then the PC protocol and the board protocol (`scratch/SQ-157/notes.md`) |
| [SQ-144](tasks/SQ-144.md) | The off view, the power key of the menu and the delay in Settings | merged (PR #120) | SQ-143, SQ-140 | implementer | reviewer, ui-reviewer | ⏸ | human: off view at night and the delay (`scratch/SQ-144/notes.md`); by day and the key: seen on 2026-12-28 |
| [SQ-139](tasks/SQ-139.md) | The app reads and changes the time settings of its device | merged (PR #120) | SQ-134, SQ-138 | implementer | reviewer, embedded-reviewer | ⏸ | human: zone and time changed on the board (`scratch/SQ-139/notes.md`), once SQ-142 has pages |
| [SQ-143](tasks/SQ-143.md) | A touch turns the player on, and it turns itself off when idle | merged (PR #113) | SQ-134 | implementer | reviewer, embedded-reviewer | ⏸ | human: touch while off, then the idle turn-off on the board (`scratch/SQ-143/notes.md`) |
| [SQ-238](tasks/SQ-238.md) | Leftovers of the board check: no test case for a failing `mkdir -p`, the old name of the repository in two docs | sq-238-pcb-leftovers | — | implementer-light | reviewer | 📋 | launch |
| [SQ-242](tasks/SQ-242.md) | The new bridge board in `hw/enclosure-a/dims.py`, so that `plan.py --check` covers the gap under tray 2 | sq-242-bridge-dims | SQ-234, AMP Pro measurements | hw-designer | hw-reviewer | 📋 | after SQ-234 and the measurements of the AMP Pro |
| [SQ-249](tasks/SQ-249.md) | Room on the disk: caches of closed tasks, free space floor | sq-249-disk-room | SQ-239 | implementer-light | reviewer | 👀 | branch pushed; open the PR once #200 is merged and main merged in, then review |
| [SQ-243](tasks/SQ-243.md) | Close the older holes of the command guard, in claude-config | sq-243-guard-holes | SQ-239 | implementer (opus) | reviewer, security-auditor | 📋 | launch once SQ-239 is merged in claude-config |
| [SQ-244](tasks/SQ-244.md) | The bridge stops the I2S and lowers GP12 at the first failed check of the amp | sq-244-bridge-fail-fast | — | implementer | reviewer, embedded-reviewer | 📋 | launch |
| [SQ-245](tasks/SQ-245.md) | Enclosure checks that can really fail | sq-245-checks-that-fail | SQ-233 | hw-designer | hw-reviewer | 📋 | launch once SQ-233 is merged; point 1 before a body without Snooze is printed |
| [SQ-246](tasks/SQ-246.md) | Small corrections of the tooling | sq-246-tooling-fixes | SQ-243 | implementer | reviewer, security-auditor | 📋 | launch once SQ-243 is merged |
| [SQ-247](tasks/SQ-247.md) | Guards of a gathered branch, and what a red run says | sq-247-gathered-guards | SQ-246 | implementer | reviewer | 📋 | launch once SQ-246 is merged |
| [SQ-250](tasks/SQ-250.md) | A status light of the bridge board that JLCPCB places in Economic | sq-250-led | SQ-234 | hw-designer | hw-reviewer | ⏸ | ordered and paid on 2027-01-02; human: on reception, check the colours of the light on the board |

SQ-10 (merged) models enclosure A in 3D from `hw/enclosure-a/dims.py`; SQ-15 carries the
measurements into that file.

SQ-7 (merged) wrote the Clock and Now Playing screens in `melosik-ui`, with the theme, the
scale, the layouts and the captures; SQ-47 runs them in the binary, SQ-51 (merged) adds the art
thread and SQ-52 (merged) the next-alarm card; SQ-48 (merged) wires the LMS controller and the covers.

SQ-4 (merged) builds the board image with Buildroot: SDK kernel and U-Boot, glibc
toolchain, squashfs rootfs, ext4 `/data` checked and repaired at boot, A/B eMMC layout (D-34).
Flashing it and its on-board protocol come first: the player protocols wait for it and the
amp (SQ-5). SQ-17 (controls) and SQ-9 (RAUC A/B update) are merged and build on it.

SQ-25 (merged) created every crate and split the shared ones into one module file per owner.
The basic player (SQ-20, SQ-27, SQ-28, SQ-29) is merged and host-tested; its on-board protocol
waits for the board image and the amp. The local alarm (SQ-8) is merged and host-tested;
its on-board protocol also waits for the controls (SQ-17).

Parity with squeezelite (SQ-30 to SQ-41) is split by feature, but most tasks edit
`engine.rs`, `session.rs` and `melosik-core/src/player.rs`: they run one at a time, except
SQ-39 (bench image, file output, testkit) and SQ-41 (player), which share no file; SQ-40 is
the last, after both. SQ-30 (merged) gave
them the bench tools: reference capture at a forced rate, exact PCM offset search, fake
radio. SQ-31 (merged) added the per-track replay gain and the output drain before a format
change; gapless play of one format already matched the reference. SQ-34 (merged) reads the
ICY metadata of radios and plays endless streams; its on-board checks wait for the image.
SQ-35 (merged) decodes AAC (MP4 and ADTS), ALAC and Ogg Vorbis, with packets bounded by an
ADTS frame walk and an Ogg page walk; its on-board protocol waits for the image and the amp.
SQ-32 (merged) plays the fades and crossfades LMS asks for, mixed in place into the queued
tail of the outgoing track, with about 1 s of unmixed audio kept ahead of the output; its
on-board protocol waits for the image and the amp.
SQ-33 (merged) converts the rates missing from `audio.rates` between the decoder and the
queue, with one converter kept across a boundary at the same rates; `-u` and `-R` turn it
on (D-25, amended), `-C` closes an idle output; its on-board protocol waits for the image
and the amp.
SQ-36 (merged) decodes Ogg Opus, and the Ogg page walk now checks the page CRC and
sequence; its on-board protocol waits for the image and the amp.
SQ-37 (merged) runs the timed commands of an LMS sync group (start at a time, timed pause,
skip ahead, the last one winning as in squeezelite) and reports elapsed net of the output
delay. SQ-38 (merged) bounds that elapsed by the audio already in the output and never lets
a STAT go back; its on-board protocol waits for the image and the amp. Measuring the offset
between players on the bench is split in three: SQ-39 (merged) stamps both captures on one
clock, SQ-41 (merged) checks drift on the host, SQ-40 (merged) measures the offset.
SQ-46 (merged) announces accurate play points, so LMS corrects a group resume within about
2 s; why Melosik resumes ahead is SQ-49.

## Noted follow-ups

- Enclosure model, left out of SQ-10 (reviews in `scratch/SQ-10/`):
  - no air outlet at the top of the electronics compartment;
  - `check_screws` misses a sideways shift of 1.5 mm or less and a hole that is too deep;
    `check_seats` only checks minimum plays (`hw/cad/check.py`);
  - the heights of the 40-wire ribbon are typed in `plan.py`, not computed from `dims.py`;
  - the ribbon is not checked with the adapter board at the shifted place of the tail.
- Acoustics (SQ-11): the concept page says 87 dB (87.5 on the sheet) and 130 Hz sealed, which
  is the 1.12 L chamber (0.8 L gives 142 Hz); the net volume of `plan.py` does not deduct the
  radiator's own volume (10 % less moves the tuning to 71 Hz).
- The concept page still shows the Amp4 driven in I2S by the Luckfox (audio chain, sections,
  dimensions): bring it in line with D-28 and D-30 once SQ-42 and SQ-15 give the RP2040 board
  and its place; the "≈ 1.1 L net" label touches the magnet bar in the chamber section. The
  published artifact still shows the French screen images: the English ones (SQ-43) appear
  when the page is republished, on the human's request. Its controls are out of date since
  SQ-17 (around lines 570, 575 and 843): I2C pull-ups, a backed-up RTC, the old button ladder.
- The bench control offset of SQ-39 fails with "host too loaded" when no pass of eight keeps
  its window within 1 ms: it passed under 32 busy loops on the host, not under as many busy
  loops as cores (SQ-45). A green `lms_bench` does not print the per-pass lateness (no
  `--show-output` in `bin/lib/tests.sh`).
- Bench load retries (SQ-50): a second test with a load verdict is not rerun once the first
  stays red; the 1500 s retry window is checked before each try only; the worst case, 27 + 20
  + 27 minutes, does not fit in the 75 minutes of the CI job `lms-bench`; no pass under busy loops
  was redone after the late-window rule. `bin_contract`'s bench case expects rc 1 with an
  empty pattern, and its `wc -l <cargo.runs` prints an error when the file is missing.
- cargo-mutants on the diff (`bin/verify`) runs `cargo test -p <crate>` without features, so
  code behind a feature such as `melosik-hal`'s `fake` shows its mutants as missed: pass the
  features the workspace tests use.
- Orchestrator guard: the root `git mv docs/tasks/SQ-<n>.md docs/archive/tasks/…` pattern does
  not tie the source number to the target, and the `-C .wt/SQ-<n>-melosik` forms do not tie
  the worktree number to the task paths (low risk).
- Group sync: after a silence or a skip already heard, elapsed moves past the mark only at the
  next write, so a STAT can lag by up to about 0.5 s when the queue just shrank (SQ-41);
  low priority, a task of its own.
- Board image (SQ-4, D-34):
  - a release image (no dropbear, a root password) is still to define;
  - the image is not built in CI (27 min cold), so `bin/test <wt> image` only runs locally;
  - boot time not measured yet (step 7 of `scratch/SQ-4/notes.md`);
  - `e2fsck -fy` can move `/data/etc` files to `lost+found`; the e2fsck harness runs GNU
    tools under dash, not BusyBox (the on-board 3c steps cover it).
- Art thread, left out of SQ-51 (reasons in `scratch/SQ-51/notes.md`):
  - a stale cover is prepared to completion before the newer one starts; nice 10 or
    `SCHED_IDLE`: both are decided by steps 2 and 8 of the on-board protocol;
  - non-zero bytes after the JPEG end marker show the missing state: search the last end
    marker instead if motion-photo covers show up;
  - the multi-scan JPEG of the memory test is forged by hand (no `cjpeg` on the host or in the
    containers); a real `cjpeg -scans` file is in step 12 of the protocol;
  - `art_memory` has no interlaced PNG;
  - `zune-jpeg` is pinned at `=0.5.15`: the frame walk of `art.rs` copies that version, so a
    bump needs the walk and the first-scan rule checked again.
- LMS controller and covers, left out of SQ-48 (reviews in `scratch/SQ-48/`; the points
  that need no mockup are SQ-58):
  - the cover preparation time is not measured on the host;
  - LMS's imageproxy resizes every cover it serves, so the 2048 px and 8 MiB bounds are
    proven on the host only.
- LMS controller and covers, left out of SQ-58 (reviews in `scratch/SQ-58/`):
  - the route probe sees routes, not the carrier: with the access point lost and wlan0 still
    up, linkdown routes stay and the screen shows "Server unreachable"; step 4 of the
    protocol decides; if confirmed, a system task (`ignore_routes_with_linkdown`);
  - a lookup that returns no address skips the route probe;
  - a second cover request may happen at startup when LMS answers before the first layout:
    measure on the board;
  - the route probe test depends on the host's routes and its failure message says nothing;
  - a comment in `controller.rs` ("Done here rather…") reads as history;
  - the truncated PNG is proven at the art level only, with no controller test end to end.
- Menu and navigation, left out of SQ-59 (reviews in `scratch/SQ-59/`):
  - the pages stay drawn under the opaque menu and the 1 s tick redraws them: hide them while
    the menu is open, or keep them if the CPU step of the protocol shows no cost;
  - each menu opening copies the background at full screen and fades a translucent layer
    over it: measure on the board, else darken the image once on the art thread;
  - the `RefCell` borrow is held across `set_page` and `set_menu_open` (`lib.rs`): release it
    first, before a synchronous callback is ever added;
  - SPEC section 9 does not say that an empty queue has no subtitle (only `software/ui.md`);
  - `Navigator::depth()` is public but read by the tests only;
  - `Navigator` uses the `Page` enum generated by Slint: say so in `software/ui.md`, or give
    it its own enum;
  - no physical button calls back or opens the menu.
- check_slint after P-3 (review in `scratch/P-3/`):
  - a ternary on a bare name (`x: c ? -width : 0;`) is still read as a binding: a new
    proposal if the case comes up;
  - the comment above `SIZE` also holds for `GEOMETRY` (`bin/lib/check_slint.py`).
- Browse data, left out of SQ-63 (reviews in `scratch/SQ-63/`):
  - the level stack has no depth bound, each level keeping its window of pages: cap the
    depth or drop the pages of the levels under the top one, after the RSS check on the board;
  - `status()` allocates the home rows at each refresh;
  - the page reply size logged by the bench is not shown: `lms_bench` runs without
    `--nocapture` (a change to `bin/`, through a proposal);
- Ringing screen, left out of SQ-66 (reviews in `scratch/SQ-66/`):
  - `DEFAULT_SNOOZE_MIN` (`melosik-ui/src/view.rs`) repeats the config default; only tests
    and captures use it;
  - no single end-to-end test that Stop, Snooze, the ring end and a hardware key close the
    screen: a chain of crate tests covers it;
  - the resume time shown is the minute of now plus `snooze_min`; a DST change during the
    snooze is not handled (documented);
  - the mockup draws the ring time at 190 px, the SPEC and the code at 200 px: align the
    mockup.
- Bottom banner, left out of SQ-76 (reviews in `scratch/SQ-76/`):
  - the alarm editor still says "the time stays displayed" with the network down
    (`melosik-ui/src/view.rs`): check that wording with the SPEC;
  - `alarms-unreachable` at 720×720: the subtitle of the third row wraps and the banner cuts it;
  - no test of a drag or a fling in progress when the banner comes or goes;
  - the volume banner over the Settings rows: a tap test once that screen exists.
- Browse screen, left out of SQ-60 (reviews in `scratch/SQ-60/`):
  - no shadow under the grid covers, which the mockup draws;
  - the contrast of the Retry and Browse button borders against AA 3:1 is not measured;
  - the UI thread takes the `Thumbs` lock when the covers in view change: measure the wait on
    the board (task file check 7);
  - the held-row test across back does not assert the window length before back; `scrolled`
    still clones the failure text while the level is in error;
  - CI: `two_grouped_references_read_in_sync_on_their_stamps` (two references only) failed without
    a "host too loaded" verdict, again on 2026-12-22 (run 51063907255, a branch without code): four
    clicks 3.11 ms apart for a budget of 3.03 ms;
  - CI: `lms_long` failed on 2026-12-22 (run 51185528801) with the host too loaded: the
    reference squeezelite restarted its schedule 33 to 58 times per minute, 4 of 8 minutes
    were never quiet, Melosik never moved.
- Queue screen, left out of SQ-69 (reviews in `scratch/SQ-69/`):
  - the UI thread takes the `Thumbs` lock for the Queue too (the SQ-60 item);
  - a burst of playlist changes queues one `status` page per change, only the last useful
    (`queue.rs`);
  - Browse sets `covers` after the retain: a level never goes back to a list once a cover is
    seen (`browse.rs`);
  - the UI tests copy the LMS status page by hand, melosik-ui not depending on melosik-lms.
- Alarm editor, left out of SQ-68 (reviews in `scratch/SQ-68/`):
  - each repeat step rebuilds the whole `EditorData` at up to 20 Hz: measure on the board
    (task file check 5) before changing it;
  - no test guards the font registration order (subsets after `AppWindow::new()`); a probe
    test cost +54 MB of binary and was dropped;
  - a one-shot LMS alarm with no day opens with no day ticked, and OK does nothing until one is;
  - OK dimmed with no day selected gives no hint why;
  - the old list shows briefly after OK, until the read-back.
- Alarms list, left out of SQ-67 (reviews in `scratch/SQ-67/`):
  - no test guards the font registration order (subsets after `AppWindow::new()`);
  - the 56 px time does not grow with labels +30 %: say so in the SPEC or the task notes;
  - `alarms_view` allocates a `Vec` and a `VecModel` at each tick;
  - one `alarm playlists` request at each boot, `known` being empty at the first fetch;
  - `software/alarm.md` line 22 runs past the paragraph's wrap.
- Alarm data, left out of SQ-61 (reviews in `scratch/SQ-61/`):
  - the bridge keeps one pending update per kind: a ring that starts and stops between two
    frames is never shown, which matters only for an "alarm missed" notice;
  - an accepted change while LMS is unreachable leaves one wake pending: one extra read
    after the reconnection, harmless;
- Covers, left out of SQ-79 (reviews in `scratch/SQ-79/`):
  - a reply cut in the middle of its body is not asked again (`Http` errors, `thumbs.rs`);
  - a fetch dropped by a scroll before its timeout teaches nothing: at first, a silent server
    gets one request per scroll step;
  - the header check of a large JPEG runs on the io thread: 25 to 40 ms estimated on the board;
  - eviction goes by the wall clock: covers stored before the clock is set look oldest or newest;
  - the start lists the folder twice; a long eviction runs under the write turn; a write that
    hangs logs nothing;
  - `cover_cache_mb = 0` still writes each cover before it evicts it;
  - `clean()` removes the `.part` files of another cache on the same folder;
  - the `art_memory` tests take about 65 s in a debug build.
- Thumbnails, left out of SQ-64 (reviews in `scratch/SQ-64/`):
  - `deliver` runs under the state lock;
  - no direct test of a request cancelled before its fetch; a 20 ms sleep is a negative test;
- Command path, left out of SQ-62 (reviews in `scratch/SQ-62/`):
  - the DNS resolver lock is shared across lookups (`melosik-net/src/transport.rs`);
  - the bench test of the command path drives the reference squeezelite: switch it to the
    Melosik player, which plays a sought FLAC since SQ-65;
  - an alarm command refused on a full queue logs both the debug and the warn line
    (`melosik/src/commands.rs`).
- Seek, left out of SQ-65 (review in `scratch/SQ-65/`):
  - Opus applies its pre-skip again after a seek: 312 samples at 48 kHz dropped;
  - LMS `AIFF.pm` leaves the 8 bytes of offset and block size out of the cut SSND size: the
    last 2 frames of a sought AIFF are not played (upstream);
  - FLAC head scan (`melosik-player/src/flac.rs`): past offset 0, a false sync read as
    `Unknown` refuses the stream, one accepted on the CRC-8 alone sets the STREAMINFO, and a
    short candidate in the last 10 bytes stops the scan; LMS cuts on a frame header, so only
    an offset 0 match is expected. A seek onto the last, shorter frame is not tested;
  - the bench seek tests prove the stream is accepted and keeps playing; that the samples
    start at the seek point is proven by the host tests only.
- `/data` guard, left out of SQ-56:
  - the `image` test is not in the CI list (`SQ_TESTS`), and its `blkid` cases run the host's
    util-linux `blkid`, not BusyBox's; the build checks that the BusyBox fragment took effect;
  - the `bin/build` log does not capture the output of `build-image.sh`;
  - two image builds on the same cache collided once: one image build at a time;
  - `S00data` line 28 is 104 columns wide.
  - `image_check` runs on the host, whose `sh` is bash: its `S00data` cases take dash when it
    is installed, but a bashism elsewhere in the image tests shows up only in CI (Ubuntu, dash).
- `bin/build` checks the glibc ceiling only on `melosik`, not on the bench binaries (checked
  by hand at 2.35 for SQ-3).
- `bin/lib`: when sourced from zsh, the `SCRATCH` fallback resolves to `~/scratch` instead of
  the repository's `scratch/`.
- `cargo-mutants` mutates `melosik-hal` without its `fake` feature, so the mutants of the fakes
  stay missed (24 on SQ-22, 31 on SQ-20): set `test_workspace` or the features in
  `src/app/.cargo/mutants.toml`. The same setting would let the `Box<dyn AudioOutput>`
  forwarders of `melosik-hal`, tested from `melosik-player`, count as caught (9 on SQ-20).
  SQ-28 adds 3 such misses on the `MemoryOutput` partial-frame check, SQ-31 two on
  `MemoryOutput::delay_frames`.
- Board controls, left out of SQ-17:
  - the app does not check the RTC year: without a cell the board can start in 1970 until
    NTP answers;
  - `evtest`, `gpiomon` and `i2cdetect`, used by the board protocol, may be missing from the
    image: add them if the run needs them;
  - `docs/hardware/cpu-display.md` still has the I2S0/MAX98357 audio paragraph from before
    D-30, and two values without a source (lines 73 and 89); `controls.md` lines 130-131
    word the B3F and the 0.55 mA shared by the D2F loosely.
- Tests with wall-clock bounds left as they are after SQ-45, which made the stall,
  reopen-wait and hung-sensor tests poll or measure again: the drain waits of
  `file_output.rs` and `gapless.rs`, the negative windows of `e2e.rs` and `slimproto.rs`, and
  `a_stalled_header_never_holds_the_queued_audio`; `lms_bench.rs` and the other network tests
  were not reviewed. Move one to `FakeClock` or event counts if it flakes.
- `MemoryOutput::delay_frames` always returns 0: a settable delay in the fake would test the
  device-delay path without the `Probe` stand-in.
- The hardware volume is applied twice when the output opens (harmless).
- No `bin/` command updates `Cargo.lock`: a task that adds a dependency edits it by hand.
  Add a lock update step to `bin/build` or a `bin/` helper that runs `cargo update -w` in the
  container.
- `mut.json` `expect` filters match by substring in every crate: a same-named test elsewhere
  runs too. A mutant that hangs one now counts as killed by timeout (180 s).
- Regenerating `Cargo.lock` after a rebase needs `cargo fetch` through `sq_rust`: a
  `bin/build --update-lock` would make it one step.
- The `--no-run` build mounts the worktree read-write, so a hostile `build.rs` could rewrite the
  `bin/` scripts that `bin/verify` runs next (SQ-26 security audit, R1): mount `/work`
  read-only for builds, or have verify run the `bin/` of `main`.
- `bin/verify <worktree>` run from the root sources `bin/lib` of `main`, so a task that
  changes `bin/lib/lms_ctl.sh` or `lms_bench.sh` tests main's scripts against its own bench
  image (SQ-30 ran `.wt/…/bin/verify`). Taking `$WT/bin/lib` for those two tests in
  `tests.sh` fixes it, but conflicts with the item above: decide both together.
- Subagent hooks after P-2 and P-6 (claude-config ec8846d): deleting `scratch/` through the folder
  above still passes (proposal P-10); eight wait loops still pass, as before
  (`range(600)`, `iter(int, 1)`, an aliased `sleep`, `Event().wait`, a helper function, Perl
  `for(;;)`, Node `setInterval`, `Atomics.wait`); `cargo llvm-cov` and `cargo mutants` are not
  in `HEAVY` (`hooks/subagent_sandbox.py:28`); a module planted in the cwd by an earlier call
  runs under the inline Python exemption; the docstring at `hooks/_common.py:112` needs a
  reflow. A proposal if they cost turns.
- `bin/verify` UI captures (SQ-55): a partial render counts as complete on the `UI captures`
  line of `summary.md`; the captures path is written in three places (`bin/lib/common.sh`,
  `bin/verify`, `bin/lib/tests.sh`); the removal of old captures is not checked.
- `cargo-mutants` cannot reach the `Pcm for PCM` wrappers of `melosik-linux` (prepare, resume,
  drop_pending, wait, nap): they need a real device and are covered by the on-board protocol.
- SQ-34 radios: `CONT_TIMEOUT` (10 s) is not measured against a real LMS, and the silent-body
  limit (`BODY_SILENCE`, 30 s) overlaps LMS's own rebuffer restart; the bench tells them apart
  only by the "given up" log line. Both are in the on-board checks (`scratch/SQ-34/notes.md`).
  A `DSCO 4` raised while SlimProto is offline is dropped (documented; the alarm covers it).
- `bin/test` runs `rust_test` with no test filter and stops at the first failure: isolating a
  mutant needs a temporary `#[ignore]`.
- SQ-30 bench: `cargo-mutants` reaches neither what only `lms_bench` exercises
  (`ReferencePlayer::options`) nor the write-retry paths of `FakeRadio::serve` (all-zero
  body).
- Settings, left out of SQ-82 (reviews in `scratch/SQ-82/`):
  - four guards were never removed to see their test fail: the 60 s retry, the value already in
    place, a `version` that is not an integer, the write off the async thread (P-9). The
    reviewer followed each test by hand: all four would fail;
  - `settings.rs`: the test of the retry hangs instead of failing when the banner is not posted
    (bound its `recv`), and the test of the hung write does not see `state` locked during it;
  - `settings.rs`: once the window is gone, a failed write waits for the clean stop; the error
    is logged with `state` locked; the note on a newer file omits an unreadable `version`;
  - log and banner of the save: a write that hangs shows nothing before the stop, a recovery is
    not logged, a last attempt that fails at the stop adds no line;
  - `architecture.md` promises 2 s of changes lost at most, false while the storage refuses
    writes: every change since the first failure is lost;
  - `player.rs`: the note of `Fault::UnsavedSetting` says "only a stop writes it", the next
    change writes it too; one line of `architecture.md` is not wrapped;
  - in French the note of the Language page leaves "pas." alone on its second line;
  - two very quick taps on the switch count as one.
- Local alarm, left out of SQ-78 (reviews in `scratch/SQ-78/`):
  - an HTTP client is opened for each read of the list (`melosik/src/alarm.rs`);
- Local alarm, left out of SQ-8 (limits in `software/alarm.md`):
  - no fade on the local stop;
  - the fallback beeps are computed on the audio thread: measure the cost on the board;
  - `cargo-mutants` misses: the format dispatch and header arithmetic of `decode_sound` and
    the waveform of `beeps` (`melosik-player/src/sound.rs`, 23), `Scheduler::is_snoozed` and
    the `next_deadline` boundary (`melosik-alarm`), the `failing` guard of `sync`
    (`melosik/src/alarm.rs`).
- The `lms_ctl` cache lifetime tests failed once while another task's `lms_bench` ran: they
  depend on timing under load.
- Test tools, left out of P-5 (review of PR #80): `refused` is defined twice with other arguments
  in `bin/lib/bin_contract.sh` (the second hides the first, no effect today); a mutant entry
  without one of its keys is red with a traceback and no reason in the summary
  (`bin/lib/mut_json.py`); a `mut.json` committed with the closing commit runs for the first time
  after the approval, and no rule says who commits the one of test-engineer
  (`docs/rules/review.md`).
- Player, left out of SQ-31:
  - a `Stream` that replaces a track still decoding truncates it and leaves a boundary for a
    track never played; not reached with LMS, which sends the next `strm s` after STMd;
  - `cargo-mutants` misses the deadline arithmetic of `Engine::drained` (`delay * 1000`, the
    `<` boundary);
  - the replay-gain CPU cost and the drain on the board's `default` PCM (dmix or not) are
    measured by the on-board protocol only.
- Codecs, left out of SQ-35 (limits in `software/audio.md`):
  - a hostile Vorbis stream can make each new chain re-parse large codebooks;
  - an Ogg Skeleton stream placed after the first audio page is not followed;
  - a lost ADTS walk falls back to a fixed bound, about 0.5 s more latency on a 32 kb/s radio:
    resynchronize the walk mid-stream;
  - an M4A whose moov is larger than `audio.stream_buffer_kb` is skipped, where it was
    transcoded by LMS before;
  - m4b chapter tracks and the probe cost of a large moov are on-board cases (A7, N3);
  - `cargo-mutants` on the diff: 25 missed, 22 timeouts
    (`scratch/cache/target/SQ-35-melosik/mutants.out`).
- Group sync, left out of SQ-37 (behaviour in `software/lms.md#group-sync`):
  - past 64 pending marks the timeline folds the oldest into one, which blurs the elapsed
    of a long run of tiny corrections;
  - a skip ahead decodes and drops audio as fast as it can on the audio thread, bounded only
    by the 10 s cap: the CPU burst and the UI response are measured on the board (P4);
  - STMs is sent when the output starts, after the silence of a timed start, where
    squeezelite sends it when the start is armed;
  - a pause mid-track cuts the audio at once, as squeezelite does, with no short fade;
  - `cargo-mutants` on the diff: 10 missed, of which the warning condition of the 10 s
    bound, the `u64::MAX - 1` fallback of the elapsed stamp and the merge of adjacent
    timeline marks are equivalent; the other two go to SQ-38; 3 timeouts
    (`scratch/cache/target/SQ-37-melosik/mutants.out`).
- Group sync elapsed, left out of SQ-38:
  - a STAT sent while elapsed is held can lag the audio by up to one DMA period plus one
    chunk (40 to 50 ms if the period is about 23 ms, above LMS `minSyncAdjust`): measured on
    the board (B3); if LMS resyncs on it, the hold needs a finer delay;
  - the per-chunk `elapsed` trace is compiled into release builds: consider
    `release_max_level_debug` once B3 is done;
  - `timeline.restart()` and `mark_elapsed(0, None)` go together at both track starts
    (`engine.rs`): one method would keep them from drifting apart;
  - the pinned-seed test `a_reading_never_steps_back_after_a_stall_a_timed_pause_and_a_skip`
    repeats a case of the seeded property test (`sync_elapsed.rs`);
  - lines of 148 and 137 columns in `software/lms.md#group-sync`;
  - `cargo-mutants` on the diff: 1 missed (`|` to `^` when packing elapsed and its stamp,
    equivalent: the two halves do not overlap); 11 timeouts, all on the elapsed path where a
    mutant stalls a wait (`scratch/cache/target/SQ-38-melosik/mutants.out`).
- Opus, left out of SQ-36 (limits in `software/audio.md`):
  - an Opus decode error ends the track, as squeezelite does: a bounded packet-loss
    concealment would keep a radio playing (human decision);
  - a page dropped for its CRC among pages of another stream sends the walk back to the codec
    bound until the next known chain start: about 122 KB of extra latency for stereo Opus,
    paid once;
  - more than two dropped pages in a row also fall back on the codec bound, which for Vorbis
    (about 17 KB) can end the track on a thin ring; tested with a unit test only, no Vorbis
    fixture has pages above 17 KB;
  - restart detection by `seq <= last_seq`: a chain that reuses its serial, whose start page
    was dropped and whose header pages carry higher sequence numbers is counted as audio until
    the next chain start; a duplicate page sends the walk astray; a walk that resumes keeps
    the old chain's open-packet state, untested;
  - `docs/tasks/SQ-35.mut.json` has stale `old` strings (`VORBIS_MAGIC`, `self.vorbis`,
    `orphan = continued && !self.open`): its mutants no longer apply; so has
    `SQ-38.mut.json` (`update_elapsed(want.rate, false)`). The `mut.json` of merged tasks
    could move to the archive with their task file;
  - `cargo-mutants` on the diff: 3 missed, two equivalent bounds and the
    doubled page cap (`2 * MAX_PAGE` as `2 + MAX_PAGE`), which needs a dropped page above
    64 KB to show (`scratch/cache/target/SQ-36-melosik/mutants.out`).
- Transitions, left out of SQ-32 (deviations in `software/audio.md`):
  - a crossfade whose incoming track stalls waits at the mix frontier, signaled as a
    starvation, where squeezelite aborts the crossfade;
  - whether the lead of about 1 s covers the start of a transcoded or internet track is
    measured on the board (case 24); a crossfade decided before the output starts (group
    start without autostart) keeps no lead;
  - the 64-bit division per frame of the envelope on armv7 is measured on the board (case 16);
  - transition type 5 (immediate crossfade) is ignored, as squeezelite does;
  - the stereo crossfade is tested only before the output starts, not with the lead while
    playing or paused; the paused-crossfade test panics without a message if the pause falls
    after frame 4000 (`tests/transitions.rs`);
  - `cargo-mutants` on the diff: 10 missed (log-only conditions, equivalent bounds, decode
    budget) and 1 timeout (`scratch/cache/target/SQ-32-melosik/mutants.out`).
- Rate conversion, left out of SQ-33 (deviations in `software/audio.md`):
  - a boundary where the conversion changes dips the level by up to 59 % for a few
    milliseconds; boundaries at the same rates are exact;
  - without `audio.rates` nothing is converted: a refused rate is reported with a hint to
    list the rates;
  - one fixed quality: squeezelite's recipes (quality, convert everything to the highest
    rate) are refused;
  - first board run on 2026-12-18, stock image, null output
    (`scratch/SQ-33/board/2026-12-18.md`): the conversion costs about 4 % of the A7 from
    44.1 to 48 kHz, 9 % from 88.2 to 96 kHz and 16 % from 176.4 to 192 kHz (26.7 % for the
    whole process); a 96 kHz cap in the board config (SQ-4) would leave LMS to downsample
    above it (human decision); the converted alarm sound loads in 0.5 to 0.7 s with a peak
    of 8.0 to 8.7 MB, not the 7.7 MB written in `software/audio.md`; still measured on the
    board only: the converter set up on the audio thread (F3), `-C` with the card held by
    another program (E10);
  - the armv7 binary grows by about 432 KB (13 crates, MIT, Apache, 0BSD or Zlib);
  - once the alarm beeps have walked `audio.rates` and the common formats, only the last
    format is retried;
  - `cargo-mutants` on the diff: 18 missed (equivalent bounds and capacities, a log-only condition, the alarm-sound cut tested from the alarm crate) and 7 timeouts
    (`scratch/cache/target/SQ-33-melosik/mutants.out`).
- `bin/test <wt> rust_test` has no test filter and stops at the first failing crate: proving
  a mutant by hand can be masked by an earlier crate's failure. A filter or
  `--no-fail-fast` option would make hand checks of mutants reliable.
- Player binary, left out of SQ-29:
  - the bench checks the volume on the server side only: add a sample-level check (RMS of
    the file output);
  - `MELOSIK_FAULT` is read by the release binary (with a WARN): move it behind a cargo
    feature once the board image has a test variant; one of its faults, `short-confirm`,
    shortens the hold of the confirmation;
  - `cargo-mutants` misses on SQ-29: the `Output` forwarders (`close`, `take_xruns`,
    `set_hw_volume`), the buffer sizes computed in `player.rs`, the values of `hostname` and
    `uptime` in `melosik-linux`, and `system_resolver`.
- Panics and stuck start, left out of SQ-73 (reviews in `scratch/SQ-73/`):
  - a track that failed before its first sample still announces its start, after its error:
    check what LMS and the reference squeezelite do, then drop that start or document it
    (`engine.rs`, pinned by `tests/failed_seams.rs`);
  - a decoder that panics in its own drop during a first panic aborts the process;
  - the records of the libraries share one budget of 10 lines per second, the lost ones not
    counted;
  - `short-start` test: 3 s of margin on a loaded host;
  - CPU cost of the capture per packet: measured by the on-board protocol only.
- Equalizer and limiter, left out of SQ-18 (reviews in `scratch/SQ-18/`):
  - the limiter threshold is set from the measured level of the AMP Pro (SQ-117), for 12 W: set it
    again once the tuning of the box is measured (`enclosure-a.toml` and its test copy);
  - `f64::round` on each sample may be a library call on ARMv7: look at it if the CPU measured
    on the board is high;
  - no `bin/` command times a test in a release build, so the host figure is an upper bound;
  - `bin/README.md` does not say that `image_check` compares the `[eq]` of the board config with
    the test copy.
- Supervisor, left out of SQ-75 (reviews in `scratch/SQ-75/`):
  - two paths of `supervise` without a test: a pid used again by another process, a second TERM
    ignored;
  - `check_supervise` (`image.py`): one broken case has no red proof of its own;
  - `SUPERVISE=<script> bin/test <worktree> update_scripts` does not reach the container.
- Forced reboot and supervisor, left out of SQ-77 (reviews in `scratch/SQ-77/`):
  - `supervise` killed inside a launch, a few milliseconds wide and without a test: `S99melosik stop`
    can miss an app about to start, or a second app can start;
  - a forced reboot whose programs fail at once, with a feeder that cannot be named: no reset. Check
    `/proc/sysrq-trigger` on the board, then `echo b` to it as the last step;
  - `stop` reads the pid file twice: a supervisor born in between gets TERM, and the app KILL;
  - `image.py` accepts an `oom_score_adj` of 0 on `supervise` itself, and an `S99melosik` that starts
    a second supervisor;
  - log reader of `supervise`: `wait` on a reader already gone, so that no job entry stays in ash
    (under 100 KB a day in a crash loop, computed); say in `system.md` that a reader stuck on a hung
    eMMC cannot be ended, one may stay per restart;
  - `test_update.sh`: bound the loop of the `sleep` stub in the maybe-fed case; no test for the
    parent check of `end_reader` nor for the subshell of `log`;
- Slot confirmation, left out of SQ-53:
  - the audio criterion is the sticky `audio_open` milestone: an output lost later is not
    seen; an `audio_ok` flag held by the output thread would close it;
  - a failing command whose pipes stay open loses its output at the deadline: keep what
    was read before;
  - once the hold is over, a stall goes unseen for up to `watchdog_s` (10 s) instead of 5 s;
  - a `mark-good` orphaned by a killed instance can run alongside the next one's, and `rauc`
    can be killed while it writes the U-Boot env (`scratch/SQ-53/notes.md`, "Notes for
    SQ-9"); the redundant env and case 5 of `scratch/SQ-9/notes.md` cover a cut write, not
    two writers.
- RAUC update, left out of SQ-9 (reviews in `scratch/SQ-9/`, debts in its `notes.md`):
  - the confirm guard can reboot during an alarm window, and an alarm due across that reboot
    is not checked to ring;
  - RAUC follows an https to http redirect: the signature and `min-bundle-version` hold, the
    URL path and version leak; the update URL must not redirect;
  - the development signing key is mounted into the build of any branch: an unreviewed
    branch can copy it into the cache; sign outside the branch's code, or one key per
    worktree;
  - the app and the update service run as root: a dedicated user with the audio, input and
    video groups;
  - a production image does not refuse the development certificate (`bin/lib/rauc.sh`,
    `bin/build`): to add with a production build target;
  - RAUC takes an equal version with another build hash; `rauc info` then `rauc install`
    download twice, so the bundle can change in between (the signature and
    `min-bundle-version` still hold);
  - `fw_setenv` with both env copies lost falls back to the built-in env, which boots
    nothing: reflash;
  - `rootfs.img` grew from 22 264 KiB to 26 076 KiB at the merge of `main`, unexplained:
    compare the rootfs file lists of both builds; `usr/bin/melosik` alone is 60.7 MB.
- Hardware watchdog, left out of SQ-57 (reviews in `scratch/SQ-57/`):
  - a hang in the kernel boot, before `S00-watchdog` starts, is not covered;
  - `seconds()` in `image.py` truncates `-t` as it does `-T`: `-t 999ms` is refused and
    `-T 22 -t 5600ms` accepted, both wrongly;
  - the KILL and `oom_score_adj` checks of `image.py` accept a commented-out line;
  - `S00-watchdog stop` kills the pidfile's PID without `-x`: a reused PID would get the KILL;
  - `CONFIG_WATCHDOG_SYSFS` is off: nothing to read in `/sys/class/watchdog`, to enable if
    the board measurements need it;
  - `S00-watchdog` sorts before `S00data` by the byte order of the ash glob (checked by
    `image.py`);
  - `docs/software/system.md` has a 107-column line in the watchdog section.
- Bench control `two_grouped_references_read_in_sync_on_their_stamps` failed once in CI
  (run 50561080397, first attempt): two reference squeezelites 3.25 ms apart on all four
  clicks, over the stamping budget of about 3 ms, with no load verdict; passed on the
  re-run. Red again on 2026-12-23 (run 51442445857): 3.15 ms. Measure the spread of that offset on the runner before widening the budget.
- Alarm deletion, left out of SQ-87 (reviews in `scratch/SQ-87/`):
  - a refused deletion clears the wait of a switch still unanswered (`view/delete.rs`, same in
    `alarm_refused` and `editor_refused`);
  - offline, the banner of the page shows under the one of the question;
  - some guards were never removed to see their test fail (P-9): list in PR #56;
- Volume banner, Back and Browse, left out of SQ-94 (reviews in `scratch/SQ-94/`):
  - on a desktop, a resized window shifts the places kept in the levels above;
  - Browse left and opened again starts at the top of its first level;
- Soft track change, left out of SQ-96 (reviews in `scratch/SQ-96/`):
  - the fade of the full background is the costly part: if the board cannot hold it, lower
    `fade-steps`, else fade the cover only;
  - the size of the stripped `melosik-bench` for armv7 is not measured;
  - whether a page off screen keeps a cover set alive is not checked: step 13 of the notes tells;
  - no test for a track without a cover arriving while another cover is awaited (the code is
    right: it shows at once); `Seen::of` copies the editor struct to read `open`, while the model
    has `editor_is_open()`;
- Alarm volume, left out of SQ-83 (reviews in `scratch/SQ-83/`):
  - an answer lost while an alarm is added leaves a duplicate;
  - a one-shot alarm copied after its time might ring on the next checked day: not checked;
  - after a failure the banner hides the Volume row until the time or the days change;
  - the two-line banner is tight at the bottom edge (shared component);
  - the hour and minute keys are hard to see without a cover behind them;
  - `rootfs.img` not measured again.
- All alarms off, left out of SQ-89 (reviews in `scratch/SQ-89/`):
  - the Alarms screen does not say that the player's switch is why every alarm shows off;
  - after an update from the previous version, saving from the editor before the first read of LMS
    sends the alarm off;
  - the alarms file is written twice per read;
  - an alarm LMS returns unreadable, right after a change, is kept one step late until the next
    read;
  - not known: what LMS does with its own ring and snooze when the switch goes off.
- Network service, left out of SQ-91 (reviews in `scratch/SQ-91/`):
  - the `wpa_cli` of `S41wifi` pings the service every 5 s: measure its CPU on the board;
  - a crowd of false access points can push real networks out of the list; known ones stay;
  - `wpa_supplicant` restarted just after a saved join: the join can end as `NoAnswer`, the state
    read next is right;
  - a failed undo given up after 60 s is repaired only at the next contact: a screen that asks, or
    the next start of the app;
- Knob volume, left out of SQ-107 (reviews in `scratch/SQ-107/`):
  - the `lms-client` skill still says the knob sends `mixer volume +N`: tooling, needs a proposal;
  - whether LMS pushes a status because of a plain `status` read is not checked on a server;
  - a status read that hangs can leave the knob dead for up to 10 s after a failure;
- Wi-Fi supervision, left out of SQ-108 (reviews in `scratch/SQ-108/`):
  - nothing starts the supervisor again once killed: a respawn line in `inittab` if the board shows
    the need;
  - while the daemon keeps failing, `wpa_cli` and the DHCP client are not checked;
  - a configuration cut after `ctrl_interface` leaves Wi-Fi down until the recovery of
    `software/system.md`: going back to the default file after repeated failures is not decided;
  - `sh S41wifi start` (without the shebang) is not recognised while the modules load;
  - a `wpa_supplicant` started by hand is not stopped by `S41wifi stop`;
  - a link lost before the DHCP lease and back at once can get its address up to 20 s late (`-A` of
    `udhcpc`);
  - two `S41wifi start` typed at the same instant can leave two supervisors;
- Wi-Fi save, left out of SQ-109 (reviews in `scratch/SQ-109/`):
  - after a restart of the app the network of a cut join is not identified: it can be saved;
  - `joined` ignores the refused removal of an older entry of the same name: the file keeps both;
  - an entry the service never removes blocks every save: seen on a real `wpa_supplicant` or not;
  - a service silent for more than 60 s just before the save of a new password, then reading its file
    again: the link is cut and the old password comes back (skip `RECONFIGURE` in that case);
  - two changes of network nobody watched within 10 s: the address of the second is shown at once;
- On-screen keyboard, left out of SQ-90 (reviews in `scratch/SQ-90/`):
  - Slint follows one touch point: with two thumbs, a letter comes late, or is lost while the first
    one is typed twice; to be judged on the board;
  - a rename made in LMS while the player is off is replaced by the player's own name at its next
    connection;
  - a rename made in LMS at the same moment as one on the screen: the late echo can win until the next
    change;
  - LMS ignores the name `0`;
  - IPv6 addresses are refused by the address field;
  - the popup may stay less than 120 ms when "123" is tapped right after a letter
    (`ui/keyboard.slint`);
  - `keep_name` leaves at shutdown without a last try to write the name (`identity.rs`);
  - the width cache of the keyboard is not seen emptied by a test when the window goes with the
    keyboard open;
- Night theme preview, left out of SQ-93 (reviews in `scratch/SQ-93/`):
  - the order of the themes is written three times (list, dots, knob): a new theme goes in all three;
  - a full settings queue drops a choice in silence, as for every setting;
  - no test covers the night Clock arriving during the slide back from the preview;
- Hublot form in the CAD, left out of SQ-110 (reviews in `scratch/SQ-110/`):
  - temperature inside at full power, to measure on the assembled radio;
  - length of the screen ribbon: measure the tail of the screen before buying it;
  - no price read yet for a few screws, the foam, the sealant, the ribbon, the USB cable and its tie;
- Source of an alarm, left out of SQ-88 (reviews in `scratch/SQ-88/`):
  - a one-off alarm turned off from another controller while it rings keeps ringing here;
  - names from `alarm playlists` and the name of the server are not composed to NFC;
  - the test LMS has no playlist folder (`bin/lib/lms_bench.sh`): no saved playlist on the bench;
- Press feedback, left out of SQ-95 (reviews in `scratch/SQ-95/`):
  - the round plate of the eye key of the keyboard also holds the counter: the eye is off its centre;
  - the walk of the screens (`tests/press.rs`) no longer sees an inert key that redraws its area, or the
    whole page, without changing the image: bound the painted area before the filter; it takes one
    frame per press, so a shorter flash passes; its failure message forgets `TouchPad`;
- Alarm across a restart and a server cut, left out of SQ-112 (reviews in `scratch/SQ-112/`):
  - after a cut of more than 300 s LMS starts the music again by itself, heard until our `stop`: only
    the player could refuse that stream;
  - a ring that crashes the app rings again at each restart, up to `alarm.ring_max_min`;
- I2S pins and limiter, left out of SQ-117:
  - no bridge image prints its I2S pins or its version: an image with the old pins cannot be told
    from its status line;
  - an Amp4 at −9.5 dBFS can reach 14 W by its datasheet: measure its level first (`audio.md`);
  - step 17 of the first power-up (Amp4) does not recall `PCM` at −16 dB for a file played from the PC;
- Choices of the human in the enclosure, left out of SQ-111:
  - clearances of 1.00 to 1.06 mm on assumed sizes (AMP Pro beside the bridge board, jack twice, feet,
    Luckfox, standby circuit): no margin for the print, to look at again with the measured sizes;
  - the comparison with the 3D model of the Luckfox is run by hand, not in the CI;
  - balance on the feet when the volume knob is pushed, strength of the USB joints: only on the print;
- Choice of the server, left out of SQ-85 (reviews in `scratch/SQ-85/`):
  - a server typed by host name and the same one found by address are two rows of the list, and going
    from one to the other empties the cover cache;
  - a server that answers over HTTP but refuses the player is kept as the choice; any HTTP service that
    gives a version passes the check;
  - the page of a server that does not answer leaves "right." alone on a line in English;
  - the covers of the old server may still show when emptying the cache fails; the "address" of a
    server is its IP for the alarms and host:port for the covers;
  - the search accepts 0.0.0.0, broadcast and multicast addresses in an answer;
  - a host name of 63 characters hides "is not answering": elide the host, not the sentence;
- Menu of an item, left out of SQ-103 (reviews in `scratch/SQ-103/`):
  - LMS may stay busy with the request of a menu that was closed;
  - "Cancel" in the confirmation of a deletion also has the list read again;
  - two `Toast` components (`components.slint`, `sheet.slint`) and two check icons to merge into one;
  - after an action, the list read again is the one on the screen at that moment, not always the one the
    action was asked on;
  - "Play" sent to Now playing does not look whether the full-screen menu is open
    (`browse_screen.rs`, `nowPlaying` branch);
  - at a change of server, an answer already in the queue is still taken for one event
    (`controller.rs`), and no test covers a request in flight at that moment;
  - between two answers, a list read again mixes old and new pages: an item can show twice or be missing
    where they meet;
  - after a refusal, a short list keeps its old rows until the server is back;
  - two neighbours with the same title and subtitle are taken for one item (`browse_screen.rs`);
  - rows LMS did not serve turn into skeletons during a reading (`window.rs`);
  - the test `a_list_that_changed_on_the_old_server_is_not_read_again` does not prove its guard; two
    cheap mutants to add: `follow_up` without the wait for the sheet, `replaces` always false;
- Battery to amp, left out of SQ-116:
  - between 3.15 and 6.6 A the XH contact is above its 3 A rating before the fuse opens;
  - 86 mm of the plus wire, from the UPS module to the holder, are sleeved but not behind the fuse;
  - the UPS module may cut when it charges the 880 µF of the amp: to see at the first voltage;
  - current at 9 V computed with the efficiency read at 21 V: to measure with the INA219;
- Network screens, left out of SQ-92 (reviews in `scratch/SQ-92/`):
  - choice of the human: only the current network can be forgotten, as in the SPEC. A saved open network
    that takes a password later fails for ever, with no keyboard and no way to forget it; a known network
    that became open (a look-alike access point) fails without saying why. Proposal: the details page for
    every known row, and the password asked when the saved protection no longer matches;
  - the end of a join can be lost or told for another in narrow cases (M3 to M5 of the code review): a
    join number in the contract would close the first;
  - a first start whose Wi-Fi service never answers keeps searching until the restart;
  - 64 rows at most, best level first: the known networks should come before the cut;
  - "The password is erased" is also said for an open network;
  - the "LMS server" page asks on the first frame of its slide, and its row in Settings has no pressed
    state (`inert: true`, `melosik-ui/ui/settings.slint`);
  - the two calls that stop the search when the screen is lost (`melosik/src/main.rs`) have no test that
    sees them disappear;
  - some invisible characters of a network name are not replaced (U+00AD, U+180E, U+2061 to U+2064,
    U+3164);
  - after a join the connected network goes to the top of the list, the mockup keeps the order: to settle
    with the choice above;
- Alarms of the usual server, left out of SQ-113 (reviews in `scratch/SQ-113/`):
  - a transfer of the player asked by the configured server is followed without a choice on the screen;
  - the name of a server is asked by discovery once per address and only the last one is kept: up to
    1 s before the first list at each change of server;
  - a stop made from another device while the player is away, or up to about 2.5 s after its return,
    cannot be told from a player LMS forgot: the ring goes on until Stop, Snooze or its end;
  - the device does not go back to the usual server by itself while the other one answers;
  - the other server is not told that its music was cut at the end of a ring: seen on the bench, LMS 9.1.2
    still shows it as playing and "Play" there does nothing until a track is chosen; "Pause" then "Play"
    was not tried;
  - the first stream of a server joined during a ring, when it comes in the same packet as the first
    message, may not be counted: the built-in sound then goes on until Stop, Snooze or its end;
- Board image after the first boot, left out of SQ-119 (reviews in `scratch/SQ-119/`):
  - one ALSA line in the log every 5 s while the bridge is unplugged;
  - `regulatory.db` is missing, so the Wi-Fi country stays the world domain;
  - on a bare board the button and knob inputs float: phantom keys, a bench config without inputs is
    needed at each boot;
  - `udhcpc` broadcasts a discover about every 3 s on the interface without a network: not examined;
  - the procedure that writes a new boot script does not have the old one saved in the form
    `fw_setenv -s` reads (`docs/software/system.md`): add it with the results of the board;
  - a try counter that is not a number never runs out; nothing writes one;
  - `bin/README.md` is behind in three places: `update_scripts` (dash, then BusyBox, in the container),
    the tag of `rauc_bundle`, the list of checks of `image`;
  - nits of the code review, findings 3 to 10 of `review-code-1.md`.
- Seen while the board played on 2026-12-25 (records in `scratch/SQ-4/notes.md`):
  - one output underrun in 107 minutes, at two track changes within 1.5 s, the second one converted from
    22.05 kHz, while a waveform started;
  - a waveform takes 11 to 19 s of the whole core (nice 19); libinput then says that touches are read
    25 to 128 ms late;
  - `SlimBrowse action with a non-scalar cmd ignored`, several times on a real library.
- Voice control, an idea of the human put aside on 2026-12-25 (💤, not to be started without them): the
  Pico Ultra W has a microphone (capture of `rv1106acodec`), NEON and an NPU never tried; playback leaves
  about 70 % of the core and 157 MB of RAM. Within reach on the board: a wake word and a few fixed commands;
  free speech needs a server at home or on line. To solve: a hole for the microphone in the enclosure,
  loud music or an alarm over the voice, privacy (off by default, a visible state).
- Alarms of the usual server, last nits of SQ-113 (`scratch/SQ-113/review-embedded-4-7ba2d20.md`):
  `docs/software/alarm.md` should say "at the end of the ring or at a change of server" about the stream
  dropped, and one `old` text of `docs/tasks/SQ-8.mut.json` is no longer in `melosik-player/src/engine.rs`.
- Editing the queue, left out of SQ-104 (reviews in `scratch/SQ-104/`):
  - two controllers that edit at the same instant can still touch the wrong track: LMS takes an index only;
  - in a queue over 2000 tracks a held track counts as lost at the first change;
  - a flick under about 100 ms that ends outside of its row is lost, as for the alarms;
  - the wait after an edit is 3 s and LMS pushed 1.3 to 2.5 s after it on the bench: check the margin on
    the human's server;
  - a push whose timestamp goes back (clock of the LMS host) is dropped, the index stays old until the next
    one (`queue.rs`, `ahead`);
  - nits: no mutant on `self.queue.ahead()` (`queue_screen.rs`), `now_playing_does_not_wait_for_ever_for_the_player_state`
    should also look at the key after the wait, a move to the same place is silent, a partly covered dashed place;
- Seen on the board on 2026-12-25 with the image of SQ-119:
  - the RP2040 bridge left the USB bus twice, at 21:13 and at 21:54, the second time without a restart;
    a power cycle of the port from Linux did not bring it back, plugging it again did. Contact or
    firmware: not known.
- Stop during a snooze, left out of SQ-115 (reviews in `scratch/SQ-115/`):
  - at night a quick double tap on the lower half shows the key then stops: the alarm does not ring
    again. As the SPEC says; to judge on the board, ignoring the key for its first 300 to 500 ms
    would do (`night.slint`);
  - a Stop refused because the alarm queue is full empties the block without a word: hold it again;
  - two fingers on the screen: no test, how Slint delivers the second one is not known;
  - nit: the comment on the order of the ring and the snooze in `melosik/src/ui.rs` is hard to read;
- Change of track, left out of SQ-122 (reviews in `scratch/SQ-122/`):
  - a next cover that fails, or that a resize drops, is not asked again before the change;
  - the prepared cover of a track removed from the queue stays until the change (about 4 MiB);
  - tracks added by the continuous shuffle of LMS: not checked;
  - `hurry` is called outside the lock (`art.rs`) and may stay armed for nothing: the next cover then
    passes once before the thumbnails; a resize and `Drop` do not call it, the cover is only later;
  - `a_cover_asked_behind_a_next_one…` (`art/tests.rs`) shares the global `TURN` with the tests that run
    beside it: a false red after 10 s is possible, read in the code, never seen;
- Display path, left out of SQ-128 (reviews in `scratch/SQ-128/`):
  - the opening of an item sheet (p95 55 ms) and of the menu (40 ms per frame on the bench, about
    67 in the app and under load) stay slow;
  - no log line tells which of the two paths runs; no scene test with text or a fractional scale;
  - a frame refused by the kernel ends the Slint loop, the app goes on without a screen, as before;
  - `cargo deny check advisories` does not look at the vendored copy: follow the releases of Slint;
- Volume banner, left out of SQ-123 (`scratch/SQ-123/review-2-6f28ba2.md`), all optional:
  - it takes the colours of the page being opened from the start of the 250 ms slide;
  - the redraw test never goes through volume 0, and the held press test counts Snooze and Stop together;
- Save of the queue, left out of SQ-105 (reviews in `scratch/SQ-105/`):
  - after "Server cannot write it" the name can belong to a playlist without a file: the next try
    asks to replace it;
  - a bench test that fails midway can leave its playlist folder in the memory of LMS until it
    restarts;
  - "Replace" touched just before the screen applies a change of server still goes to the new
    server, as any other command would (`melosik/src/controller.rs`);
- Repeat and shuffle, left out of SQ-124 (reviews in `scratch/SQ-124/`):
  - a shuffle set by another controller is known 1.3 to 2.5 s later: a command sent in between can
    name the wrong row, and LMS has no guard against it;
  - a live stream that announces a duration reads as a track, a remote track without its duration
    yet reads as live for a moment;
  - a test of `melosik-player` failed once under heavy load, green since:
    `a_decoder_given_up_as_the_stream_runs_dry_may_panic_as_it_is_dropped` (`panics.rs:179`);
  - for the human to judge on the board: in the "Playback" sheet a pressed segment looks like the
    chosen one, as the SPEC says.
- Save of the queue, second review of SQ-105 (`scratch/SQ-105/review-code-2-b64282c.md`):
  - "Replace" is not bound to its server, and two changes of server can merge in one stall of the
    UI thread (`melosik/src/ui.rs`);
  - the comparison without case misses the Greek final sigma; the bench leaves "Melosik scan"
    behind after a third save (`melosik/tests/lms_player.rs`).
- An update installs on the board, left out of SQ-130 (reviews in `scratch/SQ-130/`):
  - `image.py check --kernel-config` without `--dts`, or without either, skips the check of the
    kernel options without a word (`image.py`, near l.1281); `bin/test <worktree> image` passes
    both;
  - 2 of the 7 kernel options have a test, none has the `=m` case (`test_image.py`, near l.918),
    and the value of `mountprefix` is not looked at in a good image (near l.574);
  - `software/system.md` (near l.528) cites notes that are not in the repository;
  - `test_bundle.sh` reads the superblock with `od` in the byte order of the host: x86 and ARM only;
- Play a whole list, left out of SQ-125 (reviews in `scratch/SQ-125/`; the other findings are in
  the task files of SQ-131 and SQ-133):
  - LMS answers one request at a time: a touch right after a large folder opens may wait behind a
    page of lengths, to time on the board;
  - `browse.rs`: the bound of ten pages has no name, and a page of lengths that fails is only
    logged at debug level;
  - an artist has no header on "All songs", and the shuffle refused by Random Play is covered by
    unit tests only.
- Boot screen, left out of SQ-135 (reviews in `scratch/SQ-135/`):
  - `busybox.fragment`: `FEATURE_FANCY_SLEEP` and `FLOAT_DURATION` are on by default only; without
    them the light jumps to 50 % at once, and the host tests stay green;
  - `melosik.config`: name `CONFIG_LOGO` and `CONFIG_LOGO_LINUX_CLUT224`, and stop the build when
    the SDK no longer has the logo file: a warm build folder could keep an old one;
  - `S00backlight`: one failed read of the level ends the rise there; the size of the level file has
    no bound; no test for `trap '' HUP`, CRLF or spaces;
  - a level written by the app during the rise can be lost, and an app that reads the level at
    that moment may believe it is already right (read it once more 1 to 2 s after the start): not
    reached while the app starts 2 s after the end of the rise, margin to measure on the board;
  - `bin/README.md`: `image_check` and `update_scripts` do not name the backlight checks (needs a
    proposal).
- Standby, left out of SQ-134 (reviews in `scratch/SQ-134/`):
  - `UiCommand::Standby` has no screen that sends it yet: the menu key of D-54 will;
  - a power off from another controller ends a snooze: ask the human whether they accept it;
  - in standby the output and the amp stay powered: idle hiss and current to judge on the board;
  - when the first read of the light fails, the level is written in one go: a jump, not a fade;
  - a seek in standby in the last seconds of a track can move LMS to the next one.
- Command that sets the clock, left out of SQ-138 (reviews in `scratch/SQ-138/`):
  - how long the RTC keeps the time without 5 V is not measured: with the network time off and no
    cell, the alarm may shift;
  - `bin/README.md` does not name `test_clock.sh` among the tests of `update_scripts`.
  - `clock`: when `localtime` is missing or is not a link, a refused zone leaves the new link; the
    result of `flush` is ignored by `network`; a cut while `network on` fails leaves the network
    time on at the next start;
  - no test sees `S00data` call `zone_config` from `populate`: the test calls it directly.
- Grouped settings, left out of SQ-140 (reviews in `scratch/SQ-140/`):
  - a group whose rows were all absent would still show its title: no config leads to that today;
  - Settings reached by "back" from a page opened by a banner shows the last scroll, not the top.
  - no test for a drag that starts on a switch, nor for the scroll after a change of window size;
  - back then menu > Settings before a fling has run out: the return to the top could be lost (read
    in the code, not reproduced);
  - to fix with the About row: the test of the scroll mark "pulled past an end" proves nothing,
    since Slint already stops the list at its ends; two tests and a scene still hold row positions.
- Spinners, left out of SQ-132 (reviews in `scratch/SQ-132/`):
  - a spinner seen during a slide or behind a dialog stands still.
- State of the battery, left out of SQ-137 (reviews in `scratch/SQ-137/`):
  - no hysteresis around +50 mA: Charging and Mains may alternate at the end of a charge;
  - a gauge plugged in after the start is not bound by the kernel: nothing asks for it.
- About, left out of SQ-141 (`scratch/SQ-141/pr.md`):
  - no row for `libgcc_s`; the notices of the Rust crates are not shown, their file comes with the
    binary (SQ-153);
  - the paragraphs of a licence are wrapped to the page, their ornamental rules shortened.
- Idle turn-off, left out of SQ-143 (`scratch/SQ-143/pr.md`):
  - the behaviour in a sync group is read in the sources of LMS, not tried on the bench;
  - a player that turns itself off in a paused group takes with it the members whose "Synchronize
    Power" is on;
  - with LMS away, the end of the buffered music is looked for every 5 s only.
- Off view, left out of SQ-144 (`scratch/SQ-144/pr.md`):
  - readability at a distance and at night, redraw of the large digits: to judge on the board;
  - AM/PM on it comes with SQ-150, the battery with SQ-148, the wide layout with SQ-152;
  - some keys have no name for a screen reader (`ui/components.slint`);
  - the red line of the next alarm at night has a contrast of about 2.6 to 1: to judge on the board.
- Time settings, left out of SQ-139 (reviews in `scratch/SQ-139/`):
  - `Zones.missing` has no reader: SQ-142 shows it or removes it;
  - a zone changed over SSH is seen at the next reading of the command only;
  - a switch asked again while a step waits can put the step before the switch-off it needs: the
    step is then refused and told as failed;
  - an alarm can still be missed, untold, in the two cases of
    [software/alarm.md](software/alarm.md#time-and-rtc). The second one may be closed in the code:
    `fire_due` moves `checked` before the app is told of the change, up to 1 min later when the
    network set the clock;
  - a hung clock command is killed, not the children it started (`network on` starts ntpd).
- Bridge and supplies in any order, left out of SQ-154 (`scratch/SQ-154/pr.md`):
  - "amp first, USB next" stays the rule until the bench protocol is passed; its first step reads
    the level of /ERROR on GP10: under 2.0 V the bridge would stay silent;
  - R4 and R5 feed 1.2 mA each into a dead amp;
  - `i2c-scan` still needs the amp first, for good; so does the jumper wiring;
  - Amp4: whether it answers on I2C without clocks, and a new reference for its standby current;
  - guards on the bridge code need a change of `bin/lib/mut_json.py`, limited to `src/app`;
  - the "1.1 s" of the README for the jumpers and the Amp4 leaves out a refused rate change, 1.3 s;
  - the bench protocol reads the lines at rest only: their edges at plug-in, in BOOTSEL and at a
    forced reset, with the amp off, need an oscilloscope.
- Drawer, left out of SQ-118 (`scratch/SQ-118/pr.md`, `notes.md`):
  - 1.00 mm between the amp and the RP2040-Zero, no margin for the print: to look at in the dry
    fit;
  - grip of the jack in its printed clamp: not proved;
  - thickness of the UPS board (1.6 mm) assumed, its slit is 2.0 mm high;
  - one switch powers the amp and the Luckfox together in the closed radio: the bridge firmware
    takes care of it (SQ-154), "amp first, USB next" stays the rule until its bench protocol is
    passed;
  - front left nut of the Luckfox: 2.63 mm from the axis to a connector, the nut needs up to 2.89
    mm; to try on the bare board, this hole alone goes from above if it does not turn;
  - 0.8 mm under the head of the rear right screw of the Luckfox while the amp slides in;
  - to measure: screw heads of the Luckfox, barrel jack of the amp (not drawn), jack behind its
    ribs, lying capacitor and rear joints of the bridge board;
  - whether BOOT is needed again after the UPS module cuts by itself: not tested;
  - a drawer for the Amp4: another part, to draw if the Amp4 is chosen.
- `field-offset` 0.3.6, brought in by Slint, was withdrawn from crates.io: `cargo deny` warns
  about it. 0.3.8 is not withdrawn and Slint 1.19.1 accepts it: to try, in `src/app/Cargo.lock`.
- Rear cap, left out of SQ-156:
  - `bin/README.md` still says of `hw_cad` that overhangs "are reported, not blocking": false for the
    cap;
  - `docs_links` does not check the anchors: two dead ones were found by hand.
- A slow LMS, left out of SQ-131 (reviews in `scratch/SQ-131/`):
  - not checked on a real server: whether LMS performs later a command that ran out of time;
  - smoothness of the slide of the sheet, now at its full height from the start, to judge on the
    board.
- Light and night, left out of SQ-146 (`scratch/SQ-146/pr.md`):
  - `night.bright_lux` 200 is a starting value: to set with the sensor fitted, as well as the level
    of a page touched in the dark (8 % here, the least the panel lights at);
  - with `light_sensor.in_settings = false` the mode may be "room" while "room" is not offered:
    SQ-147 has to show something;
- Screen tests, left out of SQ-159: the guard on the list of sizes compares indices, not names
  (`every_scene_at_480x480` would run another size after a reorder of `SIZES`, green): give the
  width and the height to the macro (`melosik-ui/src/lib.rs`).
- Buttons and encoder on the bridge, left out of SQ-157:
  - snooze contacts are rated for 1 mA at least, the pull-ups give 41 to 66 uA: judge on the bench;
  - to measure at the first assembly: housing of the lead, height of the header, insulation of the
    wires, room for the fingers under the bridge.
- Verification on the PC, left out of SQ-160 (reviews in `scratch/SQ-160/`):
  - `sq_bench_needed` (`bin/verify`, `bin/lib/bench_rule.sh`) judges HEAD, not the commit verified:
    give it the SHA;
  - `bin/README.md` does not name the stubs of `taskset` and `renice` of the contract test, and
    `bin/lib/test_verify.sh` does not check that `renice` is left alone on a small machine;
  - CLAUDE.md says "a PR with a green CI (D-32)": now "with a green `merge-gate` (D-32, D-58)",
    to propose with P-14.
- Update of the bridge from the board, left out of SQ-158 (reviews in `scratch/SQ-158/`):
  - a new image is confirmed even when its bridge firmware does not work: no way back by itself;
  - the version of the bridge firmware on the About page.
- Inputs that come back, left out of SQ-161 (`scratch/SQ-161/review-code-1-8918413.md`):
  - a device back without the key of the config is tried again for ever and says so at debug only:
    log it once at warn (`melosik/src/reopen.rs`);
  - a device that lives a little over 2 s logs a `lost`/`back` pair each time: rate-limit it if logs
    ever go to `/data`.
- Battery on the screen, left out of SQ-148 (reviews in `scratch/SQ-148/`):
  - no hysteresis on the icon and the rounded percent: measure on the board how often they change;
  - the Stop block moves during a snooze when the battery words appear, a hold may be lost;
  - a silent gauge shows its "?" at night and in the off view too: to judge on the board, then align
    the SPEC;
  - the low banner hides the "server unreachable" words; slivers of what it covers show above it;
  - the start-level file is not checked in the test when `low` goes on and off;
  - during a snooze the banner names the alarm by its own time, not by the end of the snooze.
- Menu of six tiles, left out of SQ-149 (reviews in `scratch/SQ-149/`):
  - `only_the_text_that_changes_is_drawn_again` sets the title by hand and leaves the subtitle of
    Queue out: go through the model (`melosik-ui/src/tests/menu.rs`);
  - "nothing is scaled" is only certain at whole scales: at 480 the box of the cover is 106.67 px,
    the picture 107 (`docs/software/ui.md`, `ui/menu.slint`);
  - before the first answer of the server the tile says "Nothing playing", as the card of the Clock:
    a loading state is not in the SPEC;
  - SPEC, table of the menu: align the title with the shared header (120, 480 wide);
  - no French scene for `menu-network-down`, none for the close key held;
  - the line under a row is lower than its letters in `browse.slint`; the hour of the bench is drawn
    with the fallback font.
- Tests that may still fail or prove nothing on a loaded machine, read and not changed by SQ-162
  (`scratch/SQ-162/notes.md`):
  - `melosik-linux/src/gpio.rs` `a_kernel_timestamp_maps_to_the_past`: two real clocks, 10 ms apart;
  - `melosik/src/clock/tests.rs` `an_alarm_rings_while_the_command_does_not_answer`: the real 8 s
    limit of the command;
  - `melosik/src/thumbs/tests.rs` `a_thumbnail_and_a_cover_wait_for_the_same_turn`: another test can
    satisfy its wait, so it may prove nothing.
- Search (SQ-121): the last searches cannot be erased from the screen; the source picker of an alarm
  has no search. Left by the reviews:
  - a row of a plugin that says `action: none` and carries its own actions would do nothing: no such
    row seen;
  - on the screen: a last search on two lines is tight in its row, the magnifier of the keyboard
    field does nothing; no capture of a search of today nor of a dimmed "More…" row; SPEC lines 133
    and 134 still speak of a clear key and of a day.
- Date and time (SQ-142): the parsed zones stay in memory, 1 to 3 MB by estimate, to be measured on
  the board with the time the list of cities takes to open.
- Date and time, left out of SQ-142 (`scratch/SQ-142/review-ui-1-3fc6275.md`): a change that failed is
  told by a thin second line of the header, easy to miss; the SPEC lines go with SQ-150.
- Wake movement (SQ-145): at 1024×600 the time jumps near the off view, no digits are embedded for a
  side of 600; `bin/README.md` does not name the 1024×600 captures.
- LMS bench: its logs have no `player.source` lines, which would tell a late start from a real one,
  and `bin/test` cannot run a single `lms_bench` test (`scratch/SQ-166/progress.md`).
- Queue test of the LMS bench, nits of SQ-166 (`scratch/SQ-166/review-code-1-a2ce776.md`): a replay
  that succeeds stays unseen, the loop can last two minutes, the failure stays unexplained.
- Wi-Fi recovery, left out of SQ-167: no host test of the `ignore_routes_with_linkdown` line of
  `S40network`; the row "Wi-Fi connected, signal good" of the settings says nothing of whether data
  passes; a router off behind a separate access point is taken for a silent chip.
- Date and time pages, nits of SQ-165 (`scratch/SQ-165/review-code-1-e45845c.md`): unreadable zone folders
  keep an empty list until a restart, no test closes then reopens a page during a slow command, nor
  presses a key under the open menu.
- Wide layout: the background of the Clock is the image of the square stretched at every frame of a
  slide and of a cover fade; its cost is to be measured on a board with a wide screen.
- `bin/README.md:64`: the list of the sizes of the captures does not name the wide ones.
- Light sensor: `dark_lux` 2.0 and `bright_lux` 200 are starting values, to be set from readings on
  the board; the thickness of the bare board and the diameter of its wires are to be measured.
- Light sensor: no check keeps the sanding strip clear of the stop, the lips and the walls
  (`hw/cad/check_controls.py`).
- Light sensor: whether the gauge has its own GND wire on the header is to be read on a photo; no
  answer is written for a gauge wire on 3V3 nor for a lone GND shared with the 5 V return.
- Light sensor: a slot 2.95 mm high for the next print of the body waits for the human's choice.
- Wired link and kept logs, left out of SQ-173: `resolv.conf` is written by the `default.script` of
  Buildroot in place and without a lock, by two DHCP clients; a DHCP client that ends by itself
  waits for the next plug; `bin/README.md:72` does not list the two new tests. To see on the board:
  `deconfig` leaves `eth0` up.
- Track errors: when the language of the server changes, they are not recognised until the next
  connection; a radio whose status shows its programme loses the message after 5 s even when the
  music stopped; two neighbours with the same title cannot be told apart.
  No test covers the line written to the log; `controller.rs` posts the error before the status read
  in the same wake.
- Alarms: a banner at the bottom covers the key that adds an alarm almost entirely.
- Knob, left out of SQ-179: the bridge samples its contacts every millisecond and misses a step
  when both changed in between; its status line does not show their raw levels. The exact reference
  of the encoder fitted is still to be told.
- Wide screens, ringing and off view: at a height of 600 the texts other than the time take the
  embedded size below; the banner is tight between the date and the end of the snooze at 800×480;
  the wake animation with a cover is not measured on a board.
- `docs/hardware/controls.md:134-135`, limits of the knob: "A step lost in a fast turn, or a turn
  back between two detents, shifts the step of the pair that gives the notch, until the next change
  of direction at a detent" (with SQ-178).
- `src/bridge/core/src/panel.rs:14,72`: the comments on the steps of one detent do not match the
  encoder fitted.
- Knob: no test for the passage of its two settings to the counter, nor for its reset at a reopening
  (`src/app/crates/melosik/src/hardware.rs:333`).
- Wide Now playing: the cover has 3.9 times the pixels of the square one, its cost and the slide are
  not measured on a wide board; album and time texts are weak on a light cover at 800×480.
- `melosik-capture` keeps one window for all scenes: the step of a spinner in a capture changes when
  a scene is added before it.
- Wide lists: Browse home and the results of a search do not put their scroll back after a change of
  size; the place kept for the level above is in pixels; the network banner covers the last rows.
- Wide settings: the low battery banner covers the last row at the left until it is touched, and the
  theme row of Night; the text of a licence stops at half the width; a change of size under a
  sub-page does not convert the place kept for Settings.
- Wide menu: its opening is not measured on a wide board, the target is 100 ms per frame at most.
- Slot confirmation, left out of SQ-184: the automatic update could wait for the sound card and the
  screen before it installs a new version, which cannot be confirmed without them.
- Missing sound output, left out of SQ-185 (reviews in `scratch/SQ-185/`):
  - a player grouped only with rooms that are switched off is never paused;
  - an alarm that stayed silent for lack of an output leaves no message once it is over;
  - a device that lastingly refuses a setting other than the sample format passes for a missing one;
  - how close the player is to its group when it joins, before the first check of LMS, is not
    measured.
- Refusals of LMS, left out of SQ-187 (reviews in `scratch/SQ-187/`):
  - a scan that starts between the question and the save of the queue is not seen;
  - a cover without `Content-Length` cut early looks like a short image and is refused for good.
- Wide alarm editor: at 800×480 two day pills are less than 2 px apart, to judge with a finger; the
  editor has no night colours, in the square either; its « : » sits lower than the digits, in the
  square too (`editor.slint`).
- Windows of 1280×800: no glyph set is embedded for a side of 800 (`SIDES` in `build.rs`), so texts
  come out about 10 % smaller than asked; hour-long times stand 5 px from the waveform
  (`now-waveform-hours`); a sliver of the mode pill shows under the volume banner
  (`now-playing-volume`).
- Wide opened lists: the fifth row ends on the edge of the screen, so nothing shows that the list
  goes on; the toast lies across the fixed column; three covers a line leave gaps of 128 units.
- Wide grid: the speed of the scroll with five covers a line is not measured on a board.
- Wide item menu: a label longer than two lines is cut at 800×480; the rows may move when the window
  changes shape with the menu open; the time of its slide is not measured on a board.
- Wide keyboard: a letter may redraw a quarter of the window, not measured on a board.
- Keyboard, both forms: holding a letter offers no accents, the popup only repeats it (new feature).
- Rings, left out of SQ-186 (reviews in `scratch/SQ-186/`):
  - the first seconds of the built-in sound at a volume of 10 are not measured on the board;
- Measurements of the app, left out of SQ-190 (reviews in `scratch/SQ-190/`):
  - no frame of a real display was measured, nor the cost of the measurement on the board;
  - no host test covers where the calls stand in the copied backend: a `wait_mean_ms` of 0 on the
    board would show them misplaced.
- What the hardware says, left out of SQ-189 (reviews in `scratch/SQ-189/`):
  - an error of the real amp was never seen in the log: with the electrical tests of the bridge;
  - reading the serial port by hand while the app runs may trigger the warning of a silent port,
    which has no limit of one a minute (`melosik/src/amp_log.rs`, `listen`);
  - `check_status_port` of `image.py` does not look at the `KERNEL` of the rule;
  - the value of `audio.output_delay_ms` for enclosure A, once step 11 of the bridge gives it: LMS
    `playDelay` is lost with a new server or a player reset.
- Two `bin/test <wt> bin_contract` at once on one worktree empty each other's folders (left out of
  SQ-195): a `flock` around the whole suite, since its build caches bear the same name.
- Wide opened album: a long title stays on one line in the fixed column, an empty line under it
  (`opened-long-30-1280x800`), where SPEC-wide "Album open" says two lines.
- Time and date formats, left out of SQ-150: in English at 720 "Tomorrow 7:00 AM" takes two lines in
  the Alarms tile of the menu; on the Night page "10:00 PM" keeps 5 px on each side.
- LMS bench: the reference squeezelite may still lose the first track of a group, which then
  pauses and goes on by itself; its log, kept on a failure since SQ-200, will tell why.
- Kept pause (SQ-192), a track short enough to be received in full while the sound card is missing:
  by reading, the pause is sent again and holds; no bench test covers it. `software/audio.md`
  ("After 10 s") still says that LMS never pauses a track that has not started.
- Wi-Fi 6 off: the check of the image reads its files, not the parameters of the loaded module; the
  fault of the chip's firmware is reported to nobody yet: the human decides.
- Kept pause: an LMS alarm that starts while a pause is on its way is ended by it; the gap is one
  round trip wide. To close it LMS would have to tell an alarm before it starts.
- Better access point: on a single far access point a scan a minute goes on for life; scans
  are asked with the Ethernet cable plugged too; at -63 dBm without Wi-Fi 6 they may never lead to
  a move; the limit was measured in one home; after the disconnect reasons 4, 6 and 7
  wpa_supplicant returns to the same access point without a scan. A new address on a weak link
  sometimes takes half a minute: `udhcpc` rests 20 s after three requests lost.
- Discharge curve of the battery, left out of SQ-164 (reviews in `scratch/SQ-164/`):
  - loud music lowers the voltage: "low" may start early and its banner come back several times. To
    measure on the board; if confirmed, correct the voltage for the load before the curve;
  - the idle current with the backlight off is not measured: under 50 mA the app would read "mains";
  - after a lost gauge the first reading is accepted alone.
- Two failures of a volume control then a return to 0 dB that succeeds on a card still there would
  give a burst of a few tens of milliseconds (`melosik-linux/src/alsa.rs:479`): unlikely.
- Strip, queue beside the track: a flick under a tenth of a second does not scroll it, as for
  every list of a page that slides; rows stay empty until the end of a slide that leaves a Queue
  scrolled far; at 1120×400 a notice may cover the last 66 units of a long artist or album line.
  On a desktop, a mouse may leave the list "held" after a wheel turn, until the pointer leaves it.
- Guards whose text is no longer in `app.slint`, so they prove nothing: one in the `mut.json` of
  SQ-132, SQ-150 and SQ-152, two in the one of SQ-151. To write again on the code of today.
- Slint draws a path twice where two repainted areas overlap: the captures of the strip's ringing
  screen allow for it (`tests/strip/ringing.rs`).
- Strip, keys of the header on the top edge of the glass: the enclosure of such a device must let
  a finger reach them.
- Lists in columns: on a change of shape Browse returns to its first line when no row is remembered
  (less than a line lost). Each row of Queue and Alarms carries one more clip in the square: compare
  a scroll of the Queue page on the board with the image before.
- Two tolerances for the same rounding of a scroll place, 0.01 and 0.002 of a row
  (`ui/columns.slint`, `ui/browse.slint`): one is enough.
- Keyboard: no way to type an accent, at any size. To be asked to the human.
- Strip keyboard: 13 units across and 10 down between two keys answer to nothing, as the validated
  drawing has it. To judge with a finger; the touch areas could meet in the middle of the gap.
- Alarm editor: "Once" and "Delete alarm" are on the strip only; the square and the wide forms do
  not have them.
- `image` profile in a container of 14 GB with four jobs: the app and the tools are linked side by
  side with LTO and the build is killed, before SQ-215 as after; one job passes. To correct in
  `bin/build` if the image is built one day on a small machine.
- Start time, memory in use and frame rate of an image after SQ-215, to compare with `0.2547.0`.
- Strip albums: eight covers a line against five in the wide form; the frames presented while the
  grid scrolls are not measured on a board.
- Brightness keys: the panel does not show the night level while "+" or "−" of the night is pressed,
  as it does while the slider is dragged. To judge on a screen, square included.
- Licence text on a strip: one column at the left, the right half stays empty.
- `LevelKey` (brightness) and `VolumeKey` (alarm volume) are twins, one repeats while held and the
  other does not: one component with a flag would do.
- `PlacedList.keep-in-view()` and its comment: Slint 1.19.1 brings a list back into its bounds by
  itself when only the content shrinks. To check on each of its callers, then remove both.
- Strip, after a change of shape: a scrolled list keeps its first rows, not its exact place, and an
  open sheet keeps the small cover made for the first shape until it is opened again.
- Strip, scenes over Now playing that load no queue: their pane is empty, or in English in the
  French captures. The app fills it; only these captures are poorer.
- The electronics of the UPS module do not tell of a cell that leaves: the radio is cut at
  once.
- Key of the jack: 1.00 mm from the UPS module, without margin for the print; if the module does not
  go in, file the back of the key.
- Built-in sound whose hardware volume refuses until its end: the music stays in software until the
  next opening of the output, thus quieter than asked.
- M4A, left out of SQ-220 (limits in `software/audio.md`):
  - ADTS keeps its gap between two tracks;
  - an empty box lost in the middle of a box that others follow is still refused;
  - Ogg Vorbis and Opus have no seek test on the bench;
  - opening parses the kept header again at each try, about nine times its size in all when the
    network is slower than the parsing: how long it holds the audio thread is to be measured on the
    board with a header of 750 KB.
- Alarms and the clock, left out of SQ-221 (reviews in `scratch/SQ-221/review/`):
  - missed alarm: a clock that lost the time (1970) rings a one-shot alarm on its way, then is set
    **forward**: the alarm stays off and its real time goes by;
  - missed alarm: the clock is set back while the app is stopped after an early ring, and the app
    starts within ten minutes after the real time: closing it means saving more state;
  - the RTC wake, and the time the RTC keeps without the 5 V, were never tried on the board.
  - rings once too often: the clock is set back while a one-shot alarm rings early, the app stops
    and starts again more than ten minutes after the real time: the alarm rings but stays on, and
    rings again the next day (`use_up_one_shots` is only called by `fire_due`);
  - a clock set back by 30 min is tested by hand only (`melosik-alarm/tests/early_ring.rs` has 2 h);
  - the WARN "lose unsaved settings" of a stop does not name the alarms (`melosik/src/ready.rs`).
- Alarm editor and covers, left out of SQ-224 (reviews in `scratch/SQ-224/review/`):
  - missed alarm: an alarm turned on elsewhere, rung and gone off between two lists read here was
    never seen on, so it stays off when its time is changed here;
  - `alarm update` on an id LMS no longer has is untested on the bench (add an `lms_bench` case);
  - a cover found on the disk at the end of a rest counts as an answer of the server;
  - the scroll mark cannot be seen where it passes over the white Delete key of a row swiped open.
- Slow pages, left out of SQ-228 (reviews in `scratch/SQ-228/review/`):
  - giving up a page does not stop LMS: how many slow menus left in a row it bears is unknown, to
    be watched on the board;
  - another controller changed the queue just before an order from here: between the answer to the
    order and its push, an edit works on the rows of before it (already so before SQ-228);
  - "Shuffle" of a whole list may still hold the edits of the queue for 3 s.
- Inserts of the top (SQ-227): say in `hardware/enclosure-a.md` which way worked, once the human
  has set the six of them; measure the iron, the key, and the back of the sensor to the top of its
  wire.
- Licences, before the first published image ([software/system.md](software/system.md)):
  - human: the archives of the Wi-Fi driver and of U-Boot also hold the Wi-Fi firmware, whose vendor
    states no licence, and the binary programs of Rockchip. D-35 accepts the firmware in the images
    only: confirm that the source archives may hold both, or have them taken out;
  - texts a crate keeps outside its root and `LICENSES/` are absent from the notices of the crates;
  - `sources.sh` is run on the image that is published, from an empty Cargo cache once;
  - the build covers the whole workspace, the notices only `-p melosik`: a feature enabled by a
    tool of the workspace could link a crate the file does not name, and `--check` would not see
    it, since it compares the script with itself.
- Confirmation of a known version, left out of SQ-230 (reviews in `scratch/SQ-230/review/`):
  - a counter that moves once after `running`, then stops within the 5 s, is confirmed all the
    same; the watchdog stops the app afterwards;
  - the read of `confirmed.toml` has no time limit: with a `/data` that no longer answers nothing
    is confirmed, and the guard restarts the board after 5 min.
- HE-AAC, left out of SQ-223 (reviews in `scratch/SQ-223/`):
  - the first opening of the decoder on an AAC-LC track took 41 ms on the board, for an output that
    holds 40: to be measured, first and following tracks, on the `decoder opened` line of the log;
    if each one is that long, open off the audio thread;
  - a radio that starts in AAC-LC and turns to HE-AAC without a new stream stays without treble;
  - an AAC-LC track that cannot be read from its packet 2 to 4 is refused at once, where the first
    packets used to play;
  - files with channel configuration 0 are still refused;
  - packets refused after a full decode in HE-AAC v2, two out of three, cost more than the sound of
    a step (24 ms for 21, computed): the sound may break, the app goes on; no such file was made;
  - in a file damaged almost everywhere, a good packet alone may start the 30 s of the alarm again,
    or stop the built-in sound for a moment: very narrow, and it ends with the file;
  - the case of the LMS bench waits for P-19 (`scratch/SQ-223/bench-case.patch`).
- Page slides, left out of SQ-97 (reviews in `scratch/SQ-97/`):
  - the levels of Browse do not slide: decided with the frame rates of the board;
  - the alarm editor and the dialogs show at once, without a slide;
  - the first frame of a page is not timed on its own;
  - if the slides are under 40 fps on the board: lighten them (backdrop, shade of the menu, cover
    shadow) before thinking of removing them;
  - the skeleton of Browse has the place of an icon, not that of the rows with covers;
  - `QueueScreen::scrolled` ignores the scroll while the page leaves: after a slide turned round the
    rows in view can be out of date for a moment;
  - a tap on a row accepted late can turn the Queue away as it opens;
  - no test proves that the page under the menu is not drawn during a slide;
  - the Queue being read shows a skeleton, not the spinner of SPEC section 4;
  - no capture shows the alarm volume page in the middle of a slide;
- Menu of an item, left out of SQ-102 (reviews in `scratch/SQ-102/`):
  - "Don't search for title artwork" never run on a real LMS;
  - a command with a value that is not text or a number is dropped without a log; the arguments are
    cloned for each entry; `has_menu()` clones for a list;
- Night mode, left out of SQ-84 (reviews in `scratch/SQ-84/`):
  - `backlight.min_percent` above 20 without `night.max_percent` refuses the start (the message
    names both keys): take the larger of the two as the default;
  - `Zoned::now` runs on the io thread at every event; the alarm reads its zone off it;
  - a knob notch during a blocked backlight write follows the state from before the write;
  - in French at 720×720, "noir." stays alone on the second line of the Night theme note;
  - if the board shows the lit screen above `dark_lux` on the sensor: ignore the readings while a
    touch or an alarm lights it;
  - some guards were never removed to see their test fail (P-9): said in PR #55;
  - the two calls to `no_screen()` in `melosik/src/main.rs` have no test: without one of them, the
    first notch of the knob is lost again on a board without a screen;
  - no capture shows the settings row with the red theme chosen;
  - dark red on black is 3.22:1, enough for large text only: the date and the next alarm in thin
    strokes stay pale, worst at 480×480. To judge on the real screen, in the dark;
- Waveform levels, left out of SQ-81 (reviews in `scratch/SQ-81/`):
  - no guard was removed to see its test fail (P-9): list in PR #54;
  - Vorbis peaks at 1876 KiB for the codebooks of the decoder, over the 1 MiB of the task: accepted;
  - a file whose server closes the connection cleanly mid-track counts as whole, so its levels
    are kept short; a connection reset has no test of its own;
  - an alarm that LMS rings and the local copy does not hold does not stop an analysis;
  - `folder.rs`: the entry count is one too high after an overwrite, so the eviction may come a
    file early; a nice 19 refused is only logged;
  - `headers.rs`: a file full of zeros is skipped one byte at a time, an `ftyp` box of 8 bytes
    shifts the parse by 4;
  - the 64 KiB kept by the HTTP client are assumed, not measured;
- Waveform, left out of SQ-80 (reviews in `scratch/SQ-80/`):
  - its pixels are painted again every second, as the bar's: elapsed and progress are fields of
    `NowData` with the texts; out of it, only a new bar would repaint the area;
  - `SeekArea` has no accessible role or label, as the seek bar before it;
  - the bars not played yet are about 2.2:1 on a light cover (`--wave-off`,
    `design/ui/kit/kit.css:35`): a design question, after the look at one metre;
  - a test comment says 80.03 s for 80.02 s (`melosik-ui/src/lib.rs:1701`).
- UI, left out of SQ-7:
  - the "Playing" card of Now Playing wraps on two lines (cosmetic);
  - the Next alarm card shows no station: `LocalAlarm` keeps no station name (SQ-52);
  - the queue tap and the "+" have no accessible label: add them with an accessibility layer;
  - the knob moves the volume by 2 % a notch, a guess: the SPEC gives no step;
  - the battery percent is only logged: the SPEC has no battery state;
  - the armv7 binary is 199.6 MB stripped with every glyph at every size (D-38): measure
    the page cache and the start-up time on the board; dropping the 1080 px side is the
    lever (`software/ui.md`, "Text outside the embedded glyphs");
- Glyphs, left out of SQ-54 (reviews in `scratch/SQ-54/`):
  - the server host shown in the UI comes from the config and is not composed;
  - the glyph test rebuilds its `distinct` set on every pass of its loop (`text.rs`).
  - the binary pushes one UI update a second even when nothing changed, and sees a resize up
    to a second later: measure the idle CPU on the board (`scratch/SQ-47/notes.md`);
- Bridge firmware, after the bench run (`src/bridge/README.md`): TAS5756M standby around 0x0D
  and 0x28 and in `power_down` once step 17 settles the bit; a persistent MA fault re-enables
  the amp every 8 s; a retime whose mute failed and whose divider then timed out returns
  `NotApplied`, not `Failed`, and leaves the amp muted, and a host back at the previous rate
  after a `NotApplied` leaves `APPLIED_RATE` at 0 until the next rate change (both need core 1
  stalled 20 ms to 1 s); the armed panic magic is not checked after a RUN pin, picotool or
  SYSRESETREQ reset (step 1); a host pause that keeps alt 1 open counts an underrun (yellow
  flash).
- Bridge supervision: two corrupted reads in a row of one register still give Reset (about
  one every 3 to 4 h of playback on the breadboard): count a confirmed mismatch as a failed
  check and reset only when the next check confirms it, once a Reset counter over 1 h at
  48 kHz on a soldered harness shows it matters; read back right after an
  Output write; count lost iso packets and ring underruns; the I2C recovery busy-waits up to
  about 2.4 ms on core 0 (yield between pulses or move the amp loop to a lower-priority
  executor if board clicks line up with I2C errors); `enable_stream_endpoints()` pokes
  USB_DPRAM through the PAC around embassy-usb 0.6 (revisit on a bump); `i2s::start` takes 8
  arguments under an allow; the `amplifier()` doc counts "2 x (1 + registers)" transfers,
  one error register too many for the TAS5756M.
- Bridge lines, left out of SQ-101 (reviews in `scratch/SQ-101/`):
  - read `0x6D` in the line check, PLL bit masked, once its value after a start is measured;
  - an amp that resets while it plays may play at 0 dB for up to about 0.3 s; about 1 s unmuted
    without clocks if core 1 stops: listen on the board, then decide;
  - an amp that resets after every passing check is set up again every 300 to 600 ms, with no
    growing delay (`control.rs`, `Reset`);
  - the hold-off of the /ERROR task and the panic handler of the scan tool have no host test;
  - `hw/bridge-board/README.md`, last check of J1: "pins 1 and 40 swap" can be read as a second
    swap; say that with pin 1 at the front, the two formulas and the table give the same place.
  - a rate change that never applies would leave `d`, `c` or `t` without an answer, and a later
    `bootsel` unread: check that the watchdog ends that state (SQ-106).
- Bridge bench protocol: check the AMP Pro screw terminal polarity with the meter (minus to
  header pin 6) rather than the board marking; bound step 14's second fault (amp powered
  within 10 s); step 14's "amp stops answering": move the wire in one motion at low volume,
  and say "no START while SDA is held low"; add the Amp4 supply (jack, 12 to 24 V, polarity
  to check) before step 17 is run on an Amp4; I2C error rate and SDA/SCL rise time with a
  soldered harness (0.8 to 1 % of tries fail on the breadboard with the I2S clocks on); 0x7C
  lock time at 9.0 V, after a rate change and with the 2.2 kOhm pull-ups.
- `docs/hardware/bench-log.md`: the PLL lock run at `00b628d` used the 4.7 kOhm pull-ups and
  the 430 us read-back holds for `a7ea089` only; "under a magnifier" and "2.2 kOhm measured"
  are not in the bench notes; the error table counts failed tries, not failed reads; the
  2 mA window is missing from the cycle description.
- Concept page budget: no bridge line, 292 EUR against the bill of materials' 295 EUR
  (republish only on request).
- Bridge: a real pid.codes VID:PID before any distribution (the udev rule and the image check
  follow `USB_VID`/`USB_PID` of the firmware); the bridge buffer latency measured on the bench
  goes into LMS `playDelay` (`software/audio.md#output-delay`) and the group sync budget
  (SQ-40).
- `bin/verify` prints the bridge advisories even when `src/app` is absent.
- Bridge serial diagnostics, left out of SQ-70 and SQ-71 (reviews in `scratch/SQ-71/`):
  - `t` reads `0x7C` again after its samples: a clock or PLL error raised during the test can
    answer `none` today (`src/bridge/core/src/command.rs:230`);
  - `TRANSFER_MS` (43 ms, `command.rs:12`) follows `I2C_TIMEOUT` and `bus::TRIES` by a comment
    only: a compile-time assert in the firmware, or a longer timeout lets `t` pass the
    watchdog with green host tests;
  - `src/bridge/README.md`: repeat a `none` or one-channel answer when `i2c-failed` grew during
    the test; the 119-column line 59;
  - the writes of `c` are single tries, on purpose: retry only if the bench shows failures.
- Audio on the board, left out of SQ-5 (reviews in `scratch/SQ-5/`):
  - power order in the enclosure: the bridge drives I2S and booster pin 11 into an unpowered
    AMP Pro. The bridge board (SQ-100) has series resistors on all of them, which protect the
    RP2040; no limit is published for the amp. BCLK and LRCLK run from boot: in the finished
    radio, stop them while no amp answers, or guarantee that the amp is powered first; board
    check 10 of SQ-5 on that board;
  - `image.py`: the "USB_VID and USB_PID not found" branch has no broken case and
    `BRIDGE_MAIN` cannot be overridden (around line 595); the comment "otg would never take
    the host role" states a board fact not checked (around line 861);
  - "Nothing else on the board uses ALSA" (`enclosure-a.toml`) is checked nowhere: another
    client holding the bridge while the output is closed delays the next sound, the alarm
    included, by 5 s retries;
  - `software/audio.md` "On-board validation" lacks the pause with `close_idle_s` and the
    power order; `src/bridge/README.md` lines 33 and 169 are wrapped badly (one at 110
    columns);
  - `bin/README.md` does not list the audio image checks (tooling: through PROPOSALS);
  - a click when pausing, before the output closes: a fade-out in the app if check 5 hears it.
- Start of a group on the bench (SQ-163), left by the review, all in
  `melosik/tests/lms_player.rs`: windows read late still mark the run `[bench-load]` when Melosik
  restarted too, so a defect of Melosik that comes and goes could end green on the second run; the
  wiring of its restarts from the group has no host test.
