# Melosik logo

Logo files for the Melosik project. SVG files are the source; PNG files are rendered from them.

## Colours

| Name         | Background | Text      | Waveform  |
|--------------|------------|-----------|-----------|
| marine       | `#14213D`  | `#FFFFFF` | `#FFFFFF` |
| marine-ambre | `#14213D`  | `#FFFFFF` | `#FFB224` |
| noir-ambre   | `#111318`  | `#FFFFFF` | `#FFB224` |
| ardoise      | `#5B7691`  | `#FFFFFF` | `#FFFFFF` |
| clair        | `#EEF1F4`  | `#14213D` | `#14213D` |

## Files

- `svg/icon/`: app icon, rounded square, no text (512 x 512).
- `svg/horizontal/`: icon and wordmark side by side, on a solid background.
- `svg/stacked/`: icon above the wordmark, on a square solid background.
- `svg/transparent/`: the same three layouts with no background, in `blanc`,
  `blanc-ambre` (for dark backgrounds), `marine` and `noir` (for light backgrounds).
  `melosik-mark-*` is the waveform alone.
- `png/`: the same files as PNG. Icons come in 16, 32, 48, 64, 128, 256 and 512 px.
- `favicon.ico`: marine icon, 16 to 64 px.

## Usage in a README

```html
<p align="center">
  <img src="logo/svg/horizontal/melosik-horizontal-marine.svg" alt="Melosik" width="420">
</p>
```

For a header that follows the GitHub light or dark theme:

```html
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="logo/svg/transparent/melosik-horizontal-blanc.svg">
  <img src="logo/svg/transparent/melosik-horizontal-marine.svg" alt="Melosik" width="420">
</picture>
```

## Notes

The letters and the waveform are drawn as strokes, with no font dependency.
The two faded bars of the waveform use 45% opacity.
