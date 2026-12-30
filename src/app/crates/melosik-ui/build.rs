use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use swash::FontRef;
use swash::scale::{Render, ScaleContext, Source};
use swash::zeno::Format;

#[path = "build/pixels.rs"]
mod pixels;
use pixels::{Glyphs, Shape};

// Font sizes of the SPEC tokens (px at 720×720) and the planned scales: 400 px (a centered
// square 400 px high, as on 1000×400), 480 px (480×480, 800×480 and the 1280×400 strip, whose
// scale is close), 720 and 1080 px. A size outside this list is drawn from the nearest one.
const BASE_SIZES: [f32; 7] = [28.0, 32.0, 34.0, 36.0, 40.0, 80.0, 200.0];
const SIDES: [f32; 4] = [400.0, 480.0, 720.0, 1080.0];
// A wide screen 600 px high shows its largest digits from the glyphs of 480 px, a fifth smaller,
// without a size of their own. The other texts lose less than they would cost here.
const SIDES_OF_DIGITS: [f32; 5] = [400.0, 480.0, 600.0, 720.0, 1080.0];

const FONT: &str = "fonts/Cantarell-VF.otf";

// A size only a few catalog strings use, embedded with just their glyphs (D-39). Each one is a
// font family of its own: the sizes of one bitmap font share one character map. A string drawn
// at that size that is missing here has blank glyphs; the host tests check the catalog.
struct Subset {
    name: &'static str,
    family: &'static str,
    size: f32,
    weight: u16,
    sides: &'static [f32],
    texts: &'static [&'static str],
}

const SUBSETS: &[Subset] = &[
    Subset {
        name: "LABEL",
        family: "Cantarell Label",
        size: 48.0,
        weight: 600,
        sides: &SIDES,
        texts: &["Snooze", "Répéter", "Stop", "Arrêter", "AM", "PM"],
    },
    Subset {
        name: "SUFFIX",
        family: "Cantarell Suffix",
        size: 48.0,
        weight: 200,
        sides: &SIDES,
        texts: &["AM", "PM"],
    },
    Subset {
        name: "TIME",
        family: "Cantarell Time",
        size: 56.0,
        weight: 600,
        sides: &SIDES,
        texts: &["0123456789:"],
    },
    Subset {
        name: "PREVIEW",
        family: "Cantarell Preview",
        size: 56.0,
        weight: 200,
        sides: &SIDES,
        texts: &["0123456789:"],
    },
    Subset {
        name: "DIGITS",
        family: "Cantarell Digits",
        size: 80.0,
        weight: 600,
        sides: &SIDES,
        texts: &["0123456789"],
    },
    Subset {
        name: "COLON",
        family: "Cantarell Colon",
        size: 96.0,
        weight: 600,
        sides: &SIDES,
        texts: &[":"],
    },
    Subset {
        name: "MENU",
        family: "Cantarell Menu",
        size: 96.0,
        weight: 600,
        sides: &SIDES,
        texts: &["0123456789:"],
    },
    Subset {
        name: "VOLUME",
        family: "Cantarell Volume",
        size: 128.0,
        weight: 600,
        sides: &SIDES,
        texts: &["0123456789%:\u{a0}"],
    },
    Subset {
        name: "KEY",
        family: "Cantarell Key",
        size: 72.0,
        weight: 600,
        sides: &SIDES,
        texts: &["\u{2212}+0123456789:"],
    },
    Subset {
        name: "DATE",
        family: "Cantarell Date",
        size: 40.0,
        weight: 600,
        sides: &SIDES,
        texts: &[
            "\u{2212}+0123456789",
            "January February March April May June",
            "July August September October November December",
            "Janvier Février Mars Avril Mai Juin",
            "Juillet Août Septembre Octobre Novembre Décembre",
        ],
    },
    Subset {
        name: "KEYBOARD",
        family: "Cantarell Keyboard",
        size: 40.0,
        weight: 300,
        sides: &SIDES,
        texts: &[
            "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789",
            "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~",
        ],
    },
    Subset {
        name: "PAD",
        family: "Cantarell Pad",
        size: 48.0,
        weight: 300,
        sides: &SIDES,
        texts: &["0123456789.:"],
    },
    Subset {
        name: "NAME",
        family: "Cantarell Name",
        size: 56.0,
        weight: 700,
        sides: &SIDES,
        texts: &["Melosik"],
    },
    Subset {
        name: "OFF",
        family: "Cantarell Off",
        size: 240.0,
        weight: 200,
        sides: &SIDES,
        texts: &["0123456789:"],
    },
    // The time of the Clock at the one side the common family has no size for.
    Subset {
        name: "CLOCK",
        family: "Cantarell Clock",
        size: 200.0,
        weight: 600,
        sides: &[600.0],
        texts: &["0123456789:"],
    },
    Subset {
        name: "CLOCK_LIGHT",
        family: "Cantarell Clock",
        size: 200.0,
        weight: 200,
        sides: &[600.0],
        texts: &["0123456789:"],
    },
    // The sizes the time takes between the off view and the Clock.
    Subset {
        name: "OFF_230",
        family: "Cantarell Off 230",
        size: 230.0,
        weight: 200,
        sides: &SIDES_OF_DIGITS,
        texts: &["0123456789:"],
    },
    Subset {
        name: "OFF_220",
        family: "Cantarell Off 220",
        size: 220.0,
        weight: 200,
        sides: &SIDES_OF_DIGITS,
        texts: &["0123456789:"],
    },
    Subset {
        name: "OFF_210",
        family: "Cantarell Off 210",
        size: 210.0,
        weight: 200,
        sides: &SIDES_OF_DIGITS,
        texts: &["0123456789:"],
    },
    // The texts of the licences are in English, whatever the language of the screens.
    Subset {
        name: "LICENCE",
        family: "Cantarell Licence",
        size: 30.0,
        weight: 300,
        sides: &SIDES,
        texts: &[
            " ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789",
            "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~",
            "\u{a9}\u{201c}\u{201d}",
        ],
    },
];

