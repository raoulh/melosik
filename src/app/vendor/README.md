# Copies of published crates

Taken by `[patch.crates-io]` in `src/app/Cargo.toml` in place of the crates.io ones.

## i-slint-backend-linuxkms

Slint's display backend without a window system.

| | |
|---|---|
| Version | 1.19.1, from <https://crates.io/crates/i-slint-backend-linuxkms/1.19.1> |
| SHA-256 of the `.crate` file | `8d422c55c4b1b564d5622edfbb99036a68b558dbfee3f48257cc11c6cd4ba105` |
| License | Slint's own, `GPL-3.0-only` for us; texts in `LICENSES/` |
| Left out | `Cargo.lock`, unused in a dependency |

The commit that added the folder holds the crate untouched, so `git diff` from it shows our
changes alone.

### Our changes

The published software renderer draws straight into the DRM buffers. Their memory is
write-combined, so reading it back to blend is very slow, and with three buffers in turn it draws
the whole page again at every frame, because it only knows buffers one or two frames old. Slint's
Skia renderer already draws in ordinary memory first; the software one does not.

- `renderer/sw.rs`: on such a display, `render_and_present` draws through `melosik-scanout`,
  which holds the logic and its tests; `render_to_pixels` returns what it drew. Without
  write-combined memory, or with `SLINT_KMS_NO_SHADOW_BUFFER` set, the published path runs.
- `renderer/sw.rs`, same function: on both paths, a `melosik_scanout::frames::FrameTimer` takes
  the time to draw the frame and the time to present it, for `log.metrics`. It does nothing
  unless the app asked for the measurements.
- `Cargo.toml`: the dependency on `melosik-scanout`, enabled by `renderer-software`.
- `renderer/sw/tests.rs`: the new field. These tests do not run here: they need
  dev-dependencies that the published manifest leaves out.

The files keep their upstream formatting and warnings: rustfmt and clippy skip the copy, which
is not a member of the workspace. The line coverage and cargo-mutants skip it too, and
`coverage-exclude.txt` and `.cargo/mutants.toml` say so. cargo-deny checks its license. The copy
has no registry source, so `cargo deny check advisories` does not look at it: watch Slint's
releases. Its dependencies are still checked.

### At the next Slint version

Cargo ignores a patch whose version is not the one asked for, with a warning only: a Slint
upgrade that forgets this folder builds the published crate. The test
`crates/melosik-scanout/tests/vendor_patch.rs` then fails on `Cargo.lock`.

1. Look at `renderer/sw.rs` of the new version. If it draws in ordinary memory by itself, only the
   `FrameTimer` calls are left to apply: drop the rest of `crates/melosik-scanout`. To delete this
   folder and the `[patch.crates-io]` and `exclude` lines, `log.metrics` needs another place to
   count the frames.
2. Replace the folder by the new published crate without its `Cargo.lock`, check its
   SHA-256 against crates.io, and commit it untouched.
3. Apply our changes again from the diff of the old copy, and update this page.
4. In `Cargo.lock`, the package must have no `source` line and there must be no `[[patch.unused]]`
   (both tested), and nothing new but what the Slint upgrade brings.
