---
id: SQ-3
feature: prototype-a
repos: [melosik]
branch: sq-3-slint-bench
base: main
depends: [SQ-2]
agent: implementer
complexity: high
review: [reviewer]
skills: [slint-ui, rust-app, luckfox-bsp]
mutation: false
status: todo
---

# SQ-3 — Slint 720×720 benchmark on the Pico Ultra W

## Context
The RV1106G3 has a single Cortex-A7 core and no GPU. The CPU renders the UI and also decodes
the audio. No public Slint benchmark exists on these chips.

Before writing the screens, two things must therefore be measured at 720×720: sliding a full
page, and scrolling a list with cover art. Below about 40 fps, the project moves to the
RK3566, which has a Mali GPU.

The UI must also adapt to the screen size (D-16). The tokens are multiplied by a scale
computed at launch. In software rendering, this affects fonts: the embedded glyphs are
pre-rendered at the sizes used in the `.slint` files. The benchmark measures what each
approach costs.

The benchmark runs on the original Luckfox image, so as not to wait for the Buildroot image
(SQ-4). To be checked: if SQ-2 shows that the binary cannot run on this image (libc), the
benchmark waits for SQ-4, and the orchestrator adds this dependency.

## Contract
Rendering rules without a GPU (`../design/ui/SPEC.md`, section 5):

- the background blur is precomputed;
- only opaque surfaces move;
- no animated zoom or rotation of the cover art;
- allowed: full-page slide, short fades.

Decision threshold: `../concept/index.html`, section "À trancher", item "La fluidité sans
GPU". UI scale and the font pitfall: `../software/architecture.md`, section "UI
adaptable".

## Work
1. Write a benchmark app, `melosik-bench` in `src/app/tools/bench/`
   (`../software/architecture.md`, section "Crates"), in software rendering on LinuxKMS. First check that the Luckfox image exposes the RGB screen
   through DRM (`/dev/dri/card0`). If it does not, go through a custom Slint platform whose
   software rendering writes to `/dev/fb0`, and note it.
2. Provide scenes, each launched by a command-line option:
   - sliding a full 720×720 page to the next one (fixed image background and texts);
   - scrolling a list of 50 rows of 100 px, with already downscaled cover art thumbnails;
   - scrolling a grid of cover art in 3 columns;
   - the clock alone at rest, where the expected CPU load is low.
3. Count frames per second and time per frame (mean and 95th percentile). Write the results to
   a CSV file and to the console, and record the CPU load during each scene.
4. Replay the same scenes while a 44.1 kHz FLAC decode runs to a null ALSA device, to measure
   the effect of decoding on a single core. The load comes from a command-line decoding tool,
   or from squeezelite as a reference load. It is for the benchmark only, never for the
   product (D-17).
5. Fonts and scale. Measure two variants, with the memory, the binary size and the time per
   frame of each:
   - embedded glyphs, with the sizes of the planned scales declared at compile time;
   - fonts read at run time (the `software-renderer-systemfonts` feature).
6. Also render the clock scene at another square size (480×480 or 1080×1080) with the same
   scale, as an off-screen capture on the host, to check that nothing is fixed in pixels.
7. Write the measurement protocol for the human, in the PR and in `../software/ui.md`,
   new section "Measurements": copying the binary, commands, duration, what to report.
8. Embed the Cantarell font, as the SPEC requires.

## Out of scope
- The real screens of the SPEC (SQ-7) and the LMS client (SQ-6).
- Any optimization of the kernel or the image.

## Done criteria
- `bin/build` produces the benchmark for the host and for armv7. On the host, the scenes run
  without error, in a 720×720 window or off-screen.
- A capture of the clock exists at 720×720 and at the other square size, with no overflow.
- On-board validation, by the human (state ⏸ on the board):
  - the protocol results are recorded in `../software/ui.md`, font variants included;
  - a decision proposal is written for `docs/DECISIONS.md`: the RV1106 is enough, or the
    project must move to the RK3566. It also proposes the font strategy. The decision stays
    with the human.

## Expected tests
- On the host, in off-screen mode, each scene runs N frames and produces a well-formed CSV.
- The computation of the scale from the screen size has its unit tests.
- Command: `bin/test .wt/SQ-3-melosik`.

## References
- `../design/ui/SPEC.md`, `../software/ui.md`, `../software/architecture.md`,
  `../hardware/cpu-display.md`
- Slint, backends and renderers:
  https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backends_and_renderers/
- Slint, fonts: "Font Handling" page of the guide, https://docs.slint.dev/
- Pico Ultra RGB screen: https://wiki.luckfox.com/Luckfox-Pico-Ultra/RGB-Screen
