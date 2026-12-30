use std::io::{self, BufRead, BufReader, Write};

use slint::private_unstable_api::re_exports::BitmapGlyph;

use crate::pixels;

#[path = "../../build/pixels.rs"]
mod build;
use build::{Error, Glyphs, extract};

/// A glyph spaced and cut in lines as slint-build writes it.
fn slint_glyph(width: usize, height: usize, literal: &str) -> String {
    let len = width * height;
    format!(
        "sp :: BitmapGlyph {{\n   x : 64i16 , y : - 128i16 , width : {width}i16 , height : {height}i16 , \
         x_advance : 300i16 , data : sp :: Slice :: from_slice ({{\n    \
         static DATA : [u8 ; {len}usize] = * b\"{literal}\" ;\n     & DATA }}\n  ) , }}\n "
    )
}

fn slint_table(glyphs: &[String]) -> String {
    format!(
        "glyph_data : sp :: Slice :: from_slice ({{\n  static GDATA : [sp :: BitmapGlyph ;\n  \
         {}usize] = [{}] ;\n  & GDATA }}\n ) , }}\n , ",
        glyphs.len(),
        glyphs.join(", ")
    )
}

/// The code left, the numbers of the shapes and the pixels.
fn moved(source: &str) -> Result<(String, Vec<i16>, Vec<u8>), Error> {
    let (mut code, mut shapes, mut bytes) = (Vec::new(), Vec::new(), Vec::new());
    let mut glyphs = Glyphs::new(&mut shapes, &mut bytes);
    extract(source.as_bytes(), &mut code, &mut glyphs)?;
    assert_eq!(glyphs.finish()?.0, bytes.len());
    let shapes = shapes.chunks(2).map(|n| i16::from_le_bytes([n[0], n[1]]));
    Ok((String::from_utf8(code).unwrap(), shapes.collect(), bytes))
}

fn pixels_of(width: usize, literal: &str) -> Vec<u8> {
    moved(&slint_table(&[slint_glyph(width, 1, literal)]))
        .unwrap()
        .2
}

fn refused(source: &str) -> String {
    let error = moved(source).unwrap_err();
    let message = error.to_string();
    // The form a build script prints.
    assert_eq!(format!("{error:?}"), message);
    assert!(message.contains("build/pixels.rs"), "{message}");
    assert!(message.contains("docs/software/ui.md"), "{message}");
    message
}

#[test]
fn the_glyphs_leave_the_code_and_the_rest_stays() {
    let source = format!(
        "fn before () {{ }}\n{}{}{}const NAME : & [u8] = b\"Cantarell\" ;\n",
        slint_table(&[slint_glyph(3, 2, "ab\\xffcde"), slint_glyph(0, 0, "")]),
        slint_table(&[]),
        slint_table(&[slint_glyph(1, 2, "\\0c")]),
    );
    let (code, shapes, bytes) = moved(&source).unwrap();
    assert_eq!(bytes, b"ab\xffcde\0c");
    assert_eq!(
        shapes,
        [
            [64, -128, 3, 2, 300],
            [64, -128, 0, 0, 300],
            [64, -128, 1, 2, 300]
        ]
        .concat()
    );
    let table = |count: usize, call: &str| {
        format!(
            "glyph_data : sp :: Slice :: from_slice ({{\n  static GDATA : [sp :: BitmapGlyph ; \
             {count}usize] = crate::pixels::table({call}) ;\n  & GDATA }}\n ) , }}\n , "
        )
    };
    assert_eq!(
        code,
        format!(
            "fn before () {{ }}\n{}{}{}const NAME : & [u8] = b\"Cantarell\" ;\n",
            table(2, "0, 0"),
            table(0, "2, 6"),
            table(1, "2, 6"),
        )
    );
}

