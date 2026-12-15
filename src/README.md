# src/

The project code. Nothing exists yet: the organization below is proposed and will be fixed by
task SQ-1 (software contract), then SQ-2 (Rust toolchain) and SQ-4 (system).

```
src/
├── app/        Cargo workspace of the app: LMS player, controller, Slint UI,
│               physical controls, local alarm; config examples
├── system/     Buildroot external tree: defconfigs, app package, board config,
│               rootfs overlays, device trees, RAUC configuration
└── tools/      optional development tools (Slint benchmark, screenshots, LMS fixtures)
```

- `app/`: Rust (D-14), portable to any Linux (D-15). The proposed crates are in
  [architecture.md](../docs/software/architecture.md#proposed-crate-split); SQ-1
  decides them. Nothing specific to Rockchip or to a board: no `/dev` path, GPIO number or
  sound card name written in the code. Everything is tested on the host and in CI, without a
  board.
- Configs: an example for a desktop (window, default audio output, keyboard) in `app/`, and
  the Pico Ultra W config in `system/`, placed in `/etc/melosik/` by the image. Exact
  locations fixed by SQ-1 and SQ-22.
- `system/`: the only Rockchip-specific place. Built in a container only. The kernel and
  U-Boot come from the Luckfox SDK.
- The hardware (enclosure, drawings, bill of materials) is in [../hw/](../hw/), not here.

Documentation: [../docs/software/](../docs/software/README.md).
