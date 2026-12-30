use std::io::{self, BufRead, BufReader, Read, Write};

use crate::pixels;

#[path = "../../build/pixels.rs"]
mod build;
use build::{Error, Pixels, extract};

/// A glyph spaced and cut in lines as slint-build writes it.
fn slint_glyph(len: usize, literal: &str) -> String {
    format!(
        "sp :: BitmapGlyph {{\n  x : 0i16 , width : {len}i16 , data : sp :: Slice :: from_slice ({{\n    \
         static DATA : [u8 ; {len}usize] = * b\"{literal}\" ;\n     & DATA }}\n  ) , }}\n , "
    )
}

/// The code left and the bytes moved.
fn moved(source: &str) -> Result<(String, Vec<u8>), Error> {
    let (mut code, mut bytes) = (Vec::new(), Vec::new());
    let mut pixels = Pixels::new(&mut bytes);
    extract(source.as_bytes(), &mut code, &mut pixels)?;
    let len = pixels.finish()?;
    assert_eq!(len, bytes.len());
    Ok((String::from_utf8(code).unwrap(), bytes))
}

fn refused(source: &str) -> String {
    let message = moved(source).unwrap_err().to_string();
    assert!(message.contains("build/pixels.rs"), "{message}");
    assert!(message.contains("docs/software/ui.md"), "{message}");
    message
}

#[test]
fn the_pixels_leave_the_code_and_the_rest_stays() {
    let source = format!(
        "fn before () {{ }}\n{}{}{}const NAME : & [u8] = b\"Cantarell\" ;\n",
        slint_glyph(3, "ab\\xff"),
        slint_glyph(0, ""),
        slint_glyph(2, "\\0c"),
    );
    let (code, bytes) = moved(&source).unwrap();
    assert_eq!(bytes, b"ab\xff\0c");
    let glyph = |width: usize, call: &str| {
        format!(
            "sp :: BitmapGlyph {{\n  x : 0i16 , width : {width}i16 , data : sp :: Slice :: from_slice ({{\n    \
             crate::pixels::glyph({call}) }}\n  ) , }}\n , "
        )
    };
    assert_eq!(
        code,
        format!(
            "fn before () {{ }}\n{}{}{}const NAME : & [u8] = b\"Cantarell\" ;\n",
            glyph(3, "0, 3"),
            glyph(0, "3, 0"),
            glyph(2, "3, 2"),
        )
    );
}

#[test]
fn every_byte_comes_back_from_its_escape() {
    let all: Vec<u8> = (0..=255).collect();
    let literal = all.escape_ascii().to_string();
    assert_eq!(moved(&slint_glyph(256, &literal)).unwrap().1, all);
    let hexadecimal: String = all.iter().map(|b| format!("\\x{b:02X}")).collect();
    assert_eq!(moved(&slint_glyph(256, &hexadecimal)).unwrap().1, all);
    // The compiler shortens the zeros, and a digit may follow.
    let literal = r#"\0\t\n\r\"\\\'7"#;
    assert_eq!(
        moved(&slint_glyph(8, literal)).unwrap().1,
        b"\0\t\n\r\"\\'7"
    );
}

#[test]
fn the_cut_in_lines_does_not_matter() {
    let glyph = "BitmapGlyph { data : { static DATA : [u8 ; 2usize] = * b\"; \" ; & DATA } }";
    let (code, bytes) = moved(glyph).unwrap();
    assert_eq!(bytes, b"; ");
    assert_eq!(
        moved(&glyph.replace("static DATA ", "static DATA\n ")).unwrap(),
        (code.clone(), bytes.clone())
    );
    assert_eq!(
        moved(&glyph.replace(" & DATA", "\n & DATA")).unwrap(),
        (code, bytes)
    );
}