#[test]
fn every_byte_comes_back_from_its_escape() {
    let all: Vec<u8> = (0..=255).collect();
    assert_eq!(pixels_of(256, &all.escape_ascii().to_string()), all);
    let hexadecimal: String = all.iter().map(|b| format!("\\x{b:02X}")).collect();
    assert_eq!(pixels_of(256, &hexadecimal), all);
    // The compiler shortens the zeros, and a digit may follow.
    assert_eq!(pixels_of(8, r#"\0\t\n\r\"\\\'7"#), b"\0\t\n\r\"\\'7");
}

#[test]
fn the_print_follows_the_values_of_the_pixels() {
    let print = |literal| {
        let mut glyphs = Glyphs::new(io::sink(), io::sink());
        let table = slint_table(&[slint_glyph(2, 1, literal)]);
        extract(table.as_bytes(), io::sink(), &mut glyphs).unwrap();
        glyphs.finish().unwrap()
    };
    assert_eq!(print("ab"), print("\\x61b"));
    assert_eq!(print("ab").0, print("ba").0);
    assert_ne!(print("ab").1, print("ba").1);
}

#[test]
fn the_cut_in_lines_does_not_matter() {
    let glyphs = [slint_glyph(2, 1, "; "), slint_glyph(1, 1, "]")];
    let table = slint_table(&glyphs);
    let (_, shapes, bytes) = moved(&table).unwrap();
    assert_eq!(bytes, b"; ]");
    let one_line = table.replace('\n', " ");
    let cut = table.replace(" : ", "\n:\n\n").replace("- 128", "-\n128");
    for other in [&one_line, &cut, &format!("{one_line}{one_line}")] {
        let (_, other_shapes, other_bytes) = moved(other).unwrap();
        assert!(other_shapes.starts_with(&shapes));
        assert!(other_bytes.starts_with(&bytes));
    }
    // Two tables on one line are both read.
    assert_eq!(moved(&one_line.repeat(2)).unwrap().2, b"; ]; ]");
}

#[test]
fn a_code_written_in_another_way_is_refused() {
    let table = slint_table(&[slint_glyph(2, 1, "ab"), slint_glyph(1, 1, "c")]);
    assert!(refused("fn no_glyph () { }\n").contains("no glyph in"));
    // A table under another name, alone then beside a known one.
    let other = table.replace("GDATA", "TABLE");
    assert!(refused(&other).contains("outside of a table"));
    assert!(refused(&format!("{table}{other}")).contains("outside of a table"));
    for (from, to, expected) in [
        ("2usize] = [", "2u32] = [", "`usize` expected at `u32"),
        ("2usize] = [", "3usize] = [", "`,` expected at `]"),
        ("2usize] = [", "1usize] = [", "`]` expected at `,"),
        ("[u8 ;", "[u16 ;", "`u8` expected at `u16"),
        ("y : -", "top : -", "`y` expected at `top"),
        ("64i16", "64i32", "`i16` expected at `i32"),
        ("64i16", "64000i16", "`i16` expected at `64000i16"),
        ("64i16", "left", "`i16` expected at `left"),
        ("* b\"", "* include_bytes!(\"", "`b\"` expected at `include"),
        ("& DATA", "DATA . as_slice ()", "`&` expected at `DATA"),
    ] {
        let message = refused(&table.replacen(from, to, 1));
        assert!(message.contains(expected), "{expected}: {message}");
    }
}

#[test]
fn pixels_that_do_not_add_up_are_refused() {
    let one = |glyph: String| refused(&slint_table(&[glyph]));
    let length = one(slint_glyph(3, 1, "ab"));
    assert!(length.contains("a glyph of 3 bytes has 2"), "{length}");
    let size = one(slint_glyph(2, 1, "ab").replace("height : 1", "height : 2"));
    assert!(size.contains("2 by 2 has 2 pixels"), "{size}");
    let negative = one(slint_glyph(0, 0, "").replace("width : 0", "width : - 1"));
    assert!(negative.contains("-1 by 0 has 0 pixels"), "{negative}");
    let unknown = one(slint_glyph(1, 1, "\\u{41}"));
    assert!(unknown.contains("unknown escape \\u"), "{unknown}");
    let cut = one(slint_glyph(1, 1, "\\x4"));
    assert!(cut.contains("\\x escape"), "{cut}");
}

#[test]
fn a_cut_code_is_refused() {
    let table = slint_table(&[slint_glyph(3, 1, "ab\\0"), slint_glyph(0, 0, "")]);
    let start = table.find("static GDATA").unwrap() + "static GDATA".len();
    let end = table.find("] ;\n  & GDATA").unwrap() + 1;
    for cut in start..end {
        refused(&table[..cut]);
    }
    moved(&table[..end]).unwrap();
}

#[test]
fn a_full_disk_is_reported_as_such() {
    struct Full;
    impl Write for Full {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::from(io::ErrorKind::StorageFull))
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::from(io::ErrorKind::StorageFull))
        }
    }
    let table = slint_table(&[slint_glyph(1, 1, "a")]);
    let error = extract(table.as_bytes(), io::sink(), &mut Glyphs::new(Full, Full)).unwrap_err();
    assert!(matches!(error, Error::Io(_)), "{error}");
    assert!(error.to_string().starts_with("glyph pixels: "), "{error}");
    assert!(Glyphs::new(Full, Full).finish().is_err());
}

