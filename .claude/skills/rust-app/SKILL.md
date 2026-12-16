---
name: rust-app
description: Use to write, review, build or test the Rust code of the Melosik app (Cargo workspace in src/app/, crates without input/output, adapters behind traits with their fakes, hardware config, UI/network/audio threads, errors, logs, blocking coverage, mutants, licenses, cross builds x86_64, aarch64 and armv7).
---

# Rust app: rules and pitfalls

Principle: the app is portable to any Linux (D-15) and fully tested in CI (D-18). Anything
that cannot be proven on the host is delivered with an on-board validation protocol for the
human. Agents have no access to the physical board.

References: [architecture.md](../../../docs/software/architecture.md) (requirements, proposed
crates, config, threads, tests; contract after SQ-1), [DECISIONS.md](../../../docs/DECISIONS.md)
(D-14 to D-18). Neighboring skills: slint-ui (UI), lms-client (SlimProto, LMS), luckfox-bsp
(image).

## Build and tools

- Cargo workspace in `src/app/`. Cargo is never run on the host: only through `bin/build` and
  `bin/test`, in the project container (pinned stable Rust). Exact commands set by SQ-2.
- A new dependency is justified in the PR: license, maturity, armv7 support, size. Licenses
  must stay compatible with the project's GPL-3.0-or-later (D-21).
- Before writing code that uses a library, read its docs for the pinned version (Context7 or
  docs.rs), not from memory.

## Code rules

- **Logic without input/output.** Protocols, state machines, config, alarm, scale
  computation: pure functions or structures driven by messages. No socket, file, system clock
  or thread in these crates.
- **Input/output behind traits**, with a fake for each: network, audio output (ALSA, memory,
  file), controls (evdev, GPIO line, keyboard), sysfs, RTC, clock. Linux adapters stay thin:
  what remains in them is only tested on the board.
- **Nothing board-specific in the code.** No `/dev` or `/sys` path, GPIO number, sound card
  name or key code hard-coded: everything comes from the config or the command-line options. A
  missing section disables the feature; a missing device disables it and logs it; a malformed
  config stops the app with a message that names the key.
- **UI thread never blocked**: no network, disk or decoding on it. State reaches it by
  messages posted into the Slint loop.
- **Audio thread never blocked by the network or the UI**: it reads a buffer; no allocation
  or contended lock in its loop. A gap in the sound is worse than a dropped frame.
- **No busy wait**, no tight polling: a single A7 core on the RV1106.
- **No `unwrap` or `expect` outside tests**, except for an invariant proven locally and
  written as a comment on the line. No `panic!` on data coming from the network, a file or
  the config.
- **Typed errors** per crate (one enum per domain); the binary aggregates and logs them. A
  network error leads to a reconnection, not a stop.
- **Structured logs**, levels respected, bounded rate: nothing per frame or per audio frame.
  On the board, they go to RAM or to the data partition, never to the rootfs.
- Comments in English, the why and the pitfalls only; decisions in `docs/`; no task ID or
  note to an agent (CLAUDE.md, "Comments").

## Tests

| Level | Content |
|---|---|
| Unit | each logic crate: nominal cases, limits, corrupted data |
| Adapters | simulated sysfs in a temporary folder, fake evdev, GPIO and audio output |
| Integration | LMS in a container: the player plays to a file output compared to a reference; the controller follows the state; reference squeezelite for sync |
| UI | screenless captures at several sizes (slint-ui skill) |
| Board | protocols run by the human, outside CI |

- Clock injected wherever time matters: alarm, reconnection, sync. No test sleeps or depends
  on real time.
- Deterministic tests: no shared fixed port, no implicit order between tests, data in a
  temporary folder.
- Coverage measured on the whole workspace, **blocking** (proposed: 90 % of lines, then never
  decreasing; threshold set by SQ-1). Proposed tool: cargo-llvm-cov (options `--workspace`,
  `--fail-under-lines`, `--ignore-filename-regex`, checked against its doc; exact command set
  by SQ-2). Every exclusion is listed one by one, with its reason.
- Mutants on the logic crates (`slimproto`, player state, `lms-client`, `melosik-alarm`);
  proposed tool cargo-mutants, exact command set by SQ-2. A surviving mutant needs a test or a
  justification.
- Dependency licenses and security advisories in CI; proposed tool cargo-deny, exact command
  set by SQ-2.
- Cross builds in CI: x86_64, aarch64 and armv7 hard-float, standard Rust targets. The remote
  CI only calls `bin/`: a local green is a CI green (SQ-23).

## Pitfalls

- **uClibc**: the RV1106 SDK toolchain would be uClibc (to be checked), a tier 3 Rust target
  without a precompiled standard library. Proposed: glibc or musl built by Buildroot (SQ-2,
  SQ-4). Do not work around it in a task.
- **256 MB of RAM**: audio buffers and caches bounded and sized; no full-image copy per frame;
  check the release binary size (embedded fonts included).
- **A single core**: one more worker thread speeds up nothing; it adds context switches.
  Prefer async for the network.
- **Read-only rootfs**: write only in the data folder given by the config (data partition,
  `$XDG_DATA_HOME` on a desktop). Atomic write (temporary file then rename): a mains cut must
  corrupt no state.
- **Alarm**: the local alarm sound must start without network, without LMS and on battery.
  Any change that touches the alarm or the audio engine retests it.
