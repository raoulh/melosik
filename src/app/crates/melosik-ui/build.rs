use std::path::PathBuf;

// Font sizes of the SPEC tokens (px at 720×720) and the planned scales: 400 px (centered
// square of 1280×400), 480 px (480×480 and 800×480), 720 and 1080 px. A size computed at run
// time outside this list is drawn from the nearest embedded size.
const BASE_SIZES: [f32; 5] = [28.0, 32.0, 36.0, 80.0, 200.0];
const SIDES: [f32; 4] = [400.0, 480.0, 720.0, 1080.0];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    println!("cargo:rerun-if-changed=build.rs");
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
    Ok(())
}