#[test]
fn a_table_reads_the_shapes_and_the_pixels_of_the_files() {
    const COUNT: usize = 700;
    let out = std::path::Path::new(env!("OUT_DIR"));
    let shapes = std::fs::read(out.join("shapes.bin")).unwrap();
    let bytes = std::fs::read(out.join("pixels.bin")).unwrap();
    let mut end = 0;
    let count = shapes.len() / 10;
    let mut check = |first: usize, glyphs: &[BitmapGlyph]| {
        for (glyph, shape) in glyphs.iter().zip(shapes[10 * first..].chunks(10)) {
            let read = [glyph.x, glyph.y, glyph.width, glyph.height, glyph.x_advance];
            assert_eq!(read.map(i16::to_le_bytes).concat(), shape);
            let size = glyph.width as usize * glyph.height as usize;
            assert!(glyph.data.as_slice() == &bytes[end..end + size]);
            end += size;
        }
        end
    };
    let mut pixel = 0;
    for first in (0..count - COUNT).step_by(COUNT) {
        pixel = check(first, &pixels::table::<COUNT>(first, pixel));
    }
    for first in count - (count - 1) % COUNT - 1..count {
        pixel = check(first, &pixels::table::<1>(first, pixel));
    }
    assert_eq!(pixel, bytes.len());
}

fn numbers<const N: usize>(text: &str) -> [usize; N] {
    let numbers = text.split(|c: char| !c.is_ascii_digit());
    let numbers: Vec<_> = numbers.filter_map(|n| n.parse().ok()).collect();
    numbers[..N].try_into().unwrap()
}

/// The generated files of this very build: the tables follow each other without a hole, up to
/// the last glyph, and no glyph nor pixel is left in the source.
#[test]
fn the_generated_code_carries_no_glyph() {
    let out = std::path::Path::new(env!("OUT_DIR"));
    let shapes = std::fs::read(out.join("shapes.bin")).unwrap();
    let sizes: Vec<usize> = shapes
        .chunks(10)
        .map(|s| {
            let side = |i| usize::from(u16::from_le_bytes([s[i], s[i + 1]]));
            side(4) * side(6)
        })
        .collect();
    let (mut tables, mut count, mut pixel, mut literals) = (0, 0, 0, 0);
    for file in ["app.rs", "glyph_subsets.rs"] {
        for line in BufReader::new(std::fs::File::open(out.join(file)).unwrap()).lines() {
            let line = line.unwrap();
            assert!(!line.contains("BitmapGlyph {"), "{file}: {line}");
            if let Some(at) = line.find("b\"") {
                literals += line.len() - at;
            }
            if let Some(at) = line.find("static GDATA") {
                let [len, first, start] = numbers(&line[at..]);
                assert_eq!((first, start), (count, pixel), "{file}: {line}");
                pixel += sizes[count..count + len].iter().sum::<usize>();
                count += len;
                tables += 1;
            }
        }
    }
    assert!(tables > 100 && count > 1000, "{count} glyphs in {tables}");
    assert_eq!(count, sizes.len());
    // The names of the families and one small texture stay.
    assert!(literals < 64 * 1024, "{literals} bytes of byte strings");
}