// Every subset also carries the ellipsis Slint draws when a label overflows its box.
const ELLIPSIS: char = '\u{2026}';

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let out = PathBuf::from(std::env::var("OUT_DIR")?);
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=build/pixels.rs");
    println!("cargo:rerun-if-changed={FONT}");
    let sizes: Vec<String> = SIDES
        .iter()
        .flat_map(|side| {
            BASE_SIZES
                .iter()
                .map(move |size| format!("{}", size * side / 720.0))
        })
        .collect();
    // The Slint compiler reads the sizes only from this variable; the build script is
    // single-threaded at this point.
    #[allow(unsafe_code)]
    unsafe {
        std::env::set_var("SLINT_FONT_SIZES", sizes.join(","));
    }
    let config = slint_build::CompilerConfiguration::new()
        .with_edition((1, 19))
        .embed_resources(slint_build::EmbedResourcesKind::EmbedForSoftwareRenderer);
    slint_build::compile_with_config(manifest.join("ui/app.slint"), config)?;
    let create = |name| File::create(out.join(name)).map(BufWriter::new);
    let mut glyphs = Glyphs::new(create("shapes.bin")?, create("pixels.bin")?);
    move_glyphs(&out.join("app.rs"), &mut glyphs)?;
    let font = std::fs::read(manifest.join(FONT))?;
    write_subsets(&font, &out.join("glyph_subsets.rs"), &mut glyphs)?;
    let (len, print) = glyphs.finish()?;
    println!("cargo:rustc-env=GLYPH_PIXELS_LEN={len}");
    println!("cargo:rustc-env=GLYPH_PIXELS_PRINT={print:016x}");
    Ok(())
}

fn move_glyphs(
    app: &Path,
    glyphs: &mut Glyphs<impl Write>,
) -> Result<(), Box<dyn std::error::Error>> {
    let light = app.with_extension("light");
    let source = BufReader::new(File::open(app)?);
    pixels::extract(source, BufWriter::new(File::create(&light)?), glyphs)?;
    std::fs::rename(light, app)?;
    Ok(())
}

