<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="logo/svg/transparent/melosik-horizontal-blanc.svg">
    <img src="logo/svg/transparent/melosik-horizontal-marine.svg" alt="Melosik" width="420">
  </picture>
</p>

<p align="center">
  An open-source network radio and alarm clock for
  <a href="https://lyrion.org/">Lyrion Music Server</a>, successor to the Squeezebox Radio.
</p>

> **Status: early prototype.** The hardware and the UI are designed and documented.
> The application is not written yet, so there is nothing to run.

## What it is

- **One app, player and controller.** A single Rust application acts as a Lyrion Music
  Server (LMS) player, with streaming, decoding, audio output and sync. It is also the
  controller: browsing, now playing and alarms. It replaces squeezelite and Jive.
- **Any Linux.** Board-specific hardware such as the audio output, buttons, sensors and
  screen is described in a config file, not in the code. The same app runs on a desktop.
- **Touch UI.** Built with [Slint](https://slint.dev/), designed first for a square
  720×720 screen and able to adapt to other sizes.
- **A real alarm clock.** A proper speaker and amplifier, and a backup battery: the local
  alarm still rings without mains power, network or server.
- **Off-the-shelf parts.** Commercial modules in a 3D-printed enclosure.

The first prototype is enclosure A, built on a Luckfox Pico Ultra W (Rockchip RV1106,
256 MB of RAM).

## Repository layout

| Path | Contents |
|---|---|
| [`docs/`](docs/README.md) | documentation: hardware, software, UI design, decisions, tasks |
| [`hw/`](hw/README.md) | enclosure plans, CAD and acoustics |
| [`src/`](src/README.md) | the application (`src/app/`) and the board system image (`src/system/`) |
| [`bin/`](bin/README.md) | build and test scripts; every tool runs in a container |
| [`logo/`](logo/README.md) | logo files |

The on-screen labels of the UI mockups and the concept screenshots are still in French; their
translation is tracked in [SQ-43](docs/tasks/SQ-43.md).

## License

Melosik is free software, released under the
[GNU General Public License v3.0 or later](LICENSE).