#[test]
fn a_code_written_in_another_way_is_refused() {
    let glyph = slint_glyph(2, "ab");
    assert!(refused("fn no_glyph () { }\n").contains("0 glyphs"));
    // Pixels under another name, in every glyph then in one of two.
    let other = glyph.replace("DATA", "PIXELS");
    assert!(refused(&other).contains("1 glyphs in the generated code, 0 with"));
    assert!(refused(&format!("{glyph}{other}")).contains("2 glyphs in the generated code, 1 with"));
    for (from, to) in [
        ("[u8 ;", "[u16 ;"),
        ("2usize", "2u32"),
        ("* b\"", "* include_bytes!(\""),
        ("& DATA", "DATA . as_slice ()"),
    ] {
        let message = refused(&format!("{}{}", glyph.replace(from, to), "\n".repeat(20)));
        assert!(
            message.contains("unreadable pixels at `static DATA"),
            "{message}"
        );
    }
}

#[test]
fn pixels_that_do_not_add_up_are_refused() {
    let length = refused(&slint_glyph(3, "ab"));
    assert!(length.contains("Some(3) bytes has 2"), "{length}");
    let unknown = refused(&slint_glyph(1, "\\u{41}"));
    assert!(unknown.contains("unknown escape \\u"), "{unknown}");
    let cut = refused(&slint_glyph(1, "\\x4"));
    assert!(cut.contains("\\x escape"), "{cut}");
}

#[test]
fn a_cut_code_is_refused() {
    let glyph = slint_glyph(3, "ab\\0");
    let start = glyph.find("static DATA").unwrap() + "static DATA".len();
    let end = glyph.find("& DATA").unwrap() + "& DATA".len();
    for cut in start..end {
        refused(&glyph[..cut]);
    }
    moved(&glyph[..end]).unwrap();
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
    let error = extract(
        slint_glyph(1, "a").as_bytes(),
        io::sink(),
        &mut Pixels::new(Full),
    )
    .unwrap_err();
    assert!(matches!(error, Error::Io(_)), "{error}");
    assert!(error.to_string().starts_with("glyph pixels: "), "{error}");
    assert!(Pixels::new(Full).finish().is_err());
}

fn number(text: &str, field: &str) -> usize {
    let value = text[text.find(field).unwrap() + field.len()..].trim_start_matches([' ', ':']);
    let digits = value.find(|c: char| !c.is_ascii_digit()).unwrap();
    value[..digits].parse().unwrap()
}

/// The generated files of this very build: each glyph has its pixels in the binary file, one
/// after the other without a hole, and the source holds none.
#[test]
fn the_generated_code_carries_no_pixels() {
    const CALL: &str = "crate::pixels::glyph(";
    let out = std::path::Path::new(env!("OUT_DIR"));
    let (mut glyphs, mut calls, mut end, mut literals) = (0, 0, 0, 0);
    for file in ["app.rs", "glyph_subsets.rs"] {
        let mut shape = 0;
        for line in BufReader::new(std::fs::File::open(out.join(file)).unwrap()).lines() {
            let line = line.unwrap();
            if let Some(at) = line.find("b\"") {
                literals += line.len() - at;
            }
            if line.contains("BitmapGlyph {") {
                glyphs += 1;
            }
            if line.contains("width") && line.contains("x_advance") {
                shape = number(&line, "width") * number(&line, "height");
            }
            if let Some(at) = line.find(CALL) {
                let call = &line[at + CALL.len()..];
                let (start, len) = call[..call.find(')').unwrap()].split_once(", ").unwrap();
                assert_eq!(start.parse(), Ok(end), "{file}: {line}");
                assert_eq!(len.parse(), Ok(shape), "{file}: {line}");
                (calls, end) = (calls + 1, end + shape);
            }
        }
    }
    assert!(glyphs > 1000, "{glyphs} glyphs");
    assert_eq!(calls, glyphs);
    // The names of the families and one small texture stay.
    assert!(literals < 64 * 1024, "{literals} bytes of byte strings");
    let mut file = Vec::new();
    let mut pixels = std::fs::File::open(out.join("pixels.bin")).unwrap();
    pixels.read_to_end(&mut file).unwrap();
    assert_eq!(file.len(), end);
    assert!(pixels::glyph(0, end) == file);
    assert!(pixels::glyph(end / 2, 99) == &file[end / 2..][..99]);
}