// Placement and advance in 1/64 px, truncated, as Slint's own glyph embedding does, so a subset
// glyph lines up with the embedded sizes.
fn write_subsets(
    data: &[u8],
    path: &Path,
    glyphs: &mut Glyphs<impl Write>,
) -> Result<(), Box<dyn std::error::Error>> {
    let font = FontRef::from_index(data, 0).ok_or("cannot parse the embedded font")?;
    let mut ctx = ScaleContext::new();
    let mut code = String::new();
    for subset in SUBSETS {
        let coords: Vec<i16> = font
            .variations()
            .normalized_coords([(*b"wght", f32::from(subset.weight))].iter())
            .collect();
        let metrics = font.metrics(&coords);
        let glyph_metrics = font.glyph_metrics(&coords);
        let charmap = font.charmap();
        let chars: BTreeSet<char> = subset
            .texts
            .iter()
            .flat_map(|t| t.chars())
            .chain([ELLIPSIS])
            .collect();
        let mut tables = String::new();
        for side in subset.sides {
            let px = (subset.size * side / 720.0) as i16;
            let scale = f32::from(px) / f32::from(metrics.units_per_em);
            let table = glyphs.table();
            for &c in &chars {
                let id = charmap.map(c);
                if id == 0 {
                    return Err(format!("{c:?} is not in the embedded font").into());
                }
                let advance = (glyph_metrics.advance_width(id) * scale * 64.0) as i64;
                let mut scaler = ctx
                    .builder(font)
                    .size(f32::from(px))
                    .normalized_coords(&coords)
                    .build();
                let image = Render::new(&[Source::Outline])
                    .format(Format::Alpha)
                    .render(&mut scaler, id);
                let (x, y, w, h, bytes) = match image {
                    Some(img) => (
                        img.placement.left * 64,
                        (img.placement.top - img.placement.height as i32) * 64,
                        img.placement.width,
                        img.placement.height,
                        img.data,
                    ),
                    None => (0, 0, 0, 0, Vec::new()),
                };
                let shape = Shape {
                    x: x.try_into()?,
                    y: y.try_into()?,
                    width: w.try_into()?,
                    height: h.try_into()?,
                    x_advance: advance.try_into()?,
                };
                glyphs.add(shape, &bytes)?;
            }
            write!(
                tables,
                "BitmapGlyphs {{ pixel_size: {px}, glyph_data: Slice::from_slice({{\n\
                 static GDATA: [BitmapGlyph; {}] = {table};\n&GDATA }}) }},\n",
                chars.len()
            )?;
        }
        let map: Vec<String> = chars.iter().map(|c| format!("{c:?}")).collect();
        write!(
            code,
            "pub static {}: BitmapFont = BitmapFont {{\n\
             family_name: Slice::from_slice(b{:?}),\n\
             character_map: Slice::from_slice(&[{}]),\n\
             units_per_em: {:?}f32, ascent: {:?}f32, descent: {:?}f32,\n\
             x_height: {:?}f32, cap_height: {:?}f32,\n\
             glyphs: Slice::from_slice(&[\n{tables}]),\n\
             weight: {}, italic: false, sdf: false,\n}};\n",
            subset.name,
            subset.family,
            map.join(", "),
            f32::from(metrics.units_per_em),
            metrics.ascent,
            // Slint takes the descent below the baseline as negative; swash returns it positive.
            -metrics.descent,
            metrics.x_height,
            metrics.cap_height,
            subset.weight,
        )?;
    }
    let names: Vec<String> = SUBSETS.iter().map(|s| format!("&{}", s.name)).collect();
    writeln!(
        code,
        "pub static ALL: &[&BitmapFont] = &[{}];",
        names.join(", ")
    )?;
    std::fs::write(path, code)?;
    Ok(())
}
