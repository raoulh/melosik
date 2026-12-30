//! The pixels of the embedded glyphs, in one constant (see build/pixels.rs).

const LEN: usize = include_bytes!(concat!(env!("OUT_DIR"), "/pixels.bin")).len();

// The bytes themselves, not a reference to them: each codegen unit would then carry its own copy.
static ALL: [u8; LEN] = *include_bytes!(concat!(env!("OUT_DIR"), "/pixels.bin"));

/// Called by the generated code, in the initializer of a static only.
pub(crate) const fn glyph(start: usize, len: usize) -> &'static [u8] {
    ALL.split_at(start).1.split_at(len).0
}
