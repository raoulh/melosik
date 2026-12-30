//! The embedded glyphs, read from the two files of the build script (see build/pixels.rs).
#![allow(unsafe_code)]

use slint::private_unstable_api::re_exports::{BitmapGlyph, Slice};

/// Read by the compiler only, to build the tables.
const SHAPES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/shapes.bin"));
const FIELDS: usize = 5;

/// The number of pixels, given by the build script.
const LEN: usize = match usize::from_str_radix(env!("GLYPH_PIXELS_LEN"), 10) {
    Ok(len) => len,
    Err(_) => panic!("GLYPH_PIXELS_LEN is not a number"),
};

// The assembler puts the pixels in the object without the compiler ever reading them: with
// include_bytes!, each target costs 2 GB more, spent on copies of the block in the crate metadata.
// The compiler does not follow the file: without the print of its content in this text, an
// incremental build would keep the old pixels under the new tables, and draw wrong letters.
// "a" alone is allocated and read-only; %progbits because @ starts a comment on ARM.
std::arch::global_asm!(
    ".pushsection .rodata.melosik_glyph_pixels, \"a\", %progbits",
    ".globl melosik_glyph_pixels",
    ".type melosik_glyph_pixels, %object",
    "melosik_glyph_pixels:",
    concat!(".Lmelosik_glyph_pixels_", env!("GLYPH_PIXELS_PRINT"), ":"),
    concat!(".incbin \"", env!("OUT_DIR"), "/pixels.bin\""),
    ".size melosik_glyph_pixels, . - melosik_glyph_pixels",
    ".if . - melosik_glyph_pixels - {len}",
    ".error \"pixels.bin does not hold GLYPH_PIXELS_LEN bytes\"",
    ".endif",
    ".popsection",
    len = const LEN,
);

unsafe extern "C" {
    #[link_name = "melosik_glyph_pixels"]
    static PIXELS: [u8; LEN];
}

/// Called by the generated code, in the initializer of a static: the `N` glyphs from `first`, whose
/// pixels start at `pixel`. A glyph out of the files stops the build.
pub(crate) const fn table<const N: usize>(first: usize, mut pixel: usize) -> [BitmapGlyph; N] {
    let mut glyphs = [const {
        BitmapGlyph {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
            x_advance: 0,
            data: Slice::from_slice(&[]),
        }
    }; N];
    let mut i = 0;
    while i < N {
        let shape = (first + i) * FIELDS;
        let (width, height) = (field(shape + 2), field(shape + 3));
        let len = width as usize * height as usize;
        glyphs[i] = BitmapGlyph {
            x: field(shape),
            y: field(shape + 1),
            width,
            height,
            x_advance: field(shape + 4),
            data: Slice::from_slice(pixels(pixel, len)),
        };
        pixel += len;
        i += 1;
    }
    glyphs
}

const fn field(i: usize) -> i16 {
    i16::from_le_bytes([SHAPES[2 * i], SHAPES[2 * i + 1]])
}

const fn pixels(start: usize, len: usize) -> &'static [u8] {
    assert!(start <= LEN && len <= LEN - start);
    // SAFETY: the block holds LEN bytes, as the assembler checks, is never modified, and the
    // glyph is inside.
    unsafe { std::slice::from_raw_parts((&raw const PIXELS).cast::<u8>().add(start), len) }
}
