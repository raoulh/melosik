# src/

The project code. The tree below follows
[architecture.md](../docs/software/architecture.md#crates).

```
src/
├── app/                    Cargo workspace of the app
│   ├── Cargo.toml          workspace, shared dependency versions, lints
│   ├── crates/
│   │   ├── melosik-core/       shared types, messages between threads, Clock
│   │   ├── melosik-slimproto/  SlimProto encoding, no input/output
│   │   ├── melosik-hal/        hardware traits, debouncing, fakes
│   │   ├── melosik-player/     audio engine, SlimProto player session
│   │   ├── melosik-lms/        JSON-RPC, Cometd, SlimBrowse, discovery
│   │   ├── melosik-alarm/      local alarms
│   │   ├── melosik-ui/         Slint UI, theme, layouts
│   │   ├── melosik-config/     config file, options, state files
│   │   ├── melosik-linux/      Linux adapters: sysfs, evdev, GPIO, RTC, ALSA
│   │   ├── melosik-net/        sockets: SlimProto, HTTP, Cometd, discovery
│   │   ├── melosik/            the binary: wiring, threads, logging, watchdog
│   │   └── melosik-testkit/    test helpers: fake clock, LMS container, squeezelite
│   ├── tools/
│   │   ├── bench/              melosik-bench, Slint benchmark
│   │   └── capture/            melosik-capture, headless screenshots
│   └── config/
│       └── desktop.toml        example config for a desktop without hardware
├── bridge/                 Cargo workspace of the RP2040 USB to I2S bridge
│   ├── core/                   melosik-bridge-core: UAC1, feedback, ring, amp
│   │                           registers; no hardware, tested on the host
│   └── firmware/               melosik-bridge: embassy firmware, thumbv6m-none-eabi
└── system/                 Buildroot external tree: defconfigs, app package,
    │                       rootfs overlays, device trees, RAUC configuration
    └── melosik/
        └── enclosure-a.toml    config of the enclosure A board, installed as
                                /etc/melosik/melosik.toml
```

- `app/`: Rust (D-14), portable to any Linux (D-15). Nothing specific to Rockchip or to a
  board: no `/dev` path, GPIO number or sound card name in the code. Everything is tested on
  the host and in CI, without a board ([tests.md](../docs/software/tests.md)).
- `bridge/`: firmware of the RP2040 that turns the board's USB audio into I2S for the amp
  (D-30). Wiring, build and the bench protocol: [bridge/README.md](bridge/README.md).
- Configs: schema and examples in [config.md](../docs/software/config.md). Both example
  files are parsed by the tests of `melosik-config`.
- `system/`: the only Rockchip-specific place. Built in a container only. The kernel and
  U-Boot come from the Luckfox SDK.
- The hardware (enclosure, drawings, bill of materials) is in [../hw/](../hw/), not here.

Documentation: [../docs/software/](../docs/software/README.md).
