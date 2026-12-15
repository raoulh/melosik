# src/

The project code. The tree below is the contract of SQ-1
([architecture.md](../docs/software/architecture.md#crates)); SQ-2 creates the workspace and
SQ-4 the system tree. Folders appear with the task that fills them.

```
src/
├── app/                    Cargo workspace of the app (SQ-2)
│   ├── Cargo.toml          workspace, shared dependency versions, lints
│   ├── crates/
│   │   ├── melosik-core/       shared types, messages between threads, Clock
│   │   ├── melosik-slimproto/  SlimProto encoding, no input/output (SQ-20)
│   │   ├── melosik-hal/        hardware traits, debouncing, fakes (SQ-22)
│   │   ├── melosik-player/     audio engine, SlimProto player session (SQ-20, SQ-21)
│   │   ├── melosik-lms/        JSON-RPC, Cometd, SlimBrowse, discovery (SQ-6)
│   │   ├── melosik-alarm/      local alarms (SQ-8)
│   │   ├── melosik-ui/         Slint UI, theme, layouts (SQ-7)
│   │   ├── melosik-config/     config file, options, state files (SQ-22)
│   │   ├── melosik-linux/      Linux adapters: sysfs, evdev, GPIO, RTC, ALSA (SQ-22, SQ-20)
│   │   ├── melosik-net/        sockets: SlimProto, HTTP, Cometd, discovery (SQ-6, SQ-20)
│   │   ├── melosik/            the binary: wiring, threads, logging, watchdog
│   │   └── melosik-testkit/    test helpers: fake clock, LMS container, squeezelite
│   ├── tools/
│   │   ├── bench/              melosik-bench, Slint benchmark (SQ-3)
│   │   └── capture/            melosik-capture, headless screenshots (SQ-7)
│   └── config/
│       └── desktop.toml        example config for a desktop without hardware
└── system/                 Buildroot external tree (SQ-4): defconfigs, app package,
    │                       rootfs overlays, device trees, RAUC configuration
    └── melosik/
        └── enclosure-a.toml    config of the enclosure A board, installed as
                                /etc/melosik/melosik.toml
```

- `app/`: Rust (D-14), portable to any Linux (D-15). Nothing specific to Rockchip or to a
  board: no `/dev` path, GPIO number or sound card name in the code. Everything is tested on
  the host and in CI, without a board ([tests.md](../docs/software/tests.md)).
- Configs: schema and examples in [config.md](../docs/software/config.md). Both example
  files are parsed by the tests of `melosik-config`.
- `system/`: the only Rockchip-specific place. Built in a container only. The kernel and
  U-Boot come from the Luckfox SDK. The Dockerfile of the Rust toolchain goes where SQ-2
  places it.
- The hardware (enclosure, drawings, bill of materials) is in [../hw/](../hw/), not here.

Documentation: [../docs/software/](../docs/software/README.md).
