# Cover art fixtures

Progressive JPEGs of a smooth gradient, for the memory bound of the art thread
(`tests/art_memory.rs`, `src/art/tests.rs`): the side and sampling put each one just under or
over the size that a progressive decode may reach (`docs/software/ui.md`, "Art thread").

| File | Size | Sampling |
|---|---|---|
| `progressive-444-2048.jpg` | 2048² | YCbCr 4:4:4, refused |
| `progressive-444-1896.jpg` | 1896² | YCbCr 4:4:4, the largest square kept |
| `progressive-cmyk-1712.jpg` | 1712² | CMYK 1×1, the largest square kept |
| `progressive-420-2048.jpg` | 2048² | YCbCr 4:2:0, kept |

Generated with ImageMagick 7.1.2, from this directory:

```
g='gradient:#203040-#e0a060'
magick -size 2048x2048 $g -interlace JPEG -sampling-factor 1x1 -quality 75 progressive-444-2048.jpg
magick -size 1896x1896 $g -interlace JPEG -sampling-factor 1x1 -quality 75 progressive-444-1896.jpg
magick -size 1712x1712 $g -colorspace CMYK -interlace JPEG -sampling-factor 1x1 -quality 75 \
  progressive-cmyk-1712.jpg
magick -size 2048x2048 $g -interlace JPEG -sampling-factor 2x2 -quality 75 progressive-420-2048.jpg
```
