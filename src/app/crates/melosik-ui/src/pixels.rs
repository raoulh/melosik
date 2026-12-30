//! The pixels of the embedded glyphs, in one block of read-only data (see build/pixels.rs).
#![allow(unsafe_code)]

/// The size of the file, given by the build script.
const LEN: usize = match usize::from_str_radix(env!("GLYPH_PIXELS_LEN"), 10) {
    Ok(len) => len,
    Err(_) => panic!("GLYPH_PIXELS_LEN is not a number"),
};

// The assembler puts the file in the object without the compiler ever reading it: with
// include_bytes!, each target costs 2 GB more, spent on copies of the block in the crate metadata.
// "a" alone is allocated and read-only; %progbits because @ starts a comment on ARM.
std::arch::global_asm!(
    ".pushsection .rodata.melosik_glyph_pixels, \"a\", %progbits",
    ".globl melosik_glyph_pixels",
    ".type melosik_glyph_pixels, %object",
    "melosik_glyph_pixels:",
    concat!(".incbin \"", env!("OUT_DIR"), "/pixels.bin\""),
    ".size melosik_glyph_pixels, . - melosik_glyph_pixels",
    ".popsection",
);

unsafe extern "C" {
    #[link_name = "melosik_glyph_pixels"]
    static PIXELS: [u8; LEN];
}

/// Called by the generated code, in the initializer of a static: a glyph out of the block stops
/// the build.
pub(crate) const fn glyph(start: usize, len: usize) -> &'static [u8] {
    assert!(start <= LEN && len <= LEN - start);
    // SAFETY: the block holds LEN bytes, written by the same run of the build script, never
    // modified, and the glyph is inside.
    unsafe { std::slice::from_raw_parts((&raw const PIXELS).cast::<u8>().add(start), len) }
}
